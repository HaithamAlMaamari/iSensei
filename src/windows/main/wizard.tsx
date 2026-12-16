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
  type KeyStep,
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

export function SetupWizard({
  models,
  keys,
  arabicOcrMissing,
  onKeys,
  onClose,
  onUseLocal,
}: {
  models: ModelsInfo;
  keys: KeysStatus;
  arabicOcrMissing: boolean;
  onKeys: (k: KeysStatus) => void;
  /** `finished` is true when the user pressed Finish, not "Set up later". */
  onClose: (finished: boolean) => void;
  onUseLocal: () => void;
}) {
  const { t, lang } = useLanguage();
  const steps = keySteps(models);
  const total = steps.length + 2; // welcome, one per key, done
  const [index, setIndex] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);

  // Move focus to each step's heading so screen readers announce it.
  useEffect(() => {
    heading.current?.focus();
  }, [index]);

  const step = index >= 1 && index <= steps.length ? steps[index - 1] : null;
  const isDone = index === total - 1;
  const missing = missingSetupKeys(models, keys);
  const list = (names: string[]) =>
    names.map(providerInText).join(lang === "ar" ? "، " : " and ");

  const title = step
    ? t("wizard.keyTitle", { provider: providerInText(step.key) })
    : isDone
      ? t(missing.length ? "wizard.doneTitleNot" : "wizard.doneTitle")
      : t("wizard.introTitle");

  return (
    <section
      id="section-setup"
      className="wizard"
      aria-labelledby="wizard-title"
    >
      <p className="muted">
        {t("wizard.title")} · {t("wizard.stepOf", { n: index + 1, total })}
      </p>
      <h2 id="wizard-title" ref={heading} tabIndex={-1}>
        {title}
      </h2>

      {index === 0 && (
        <>
          <p>{t("wizard.intro1")}</p>
          <p>{t("wizard.intro2")}</p>
          <p className="muted">{t("wizard.intro3")}</p>
          <div className="row">
            <button type="button" onClick={() => setIndex(1)}>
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
          onStored={(v) => onKeys({ ...keys, [step.key]: v })}
          onBack={() => setIndex(index - 1)}
          onNext={() => setIndex(index + 1)}
        />
      )}

      {isDone && (
        <>
          {missing.length > 0 ? (
            <p className="note" data-tone="warn">
              {t("wizard.doneMissing", { providers: list(missing) })}
            </p>
          ) : (
            <p className="note" data-tone="ok">
              {t("wizard.doneReady")}
            </p>
          )}
          <p>
            {t("wizard.doneHow")} <kbd dir="ltr">Ctrl+Shift+Space</kbd>
          </p>
          {arabicOcrMissing && (
            <p className="note" data-tone="warn">
              {t("wizard.doneOcr")}
            </p>
          )}
          <div className="row">
            <button
              type="button"
              className="quiet"
              onClick={() => setIndex(index - 1)}
            >
              {t("wizard.back")}
            </button>
            <span className="grow" />
            <button type="button" onClick={() => onClose(true)}>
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
  onStored: (stored: boolean) => void;
  onBack: () => void;
  onNext: () => void;
}) {
  const { t } = useLanguage();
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
    try {
      await invoke("settings_set_key", {
        name: step.key,
        value: cleanKey(value),
      });
    } catch (e) {
      setBusy(false);
      fail(e as CmdError);
      return;
    }
    setValue(""); // the key never stays in the page
    onStored(true);
    await test();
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
          dir="ltr"
          autoComplete="off"
          spellCheck={false}
          value={value}
          placeholder={t("settings.keyPlaceholder")}
          onChange={(e) => setValue(e.target.value)}
          disabled={busy}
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
        <button type="button" className="quiet" onClick={onBack}>
          {t("wizard.back")}
        </button>
        <span className="grow" />
        {!works && !stored && (
          <button type="button" className="quiet" onClick={onNext}>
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
