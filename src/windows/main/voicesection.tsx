// Voice settings (v0.1.3): read answers aloud, which voice, optional cloud keys.
// The computer's own voice works with no key; Azure (default cloud voice) and
// ElevenLabs are optional and use the user's own key, kept in Credential Manager.

import { useEffect, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { i18n, useLanguage } from "../../i18n";
import { isolate } from "./settings";
import { cleanKey, keyProblem, keyProblemKey } from "./setup";
import {
  ENGINES,
  SAMPLE_KEY,
  AZURE_SUGGESTIONS,
  activeEngine,
  arabicUnheard,
  azureProblem,
  changesToSend,
  editsFrom,
  engineName,
  isDirty,
  keyTestLanguage,
  playedKey,
  regionProblem,
  sameSettings,
  showsAzure,
  systemVoicesFor,
  voiceErrorKey,
  type CloudEngine,
  type Engine,
  type VoiceEdits,
  type VoiceInfo,
  type VoiceLang,
  OTHER_VOICE,
  voiceLabel,
} from "./voice";

interface CmdError {
  code?: string;
  message?: string;
}

interface Spoken {
  engine: string;
  fallback?: CmdError | null;
}

type Note = {
  key: string;
  tone: "ok" | "warn" | "error";
  vars?: Record<string, string>;
} | null;

const LANGS: VoiceLang[] = ["en", "ar"];

export function VoiceSection({
  voice,
  canOpenLanguageSettings,
  onSaved,
}: {
  voice: VoiceInfo;
  canOpenLanguageSettings: boolean;
  onSaved: (v: VoiceInfo) => void;
}) {
  const { t } = useLanguage();
  const [edits, setEdits] = useState<VoiceEdits>(() => editsFrom(voice));
  const [note, setNote] = useState<Note>(null);
  const [busy, setBusy] = useState(false);
  const active = activeEngine(voice, edits);
  const dirty = isDirty(voice, edits);
  const windows = voice.system.platform === "windows";

  const change = (e: VoiceEdits) => {
    setNote(null);
    setEdits(e);
  };

  // The settings as saved now, for a key test that ends after they changed.
  const savedNow = useRef<VoiceInfo | null>(voice);
  useEffect(() => {
    savedNow.current = voice;
    return () => {
      savedNow.current = null;
    };
  }, [voice]);

  const problem = azureProblem(edits);

  const save = async () => {
    if (problem) {
      setNote({ key: problem, tone: "error" });
      return;
    }
    try {
      const v = await invoke<VoiceInfo>("voice_save", {
        changes: changesToSend(voice, edits),
      });
      const saved = { ...v, system: voice.system };
      onSaved(saved);
      setEdits(editsFrom(saved));
      setNote({ key: "settings.saved", tone: "ok" });
    } catch (e) {
      setNote(errorNote(e as CmdError, active));
    }
  };

  const test = async (lang: VoiceLang) => {
    if (problem) {
      setNote({ key: problem, tone: "error" });
      return;
    }
    if (
      active === "elevenlabs" &&
      lang === "ar" &&
      !edits.elevenlabs.voice_ar.trim()
    ) {
      setNote({ key: "voice.arabicIdMissing", tone: "error" });
      return;
    }
    setBusy(true);
    setNote({ key: "voice.speaking", tone: "ok" });
    try {
      const r = await invoke<Spoken>("voice_test", {
        engine: active,
        text: i18n.getFixedT(lang)(SAMPLE_KEY),
        language: lang,
        changes: changesToSend(voice, edits),
      });
      const played = playedKey(r.engine);
      setNote(
        played
          ? {
              key: played,
              tone: "ok",
              vars:
                r.engine === "builtin"
                  ? {}
                  : { provider: isolate(engineName(r.engine as CloudEngine)) },
            }
          : null,
      );
    } catch (e) {
      setNote(errorNote(e as CmdError, active));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section id="section-voice" aria-labelledby="voice-title">
      <h2 id="voice-title">{t("voice.title")}</h2>
      <p className="muted">{t("voice.intro")}</p>
      <label className="row">
        <input
          type="checkbox"
          checked={edits.enabled}
          onChange={(e) => change({ ...edits, enabled: e.target.checked })}
        />
        <span className="grow">{t("voice.enabled")}</span>
      </label>
      {edits.enabled && (
        <>
          <div className="fields">
            <label>
              {t("voice.engine")}
              <select
                value={edits.engine}
                onChange={(e) =>
                  change({ ...edits, engine: e.target.value as Engine })
                }
              >
                {ENGINES.map((x) => (
                  <option key={x} value={x}>
                    {engineLabel(x, t)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <p className="note" role="status">
            {active === "builtin"
              ? t(
                  voice.local_only
                    ? "voice.usingBuiltinLocal"
                    : "voice.usingBuiltin",
                )
              : t("voice.usingCloud", {
                  provider: isolate(engineName(active)),
                })}
          </p>
          {windows && arabicUnheard(voice, edits) && (
            <div className="note" data-tone="warn">
              <p>{t("voice.noArabicVoice")}</p>
              {canOpenLanguageSettings && (
                <button
                  type="button"
                  onClick={() => void invoke("open_language_settings")}
                >
                  {t("setup.ocrOpen")}
                </button>
              )}
            </div>
          )}
          {(edits.engine === "builtin" || active === "builtin") && windows && (
            <BuiltinCard voice={voice} edits={edits} onChange={change} />
          )}
          {showsAzure(edits) && (
            <AzureCard
              voice={voice}
              edits={edits}
              onChange={change}
              savedNow={savedNow}
              onStored={onSaved}
            />
          )}
          {edits.engine === "elevenlabs" && (
            <ElevenLabsCard
              voice={voice}
              edits={edits}
              onChange={change}
              savedNow={savedNow}
              onStored={onSaved}
            />
          )}
        </>
      )}
      <div className="row">
        {edits.enabled &&
          LANGS.map((l) => (
            <button
              key={l}
              type="button"
              className="quiet"
              disabled={busy}
              onClick={() => void test(l)}
            >
              {t(l === "en" ? "voice.testEnglish" : "voice.testArabic")}
            </button>
          ))}
        <span className="grow" />
        {dirty && <span className="muted">{t("settings.unsaved")}</span>}
        {/* Not `disabled`: after a save the keyboard would lose its place. */}
        <button
          type="button"
          aria-disabled={!dirty}
          onClick={() => dirty && void save()}
        >
          {t("voice.save")}
        </button>
      </div>
      {note && (
        <p className="note" data-tone={note.tone} role="status">
          {t(note.key, {
            provider:
              active === "builtin"
                ? t("voice.theComputer")
                : isolate(engineName(active)),
            ...note.vars,
          })}
        </p>
      )}
    </section>
  );
}

function engineLabel(e: Engine, t: (k: string) => string): string {
  switch (e) {
    case "auto":
      return t("voice.engineAuto");
    case "builtin":
      return t("voice.engineBuiltin");
    case "azure":
      return `${engineName("azure")} (${t("voice.engineAzureNote")})`;
    case "elevenlabs":
      return `${engineName("elevenlabs")} (${t("voice.engineElevenNote")})`;
  }
}

function errorNote(e: CmdError, engine: "builtin" | CloudEngine): Note {
  const provider =
    engine === "builtin" ? undefined : isolate(engineName(engine));
  return {
    key: voiceErrorKey(e?.code),
    tone: "error",
    vars: provider ? { provider } : {},
  };
}

function BuiltinCard({
  voice,
  edits,
  onChange,
}: {
  voice: VoiceInfo;
  edits: VoiceEdits;
  onChange: (e: VoiceEdits) => void;
}) {
  const { t } = useLanguage();
  return (
    <div className="card">
      <strong>{t("voice.builtinTitle")}</strong>
      <p className="muted">{t("voice.builtinIntro")}</p>
      <div className="fields">
        {LANGS.map((l) => {
          const field = l === "en" ? "voice_en" : "voice_ar";
          return (
            <label key={l}>
              {t(l === "en" ? "voice.voiceEnglish" : "voice.voiceArabic")}
              <select
                value={edits.builtin[field]}
                onChange={(e) =>
                  onChange({
                    ...edits,
                    builtin: { ...edits.builtin, [field]: e.target.value },
                  })
                }
              >
                <option value="">{t("voice.systemDefault")}</option>
                {systemVoicesFor(voice, l).map((v) => (
                  <option key={v.name} value={v.name}>
                    {isolate(v.name)} ({isolate(v.language)})
                  </option>
                ))}
              </select>
            </label>
          );
        })}
      </div>
    </div>
  );
}

function AzureCard({
  voice,
  edits,
  onChange,
  savedNow,
  onStored,
}: {
  voice: VoiceInfo;
  edits: VoiceEdits;
  onChange: (e: VoiceEdits) => void;
  savedNow: RefObject<VoiceInfo | null>;
  onStored: (v: VoiceInfo) => void;
}) {
  const { t, dir } = useLanguage();
  return (
    <div className="card">
      <div className="row">
        <strong className="grow">
          <span lang="en" dir="ltr">
            {engineName("azure")}
          </span>
        </strong>
        <span className="chip" data-on={voice.stored.azure}>
          {t(voice.stored.azure ? "settings.keyStored" : "settings.keyMissing")}
        </span>
      </div>
      <p className="muted">{t("voice.azureIntro")}</p>
      <div className="fields wide">
        <label>
          {t("voice.region")}
          <input
            dir={edits.azure.region ? "ltr" : dir}
            spellCheck={false}
            placeholder={t("voice.regionHint")}
            value={edits.azure.region}
            onChange={(e) =>
              onChange({
                ...edits,
                azure: { ...edits.azure, region: e.target.value },
              })
            }
          />
        </label>
        {LANGS.map((l) => {
          const field = l === "en" ? "voice_en" : "voice_ar";
          return (
            <label key={l}>
              {t(l === "en" ? "voice.voiceEnglish" : "voice.voiceArabic")}
              <AzureVoicePicker
                lang={l}
                value={edits.azure[field]}
                onChange={(v) =>
                  onChange({
                    ...edits,
                    azure: { ...edits.azure, [field]: v },
                  })
                }
              />
            </label>
          );
        })}
      </div>
      <CloudKey
        engine="azure"
        voice={voice}
        edits={edits}
        savedNow={savedNow}
        onStored={onStored}
      />
    </div>
  );
}

/**
 * Pick an Azure voice from a short list, the default first, or choose "Other
 * voice" and type any Azure voice name.
 */
function AzureVoicePicker({
  lang,
  value,
  onChange,
}: {
  lang: VoiceLang;
  value: string;
  onChange: (v: string) => void;
}) {
  const { t, lang: ui, dir } = useLanguage();
  const listed = AZURE_SUGGESTIONS[lang];
  const [other, setOther] = useState(!listed.includes(value));
  return (
    <>
      <select
        value={other ? OTHER_VOICE : value}
        onChange={(e) => {
          if (e.target.value === OTHER_VOICE) {
            setOther(true);
          } else {
            setOther(false);
            onChange(e.target.value);
          }
        }}
      >
        {listed.map((name, i) => (
          <option key={name} value={name}>
            {voiceLabel(name, t("voice.multilingual"), ui)}
            {i === 0 ? ` · ${t("voice.recommended")}` : ""}
          </option>
        ))}
        <option value={OTHER_VOICE}>{t("voice.otherVoice")}</option>
      </select>
      {other && (
        <input
          dir={value ? "ltr" : dir}
          spellCheck={false}
          placeholder={t("voice.otherVoiceHint")}
          aria-label={t("voice.otherVoice")}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </>
  );
}

function ElevenLabsCard({
  voice,
  edits,
  onChange,
  savedNow,
  onStored,
}: {
  voice: VoiceInfo;
  edits: VoiceEdits;
  onChange: (e: VoiceEdits) => void;
  savedNow: RefObject<VoiceInfo | null>;
  onStored: (v: VoiceInfo) => void;
}) {
  const { t, dir } = useLanguage();
  return (
    <div className="card">
      <div className="row">
        <strong className="grow">
          <span lang="en" dir="ltr">
            {engineName("elevenlabs")}
          </span>
        </strong>
        <span className="chip" data-on={voice.stored.elevenlabs}>
          {t(
            voice.stored.elevenlabs
              ? "settings.keyStored"
              : "settings.keyMissing",
          )}
        </span>
      </div>
      <p className="muted">{t("voice.elevenIntro")}</p>
      <div className="fields">
        {LANGS.map((l) => {
          const field = l === "en" ? "voice_en" : "voice_ar";
          return (
            <label key={l}>
              {t(l === "en" ? "voice.voiceIdEnglish" : "voice.voiceIdArabic")}
              <input
                dir={edits.elevenlabs[field] ? "ltr" : dir}
                spellCheck={false}
                placeholder={t("voice.pasteVoiceId")}
                value={edits.elevenlabs[field]}
                onChange={(e) =>
                  onChange({
                    ...edits,
                    elevenlabs: {
                      ...edits.elevenlabs,
                      [field]: e.target.value,
                    },
                  })
                }
              />
            </label>
          );
        })}
        <label>
          {t("settings.model")}
          <input
            dir="ltr"
            spellCheck={false}
            value={edits.elevenlabs.model}
            onChange={(e) =>
              onChange({
                ...edits,
                elevenlabs: { ...edits.elevenlabs, model: e.target.value },
              })
            }
          />
        </label>
      </div>
      <CloudKey
        engine="elevenlabs"
        voice={voice}
        edits={edits}
        savedNow={savedNow}
        onStored={onStored}
      />
    </div>
  );
}

/**
 * Paste a cloud voice key: it is tried first (a short sample, not saved), and
 * saved only if the company accepts it, so a bad paste never replaces a good key.
 */
function CloudKey({
  engine,
  voice,
  edits,
  savedNow,
  onStored,
}: {
  engine: CloudEngine;
  voice: VoiceInfo;
  edits: VoiceEdits;
  savedNow: RefObject<VoiceInfo | null>;
  onStored: (v: VoiceInfo) => void;
}) {
  const { t, lang, dir } = useLanguage();
  const [value, setValue] = useState("");
  const [note, setNote] = useState<Note>(null);
  const [busy, setBusy] = useState(false);
  const provider = isolate(engineName(engine));
  const stored = voice.stored[engine];
  const id = `voice-key-${engine}`;

  const save = async () => {
    const key = cleanKey(value);
    const wrong = keyProblem(voice.keys[engine], value);
    if (wrong) {
      setNote({ key: keyProblemKey(wrong), tone: "error" });
      return;
    }
    const problem =
      engine === "azure"
        ? (regionProblem(edits.azure.region) ?? azureProblem(edits))
        : null;
    if (problem) {
      setNote({ key: problem, tone: "error" });
      return;
    }
    const changes = changesToSend(voice, edits);
    const spoken = keyTestLanguage(edits, engine, lang);
    setBusy(true);
    setNote({ key: "settings.keyTesting", tone: "ok" });
    try {
      await invoke<Spoken>("voice_test", {
        engine,
        text: i18n.getFixedT(spoken)(SAMPLE_KEY),
        language: spoken,
        changes,
        value: key,
      });
      await invoke("settings_set_key", {
        name: voice.keys[engine],
        value: key,
      });
      setValue(""); // the key never stays in the page
      // Keep the settings it was tested with (region, voices) too, unless others were
      // saved while it ran: voice may have been turned off.
      const v = await (sameSettings(voice, savedNow.current)
        ? invoke<VoiceInfo>("voice_save", { changes })
        : invoke<VoiceInfo>("voice_settings"));
      onStored({ ...v, system: voice.system });
      setNote({ key: "settings.keySavedWorks", tone: "ok" });
    } catch (e) {
      const code = (e as CmdError)?.code;
      setNote({
        key: stored && code === "auth" ? "wizard.keptOld" : voiceErrorKey(code),
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    try {
      await invoke("settings_delete_key", { name: voice.keys[engine] });
      onStored({ ...voice, stored: { ...voice.stored, [engine]: false } });
      setNote({ key: "settings.keyRemoved", tone: "ok" });
    } catch (e) {
      setNote({ key: voiceErrorKey((e as CmdError)?.code), tone: "error" });
    }
  };

  return (
    <>
      <p className="row">
        <span className="grow muted">
          {t(engine === "azure" ? "voice.azureGet" : "voice.elevenGet")}
        </span>
        <button
          type="button"
          className="quiet"
          onClick={() =>
            void invoke("open_key_page", { provider: voice.keys[engine] })
          }
        >
          {t("wizard.openPage", { provider })}
        </button>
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
          aria-label={t("wizard.keyLabel", { provider })}
          className="grow"
          type="password"
          dir={value ? "ltr" : dir}
          autoComplete="off"
          spellCheck={false}
          value={value}
          readOnly={busy}
          placeholder={t("settings.keyPlaceholder")}
          onChange={(e) => setValue(e.target.value)}
        />
        <button type="submit" disabled={busy || !value.trim()}>
          {t("wizard.saveTest")}
        </button>
        {stored && (
          <button
            type="button"
            className="quiet"
            disabled={busy}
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
    </>
  );
}
