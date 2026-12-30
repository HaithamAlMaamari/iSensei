import React, { useCallback, useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  APP_NAME,
  hideBrowserMenu,
  LANGUAGES,
  type QuestionShortcut,
} from "../../lib/app";
import { initI18n, isLanguage, useLanguage } from "../../i18n";
import { loadFonts } from "../../i18n/fonts";
import {
  ARABIC_OCR_COMMAND,
  EFFORTS,
  afterSave,
  effortKey,
  errorKey,
  isolatePath,
  localOnlyBlocks,
  listSeparator,
  orderedKeys,
  orderedRoles,
  mainKeysReady,
  mainModelsLocal,
  providerInText,
  providerName,
  reloaded,
  roleChanges,
  roleKey,
  rolesUsingKey,
  supportsEffort,
  withKey,
  withProvider,
  type Effort,
  type KeysStatus,
  type Loaded,
  type ModelsInfo,
  type RoleInfo,
} from "./settings";
import {
  SETUP_DONE_KEY,
  cleanKey,
  keyProblem,
  keyProblemKey,
  nothingToSetUp,
  shouldOpenSetup,
} from "./setup";
import { SetupWizard, tryAndSaveKey } from "./wizard";
import { arabicUnheard, type VoiceInfo } from "./voice";
import { VoiceSection } from "./voicesection";
import { DocsSection } from "./docs";
import { LessonsSection } from "./lessons";
import { keyName } from "../overlay/keys";
import { Mark } from "../../lib/mark";
import "../../lib/theme.css";
import "./main.css";

initI18n();
loadFonts();
hideBrowserMenu();

// Main window (WP9): language, first-run setup and checks, and settings (API
// keys, models, voice). Shown at start; closing it only hides it. Setup opens on its
// own until it is finished once (and again whenever a required key is missing).
// The question box opens setup, or the keys or models section, when a key is
// missing or a model refuses.

interface SystemCheck {
  platform: string;
  ocrLanguages: string[];
  arabicOcr: boolean;
  englishOcr: boolean;
  canOpenLanguageSettings: boolean;
}

interface AppInfo {
  name: string;
  version: string;
}

interface CmdError {
  code?: string;
  message?: string;
}

type Note = {
  key: string;
  tone: "ok" | "error";
  vars?: Record<string, string>;
} | null;

function setupFinishedBefore(): boolean {
  try {
    return localStorage.getItem(SETUP_DONE_KEY) === "1";
  } catch {
    return false;
  }
}

function scrollToSection(section: string) {
  // After React has drawn the section.
  requestAnimationFrame(() =>
    document
      .getElementById(`section-${section}`)
      ?.scrollIntoView({ block: "start" }),
  );
}

/** The side menu: each section's id and the key of its heading. */
const SECTIONS = [
  ["ocr", "setup.title"],
  ["keys", "settings.keysTitle"],
  ["models", "settings.modelsTitle"],
  ["lessons", "lessons.title"],
  ["docs", "docs.title"],
  ["voice", "voice.title"],
] as const;

/**
 * The section being read: the last one whose top has reached the top of the
 * window (within a small band), or the last section once the page can't scroll
 * further. Drives the highlight in the side menu. A fixed band, not a share of
 * the window, so a tall maximised window doesn't pick the next section. A menu
 * click picks its section outright, since a short last section can't scroll
 * to the top.
 */
const TOP_BAND = 96;

function useCurrentSection(ready: boolean): [string, (id: string) => void] {
  const [current, setCurrent] = useState<string>(SECTIONS[0][0]);
  // Until this time, scrolling caused by a menu click doesn't move the highlight.
  const pickedUntil = useRef(0);
  const pick = useCallback((id: string) => {
    pickedUntil.current = Date.now() + 400;
    setCurrent(id);
  }, []);
  useEffect(() => {
    if (!ready) return;
    const update = () => {
      if (Date.now() < pickedUntil.current) return;
      let found: string = SECTIONS[0][0];
      for (const [id] of SECTIONS) {
        const el = document.getElementById(`section-${id}`);
        if (el && el.getBoundingClientRect().top <= TOP_BAND) found = id;
      }
      const atEnd =
        window.scrollY > 0 &&
        window.innerHeight + window.scrollY >=
          document.documentElement.scrollHeight - 2;
      setCurrent(atEnd ? SECTIONS[SECTIONS.length - 1][0] : found);
    };
    update();
    window.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    return () => {
      window.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
    };
  }, [ready]);
  return [current, pick];
}

function MainWindow() {
  const { t, lang, dir, setLanguage } = useLanguage();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [check, setCheck] = useState<SystemCheck | null>(null);
  const [shortcut, setShortcut] = useState<QuestionShortcut | null>(null);
  const [loadedModels, setModels] = useState<Loaded<ModelsInfo> | null>(null);
  const [keys, setKeys] = useState<KeysStatus | null>(null);
  const [loadedVoice, setVoice] = useState<Loaded<VoiceInfo> | null>(null);
  const [down, setDown] = useState(false);
  // Bumped when keys change outside the key cards (setup, a reload), so old
  // notes on the cards are cleared.
  const [keysEpoch, setKeysEpoch] = useState(0);
  // null until settings load; then whether the setup walk-through is open.
  const [wizard, setWizard] = useState<boolean | null>(null);
  const models = loadedModels?.value ?? null;
  // Local-only mode is saved with the models and decides which voice speaks.
  const voice = loadedVoice && {
    ...loadedVoice.value,
    local_only: models?.local_only ?? loadedVoice.value.local_only,
  };
  const [current, pickSection] = useCurrentSection(
    models !== null && voice !== null,
  );

  const loadSettings = useCallback(() => {
    invoke<VoiceInfo>("voice_settings").then(
      (v) => setVoice((old) => reloaded(old, v)),
      () => setVoice(null),
    );
    return Promise.all([
      invoke<ModelsInfo>("settings_models"),
      invoke<KeysStatus>("settings_keys"),
    ]).then(
      ([m, k]) => {
        setModels((old) => reloaded(old, m));
        setKeys(k);
        setKeysEpoch((e) => e + 1);
        setDown(false);
        setWizard((w) => w ?? shouldOpenSetup(m, k, setupFinishedBefore()));
        return m;
      },
      () => {
        setDown(true);
        return null;
      },
    );
  }, []);

  const openSetup = useCallback((m: ModelsInfo | null) => {
    if (m && nothingToSetUp(m)) {
      scrollToSection("models");
      return;
    }
    setWizard(true);
    scrollToSection("setup");
  }, []);

  const closeSetup = (finished: boolean) => {
    if (finished) {
      try {
        localStorage.setItem(SETUP_DONE_KEY, "1");
      } catch {
        // Private storage off: setup may open again next time, which is fine.
      }
    }
    setWizard(false);
  };

  const runCheck = useCallback(() => {
    invoke<SystemCheck>("system_check").then(setCheck, () => setCheck(null));
  }, []);

  useEffect(() => {
    invoke<AppInfo>("get_app_info").then(setInfo, () => {});
    invoke<QuestionShortcut>("question_shortcut").then(setShortcut, () => {});
    invoke<SystemCheck>("system_check").then(setCheck, () => setCheck(null));
    void loadSettings();
    const un = getCurrentWebviewWindow().listen<string>(
      "isensei://open-settings",
      ({ payload }) => {
        const loading = loadSettings();
        if (payload === "setup") void loading.then(openSetup);
        else scrollToSection(payload);
      },
    );
    return () => {
      un.then((f) => f());
    };
  }, [loadSettings, openSetup]);

  return (
    <div className="shell" lang={lang} dir={dir}>
      <nav className="sections" aria-label={t("main.sections")}>
        {SECTIONS.map(([id, key]) => (
          <a
            key={id}
            href={`#section-${id}`}
            aria-current={current === id ? "location" : undefined}
            onClick={() => pickSection(id)}
          >
            {t(key)}
          </a>
        ))}
        <span className="grow" />
        <button
          type="button"
          className="quiet"
          onClick={() => void invoke("quit_app")}
        >
          {t("main.quit")}
        </button>
      </nav>
      <main className="main">
        <header className="row">
          <Mark size={44} />
          <div className="grow">
            <h1>{APP_NAME}</h1>
            <p className="muted">{t("main.tagline")}</p>
          </div>
          <label className="language">
            {t("language.label")}
            <select
              value={lang}
              onChange={(e) =>
                isLanguage(e.target.value) && setLanguage(e.target.value)
              }
            >
              {LANGUAGES.map((l) => (
                <option key={l} value={l} lang={l}>
                  {t("language.name", { lng: l })}
                </option>
              ))}
            </select>
          </label>
        </header>

        {wizard && models && keys && (
          <SetupWizard
            models={models}
            keys={keys}
            shortcut={shortcut?.name ?? null}
            arabicOcrMissing={check?.platform === "windows" && !check.arabicOcr}
            arabicVoiceMissing={voice !== null && arabicUnheard(voice)}
            onStored={(name) => {
              setKeys((k) => withKey(k, name, true));
              setKeysEpoch((e) => e + 1);
            }}
            onClose={closeSetup}
            onUseLocal={() => {
              setWizard(false);
              scrollToSection("models");
            }}
          />
        )}

        <SetupChecks
          check={check}
          shortcut={shortcut}
          models={models}
          keys={keys}
          onRecheck={runCheck}
          onOpenSetup={
            wizard === false &&
            models &&
            (localOnlyBlocks(models) || !nothingToSetUp(models))
              ? () => openSetup(models)
              : undefined
          }
        />

        {down && (
          <p className="note" data-tone="error" role="alert">
            {t("settings.sidecarDown")}
          </p>
        )}
        {models && keys && (
          <>
            <KeysSection
              models={models}
              keys={keys}
              epoch={keysEpoch}
              onStored={(name, stored) =>
                setKeys((k) => withKey(k, name, stored))
              }
            />
            {/* Keyed by what was loaded, so a reload resets unsaved edits but
                a save keeps its note and the keyboard's place. */}
            <ModelsSection
              key={loadedModels?.load}
              models={models}
              onSaved={(m) => setModels((old) => afterSave(old, m))}
            />
            <LessonsSection />
            <DocsSection />
          </>
        )}
        {voice && (
          <VoiceSection
            key={loadedVoice?.load}
            voice={voice}
            canOpenLanguageSettings={check?.canOpenLanguageSettings ?? false}
            onSaved={(v) => setVoice((old) => afterSave(old, v))}
          />
        )}

        <footer className="muted">
          {info && t("main.version", { version: info.version })} ·{" "}
          {t("main.closeHint")}
        </footer>
      </main>
    </div>
  );
}

function SetupChecks({
  check,
  shortcut,
  models,
  keys,
  onRecheck,
  onOpenSetup,
}: {
  check: SystemCheck | null;
  shortcut: QuestionShortcut | null;
  models: ModelsInfo | null;
  keys: KeysStatus | null;
  onRecheck: () => void;
  onOpenSetup?: () => void;
}) {
  const { t } = useLanguage();
  const [copied, setCopied] = useState(false);
  const copy = () =>
    navigator.clipboard.writeText(ARABIC_OCR_COMMAND).then(
      () => setCopied(true),
      () => {},
    );
  const windows = check?.platform === "windows";
  return (
    <section id="section-ocr" aria-labelledby="setup-title">
      <h2 id="setup-title">{t("setup.title")}</h2>
      {shortcut?.name && (
        <>
          <p>{t("setup.hotkey")}</p>
          <p className="hotkey">
            <span dir="ltr">
              {shortcut.name.split("+").map((key, i) => (
                <React.Fragment key={key}>
                  {i > 0 && " + "}
                  <kbd>{key}</kbd>
                </React.Fragment>
              ))}
            </span>
          </p>
        </>
      )}
      {shortcut && !shortcut.name && (
        <p className="note" data-tone="warn" role="alert">
          {t("setup.hotkeyTaken", {
            first: keyName(shortcut.tried[0]),
            second: keyName(shortcut.tried[1]),
          })}
        </p>
      )}
      {check && !windows && <p className="note">{t("setup.notWindows")}</p>}
      {check && windows && check.arabicOcr && (
        <p className="note" data-tone="ok">
          {t("setup.ocrOk")}
        </p>
      )}
      {check && windows && !check.arabicOcr && (
        <div className="note" data-tone="warn" role="alert">
          <p>{t("setup.ocrMissing")}</p>
          <ol>
            <li>
              {t("setup.ocrStep1")}{" "}
              {check.canOpenLanguageSettings && (
                <button
                  type="button"
                  onClick={() => void invoke("open_language_settings")}
                >
                  {t("setup.ocrOpen")}
                </button>
              )}
            </li>
            <li>
              {t("setup.ocrStep2")}
              <pre dir="ltr">
                <code>{ARABIC_OCR_COMMAND}</code>
              </pre>
              <button type="button" onClick={() => void copy()}>
                {t("setup.ocrCopy")}
              </button>{" "}
              {copied && <span role="status">{t("setup.copied")}</span>}
            </li>
          </ol>
          <p className="row">
            <span className="grow muted">{t("setup.ocrRestart")}</span>
            <button type="button" onClick={onRecheck}>
              {t("setup.checkAgain")}
            </button>
          </p>
        </div>
      )}
      {check && windows && !check.englishOcr && (
        <p className="note" data-tone="warn">
          {t("setup.englishMissing")}
        </p>
      )}
      {models && keys && (
        <div
          className="note row"
          data-tone={
            mainKeysReady(models, keys) && !localOnlyBlocks(models)
              ? "ok"
              : "warn"
          }
        >
          <span className="grow">
            {t(
              localOnlyBlocks(models)
                ? "setup.localOnlyBlocks"
                : mainModelsLocal(models)
                  ? "setup.keysNotNeeded"
                  : mainKeysReady(models, keys)
                    ? "setup.keysOk"
                    : "setup.keysMissing",
            )}
          </span>
          {onOpenSetup && (
            <button type="button" className="quiet" onClick={onOpenSetup}>
              {t(
                localOnlyBlocks(models)
                  ? "setup.chooseModels"
                  : "wizard.runAgain",
              )}
            </button>
          )}
        </div>
      )}
    </section>
  );
}

function KeysSection({
  models,
  keys,
  epoch,
  onStored,
}: {
  models: ModelsInfo;
  keys: KeysStatus;
  epoch: number;
  onStored: (name: string, stored: boolean) => void;
}) {
  const { t } = useLanguage();
  return (
    <section id="section-keys" aria-labelledby="keys-title">
      <h2 id="keys-title">{t("settings.keysTitle")}</h2>
      <p className="muted">{t("settings.keysIntro")}</p>
      {orderedKeys(keys).map((name) => (
        <KeyRow
          key={`${name}-${epoch}`}
          name={name}
          stored={keys[name]}
          usedBy={rolesUsingKey(models, name)}
          onStored={(stored) => onStored(name, stored)}
        />
      ))}
    </section>
  );
}

function KeyRow({
  name,
  stored,
  usedBy,
  onStored,
}: {
  name: string;
  stored: boolean;
  usedBy: string[];
  onStored: (stored: boolean) => void;
}) {
  const { t, lang, dir } = useLanguage();
  const [value, setValue] = useState("");
  const [note, setNote] = useState<Note>(null);
  const [testing, setTesting] = useState(false);
  const provider = providerInText(name);
  const roleNames = usedBy
    .map((r) => (roleKey(r) ? t(roleKey(r) as string) : r))
    .join(listSeparator(lang));

  const save = async () => {
    const problem = keyProblem(name, value);
    if (problem) {
      setNote({
        key: keyProblemKey(problem),
        tone: "error",
        vars:
          problem.code === "otherProvider"
            ? { owner: providerInText(problem.owner) }
            : undefined,
      });
      return;
    }
    setNote({ key: "settings.keyTesting", tone: "ok" });
    setTesting(true);
    const r = await tryAndSaveKey(name, cleanKey(value), usedBy);
    setTesting(false);
    if (r.saved) {
      setValue(""); // the key never stays in the page
      onStored(true);
    }
    if (!r.error) {
      setNote({
        key: usedBy.length ? "settings.keySavedWorks" : "settings.keySaved",
        tone: "ok",
      });
    } else if (!r.saved && stored) {
      setNote({ key: "wizard.keptOld", tone: "error" });
    } else {
      setNote({ key: errorKey(r.error.code), tone: "error" });
    }
  };
  const remove = async () => {
    try {
      await invoke("settings_delete_key", { name });
      onStored(false);
      setNote({ key: "settings.keyRemoved", tone: "ok" });
    } catch (e) {
      setNote({ key: errorKey((e as CmdError).code), tone: "error" });
    }
  };

  const id = `key-${name}`;
  return (
    <div className="card">
      <div className="row">
        <label htmlFor={id} className="grow">
          <bdi lang="en">
            <strong>{providerName(name)}</strong>
          </bdi>
        </label>
        <span className="chip" data-on={stored}>
          {t(stored ? "settings.keyStored" : "settings.keyMissing")}
        </span>
      </div>
      <p className="muted">
        {usedBy.length
          ? t("settings.usedBy", { roles: roleNames })
          : t("settings.notUsed")}
      </p>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          if (value.trim()) void save();
        }}
      >
        <input
          id={id}
          className="grow"
          type="password"
          dir={value ? "ltr" : dir}
          autoComplete="off"
          spellCheck={false}
          value={value}
          readOnly={testing}
          placeholder={t("settings.keyPlaceholder")}
          onChange={(e) => {
            setValue(e.target.value);
            if (note?.tone === "error") setNote(null);
          }}
        />
        <button type="submit" disabled={testing || !value.trim()}>
          {t("settings.save")}
        </button>
        {stored && (
          <button
            type="button"
            className="quiet"
            disabled={testing}
            onClick={() => void remove()}
          >
            {t("settings.remove")}
          </button>
        )}
      </form>
      {note && (
        <p className="note" data-tone={note.tone} role="status">
          {t(note.key, { provider, ...note.vars })}
        </p>
      )}
    </div>
  );
}

function ModelsSection({
  models,
  onSaved,
}: {
  models: ModelsInfo;
  onSaved: (m: ModelsInfo) => void;
}) {
  const { t } = useLanguage();
  const [edited, setEdited] = useState<Record<string, RoleInfo>>(models.roles);
  const [localOnly, setLocalOnly] = useState(models.local_only);
  // Still on after a save that turned it off: the environment variable keeps it on.
  const [forced, setForced] = useState(false);
  const [note, setNote] = useState<Note>(null);

  const changes = roleChanges(models, edited);
  const dirty =
    Object.keys(changes).length > 0 || localOnly !== models.local_only;

  const save = async () => {
    if (Object.values(changes).some((c) => !c.model)) {
      setNote({ key: "settings.modelMissing", tone: "error" });
      return;
    }
    try {
      const m = await invoke<ModelsInfo>("settings_save_models", {
        roles: changes,
        localOnly,
      });
      onSaved(m);
      setEdited(m.roles);
      setLocalOnly(m.local_only);
      if (!localOnly) setForced(m.local_only);
      setNote({ key: "settings.saved", tone: "ok" });
    } catch (e) {
      setNote({ key: errorKey((e as CmdError).code), tone: "error" });
    }
  };

  const fromFile = models.source !== "built-in defaults";
  return (
    <section id="section-models" aria-labelledby="models-title">
      <h2 id="models-title">{t("settings.modelsTitle")}</h2>
      <p className="muted">{t("settings.modelsIntro")}</p>
      {orderedRoles(models).map((role) => (
        <RoleRow
          // Local-only mode changes what a test would say.
          key={`${role}-${models.local_only}`}
          role={role}
          value={edited[role] ?? models.roles[role]}
          models={models}
          changed={role in changes}
          onChange={(v) => {
            setNote(null);
            setEdited((all) => ({ ...all, [role]: v }));
          }}
        />
      ))}
      <label className="row">
        <input
          type="checkbox"
          checked={localOnly}
          onChange={(e) => {
            setNote(null);
            setLocalOnly(e.target.checked);
          }}
        />
        <span className="grow">{t("settings.localOnly")}</span>
      </label>
      {forced && <p className="muted">{t("settings.localOnlyForced")}</p>}
      {localOnlyBlocks({ ...models, local_only: localOnly, roles: edited }) && (
        <p className="note" data-tone="warn" role="status">
          {t("settings.localOnlyBlocks")}
        </p>
      )}
      <div className="row">
        <span className="grow muted" dir="auto">
          {fromFile
            ? t("settings.file", { path: isolatePath(models.source) })
            : t("settings.builtIn")}
        </span>
        {dirty && <span className="muted">{t("settings.unsaved")}</span>}
        {/* Not `disabled`: after a save the keyboard would lose its place. */}
        <button
          type="button"
          aria-disabled={!dirty}
          onClick={() => dirty && void save()}
        >
          {t("settings.saveModels")}
        </button>
      </div>
      {note && (
        <p className="note" data-tone={note.tone} role="status">
          {t(note.key, { provider: t("settings.theProvider") })}
        </p>
      )}
    </section>
  );
}

function RoleRow({
  role,
  value,
  models,
  changed,
  onChange,
}: {
  role: string;
  value: RoleInfo;
  models: ModelsInfo;
  changed: boolean;
  onChange: (v: RoleInfo) => void;
}) {
  const { t } = useLanguage();
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<Note>(null);
  // A result is only about the model that was tested, so a change drops it.
  const testId = useRef(0);
  const provider = models.providers[value.provider];
  const name = roleKey(role);

  const change = (v: RoleInfo) => {
    testId.current++;
    setResult(null);
    onChange(v);
  };

  const test = async () => {
    const id = ++testId.current;
    const show = (r: Note) => {
      if (testId.current === id) setResult(r);
    };
    setTesting(true);
    setResult(null);
    try {
      const r = await invoke<{ ok: boolean; error?: CmdError | null }>(
        "settings_check_role",
        { role },
      );
      show(
        r.ok
          ? { key: "settings.testOk", tone: "ok" }
          : { key: errorKey(r.error?.code), tone: "error" },
      );
    } catch (e) {
      show({ key: errorKey((e as CmdError).code), tone: "error" });
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="card">
      <div className="row">
        <strong className="grow">{name ? t(name) : role}</strong>
        <button
          type="button"
          disabled={testing || changed}
          onClick={() => void test()}
        >
          {t(testing ? "settings.testing" : "settings.test")}
        </button>
      </div>
      <div className="fields">
        <label>
          {t("settings.provider")}
          <select
            value={value.provider}
            onChange={(e) =>
              change(withProvider(e.target.value, models.roles[role]))
            }
          >
            {Object.entries(models.providers).map(([id, p]) => (
              <option key={id} value={id}>
                {providerName(id)}
                {p.local ? ` (${t("settings.onThisComputer")})` : ""}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t("settings.model")}
          <input
            dir="ltr"
            spellCheck={false}
            value={value.model}
            onChange={(e) => change({ ...value, model: e.target.value })}
          />
        </label>
        {supportsEffort(provider) && (
          <label>
            {t("settings.effort")}
            <select
              value={value.effort ?? ""}
              onChange={(e) =>
                change({
                  ...value,
                  effort: (e.target.value || null) as Effort | null,
                })
              }
            >
              <option value="">{t("settings.effortDefault")}</option>
              {EFFORTS.map((x) => (
                <option key={x} value={x}>
                  {t(effortKey(x))}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {result && (
        <p className="note" data-tone={result.tone} role="status">
          {t(result.key, { provider: providerInText(value.provider) })}
        </p>
      )}
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <MainWindow />
  </React.StrictMode>,
);
