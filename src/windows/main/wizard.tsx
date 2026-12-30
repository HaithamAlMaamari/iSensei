import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useLanguage } from "../../i18n";
import {
  errorKey,
  providerInText,
  roleKey,
  type KeysStatus,
  type ModelsInfo,
} from "./settings";
import {
  KEY_PAGES,
  cleanKey,
  keyProblem,
  keyProblemKey,
  keySteps,
  missingSetupKeys,
  modelChecks,
  type KeyStep,
  type ModelCheck,
} from "./setup";

// First-run setup (v0.1.1): a short guided walk through the API keys a new user
// needs, testing each key right after it is saved. Opens at start when a key is
// missing or setup was never finished, and from the question box's "Open setup".

interface CmdError {
  code?: string;
  message?: string;
}

interface CheckReply {
  ok: boolean;
  error?: CmdError | null;
}

type Result = {
  tone: "ok" | "error";
  key: string;
  vars?: Record<string, string>;
} | null;

/** Test every required role that uses a key; the first failure wins. */
export async function testRoles(roles: string[]): Promise<CmdError | null> {
  for (const role of roles) {
    try {
      const r = await invoke<CheckReply>("settings_check_role", { role });
      if (!r.ok) return r.error ?? { code: "failed" };
    } catch (e) {
      return e as CmdError;
    }
  }
  return null;
}

/** Codes that mean the key itself is wrong, so it must not replace a saved one. */
const KEY_REJECTED = new Set(["auth"]);

export interface TryResult {
  /** The key is now saved (it worked, or failed for a reason that isn't the key). */
  saved: boolean;
  /** Why the test failed, or `null` when it passed. */
  error: CmdError | null;
}

/**
 * Test a pasted key on the roles that use it before saving it, so a bad paste
 * never replaces a good saved key. A key that the provider rejects is not saved;
 * one that fails for another reason (no credit, network) is saved, since the key
 * itself may be fine.
 */
export async function tryAndSaveKey(
  name: string,
  value: string,
  roles: string[],
): Promise<TryResult> {
  let error: CmdError | null = null;
  if (roles.length > 0) {
    try {
      const r = await invoke<CheckReply>("settings_test_key", {
        name,
        value,
        roles,
      });
      if (!r.ok) error = r.error ?? { code: "failed" };
    } catch (e) {
      error = e as CmdError;
    }
  }
  if (error && KEY_REJECTED.has(error.code ?? "")) {
    return { saved: false, error };
  }
  try {
    await invoke("settings_set_key", { name, value });
  } catch (e) {
    return { saved: false, error: e as CmdError };
  }
  return { saved: true, error };
}

/** Where each required model stands on the last step. */
type CheckState = "checking" | "ok" | "missing" | CmdError;

interface WizardProps {
  models: ModelsInfo;
  keys: KeysStatus;
  /** Opens the question box; `null` when no shortcut could be had ("Before you start" says so). */
  shortcut: string | null;
  arabicOcrMissing: boolean;
  /** Arabic answers would go unheard: no Arabic voice and no cloud voice. */
  arabicVoiceMissing: boolean;
  onStored: (name: string) => void;
  /** `finished` is true when both keys passed and the user pressed Finish; setup opens again at the next start otherwise. */
  onClose: (finished: boolean) => void;
  onUseLocal: () => void;
}

/** Starts again when the models change to ones that need other keys. With no key to
 * add there is only the test, so any other model starts it again. */
export function SetupWizard(props: WizardProps) {
  const steps = keySteps(props.models);
  const { picker, checker } = props.models.roles;
  const id = JSON.stringify(steps.length > 0 ? steps : [picker, checker]);
  const [openedWith] = useState(id);
  return <WizardSteps key={id} {...props} takeFocus={id === openedWith} />;
}

function WizardSteps({
  models,
  keys,
  shortcut,
  arabicOcrMissing,
  arabicVoiceMissing,
  onStored,
  onClose,
  onUseLocal,
  takeFocus,
}: WizardProps & {
  /** False when it starts again while the user works in another section. */
  takeFocus: boolean;
}) {
  const { t, lang } = useLanguage();
  const steps = keySteps(models);
  // Welcome, one per key, done. With no key to add, only the last page is left.
  const total = steps.length > 0 ? steps.length + 2 : 1;
  const [index, setIndex] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);

  // Move focus to each step's heading so screen readers announce it.
  const focused = useRef(takeFocus ? -1 : 0);
  useEffect(() => {
    if (focused.current !== index) heading.current?.focus();
    focused.current = index;
  }, [index]);

  const step = index >= 1 && index <= steps.length ? steps[index - 1] : null;
  const isDone = index === total - 1;
  const missing = missingSetupKeys(models, keys);
  const toCheck = modelChecks(models);
  const [checks, setChecks] = useState<Record<string, CheckState>>({});

  // Arriving at the last step tests both models, saved keys and local ones alike, so
  // "ready" is only said when both really answer (key, credit, model name, running).
  const runId = useRef(0);
  const missingKey = (c: ModelCheck) => c.key !== null && !keys[c.key];
  const startTests = () => {
    const id = ++runId.current;
    for (const c of toCheck) {
      if (missingKey(c)) continue;
      void testRoles(c.roles).then((err) => {
        if (runId.current === id) {
          setChecks((all) => ({ ...all, [c.id]: err ?? "ok" }));
        }
      });
    }
  };
  const runChecks = () => {
    setChecks(
      Object.fromEntries(
        toCheck.map((c) => [c.id, missingKey(c) ? "missing" : "checking"]),
      ),
    );
    startTests();
  };
  const go = (i: number) => {
    setIndex(i);
    if (i === total - 1) runChecks();
  };
  // With no key to add, the last step is the first one shown.
  useEffect(() => {
    if (total === 1) startTests();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, when it opens
  }, []);

  const failed = toCheck.filter((c) => typeof checks[c.id] === "object");
  const ready =
    isDone && toCheck.length > 0 && toCheck.every((c) => checks[c.id] === "ok");
  const checking =
    isDone && toCheck.some((c) => (checks[c.id] ?? "checking") === "checking");
  const list = (names: string[]) =>
    names.map(providerInText).join(lang === "ar" ? "، " : " and ");

  const title = step
    ? t("wizard.keyTitle", { provider: providerInText(step.key) })
    : isDone
      ? t(ready ? "wizard.doneTitle" : "wizard.doneTitleNot")
      : t("wizard.introTitle");

  return (
    <section
      id="section-setup"
      className="wizard"
      aria-labelledby="wizard-title"
    >
      <p className="muted">
        {t("wizard.title")}
        {total > 1 && ` · ${t("wizard.stepOf", { n: index + 1, total })}`}
      </p>
      <h2 id="wizard-title" ref={heading} tabIndex={-1}>
        {title}
      </h2>

      {index === 0 && !isDone && (
        <>
          <p>{t("wizard.intro1")}</p>
          <p>{t("wizard.intro2")}</p>
          <p className="muted">{t("wizard.intro3")}</p>
          <div className="row">
            <button type="button" onClick={() => go(1)}>
              {t("wizard.start")}
            </button>
            <button
              type="button"
              className="quiet"
              onClick={() => onClose(false)}
            >
              {t("wizard.later")}
            </button>
            <span className="grow" />
            <button type="button" className="link" onClick={onUseLocal}>
              {t("wizard.useLocal")}
            </button>
          </div>
        </>
      )}

      {step && (
        <KeyStepView
          key={step.key}
          step={step}
          stored={keys[step.key] === true}
          onStored={() => onStored(step.key)}
          onBack={() => setIndex(index - 1)}
          onNext={() => go(index + 1)}
        />
      )}

      {isDone && (
        <>
          {checking && (
            <p className="note" role="status">
              {t("wizard.doneChecking")}
            </p>
          )}
          {!checking && missing.length > 0 && (
            <p className="note" data-tone="warn">
              {t("wizard.doneMissing", { providers: list(missing) })}
            </p>
          )}
          {!checking &&
            failed.map((c) => (
              <p key={c.id} className="note" data-tone="error" role="alert">
                {t(errorKey((checks[c.id] as CmdError).code), {
                  provider: providerInText(c.id),
                })}
              </p>
            ))}
          {!checking && failed.length > 0 && (
            <p className="row">
              <span className="grow muted">
                {t(
                  failed.some((c) => c.key !== null)
                    ? "wizard.doneFix"
                    : "wizard.doneFixLocal",
                )}
              </span>
              <button type="button" className="quiet" onClick={runChecks}>
                {t("wizard.testAgain")}
              </button>
            </p>
          )}
          {ready && (
            <p className="note" data-tone="ok">
              {t("wizard.doneReady")}
            </p>
          )}
          {shortcut && (
            <p>
              {t("wizard.doneHow")} <kbd dir="ltr">{shortcut}</kbd>
            </p>
          )}
          {arabicOcrMissing && (
            <p className="note" data-tone="warn">
              {t("wizard.doneOcr")}
            </p>
          )}
          <p className="muted">
            {t(
              arabicVoiceMissing
                ? "wizard.doneVoiceNoArabic"
                : "wizard.doneVoice",
            )}
          </p>
          <div className="row">
            {index > 0 && (
              <button
                type="button"
                className="quiet"
                onClick={() => setIndex(index - 1)}
              >
                {t("wizard.back")}
              </button>
            )}
            <span className="grow" />
            <button type="button" onClick={() => onClose(ready)}>
              {t("wizard.finish")}
            </button>
          </div>
        </>
      )}
    </section>
  );
}

function KeyStepView({
  step,
  stored,
  onStored,
  onBack,
  onNext,
}: {
  step: KeyStep;
  stored: boolean;
  onStored: () => void;
  onBack: () => void;
  onNext: () => void;
}) {
  const { t, dir } = useLanguage();
  const provider = providerInText(step.key);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Result>(
    stored ? { tone: "ok", key: "wizard.savedEarlier" } : null,
  );
  const works = result?.tone === "ok" && result.key === "wizard.works";

  const fail = (e: CmdError | null) =>
    setResult({ tone: "error", key: errorKey(e?.code) });

  const test = async () => {
    setBusy(true);
    setResult(null);
    const err = await testRoles(step.roles);
    setBusy(false);
    if (err) fail(err);
    else setResult({ tone: "ok", key: "wizard.works" });
  };

  const saveAndTest = async () => {
    const problem = keyProblem(step.key, value);
    if (problem) {
      setResult({
        tone: "error",
        key: keyProblemKey(problem),
        vars:
          problem.code === "otherProvider"
            ? { owner: providerInText(problem.owner) }
            : undefined,
      });
      return;
    }
    setBusy(true);
    setResult(null);
    const r = await tryAndSaveKey(step.key, cleanKey(value), step.roles);
    setBusy(false);
    if (r.saved) {
      setValue(""); // the key never stays in the page
      onStored();
    }
    if (!r.error) {
      setResult({ tone: "ok", key: "wizard.works" });
    } else if (!r.saved && stored) {
      // The new key was rejected; the one saved before is untouched.
      setResult({ tone: "error", key: "wizard.keptOld" });
    } else {
      fail(r.error);
    }
  };

  const id = `wizard-key-${step.key}`;
  return (
    <>
      {step.roles.map((r) => (
        <p key={r}>
          <strong>{t(roleKey(r) ?? r)}:</strong>{" "}
          {t(r === "picker" ? "wizard.forPicker" : "wizard.forChecker")}
        </p>
      ))}
      <ol>
        <li>
          {t("wizard.get1", { provider })}{" "}
          {KEY_PAGES.includes(step.key) && (
            <button
              type="button"
              className="quiet"
              onClick={() =>
                void invoke("open_key_page", { provider: step.key }).catch(
                  () => {},
                )
              }
            >
              {t("wizard.openPage", { provider })}
            </button>
          )}
        </li>
        <li>{t("wizard.get2")}</li>
        <li>{t("wizard.get3")}</li>
      </ol>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          void saveAndTest();
        }}
      >
        <label htmlFor={id} className="visually-hidden">
          {t("wizard.keyLabel", { provider })}
        </label>
        <input
          id={id}
          className="grow"
          type="password"
          dir={value ? "ltr" : dir}
          autoComplete="off"
          spellCheck={false}
          value={value}
          placeholder={t("settings.keyPlaceholder")}
          onChange={(e) => setValue(e.target.value)}
          readOnly={busy}
        />
        <button type="submit" disabled={busy || !value.trim()}>
          {t(busy ? "wizard.testing" : "wizard.saveTest")}
        </button>
        {stored && !value.trim() && (
          <button
            type="button"
            className="quiet"
            disabled={busy}
            onClick={() => void test()}
          >
            {t("wizard.testAgain")}
          </button>
        )}
      </form>
      {result && (
        <p className="note" data-tone={result.tone} role="status">
          {t(result.key, { provider, ...result.vars })}
        </p>
      )}
      <div className="row">
        <button
          type="button"
          className="quiet"
          disabled={busy}
          onClick={onBack}
        >
          {t("wizard.back")}
        </button>
        <span className="grow" />
        {!works && !stored && (
          <button
            type="button"
            className="quiet"
            disabled={busy}
            onClick={onNext}
          >
            {t("wizard.skip")}
          </button>
        )}
        <button type="button" disabled={busy || !stored} onClick={onNext}>
          {t("wizard.next")}
        </button>
      </div>
    </>
  );
}
