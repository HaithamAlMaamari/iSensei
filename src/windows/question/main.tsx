import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { i18n, initI18n, isLanguage, useLanguage } from "../../i18n";
import { answerDirection, displayText } from "../../i18n/direction";
import { loadFonts } from "../../i18n/fonts";
import {
  boxSpeaks,
  describeOutcome,
  guideStarted,
  phaseKey,
  questionAfter,
  seconds,
  type Line,
  type Outcome,
  type Phase,
  type ProgressEvent,
  type View,
} from "./outcome";
import { measureBox, neededHeight } from "./fit";
import { spokenText, type Speech } from "./speech";
import { guideSpeech, type GuideCard } from "../overlay/guide";
import { hideBrowserMenu, type QuestionShortcut } from "../../lib/app";
import { Mark } from "../../lib/mark";
import "../../lib/theme.css";
import "./question.css";

initI18n();
loadFonts();
hideBrowserMenu();

// Typed-question box (small, focusable window). Owned by WP1; strings by WP6;
// the ask loop (Enter → read the window → brain → point or say why not) by WP5.
// Questions are typed. Answers are read aloud (v0.1.3): the same words the
// screen shows, in the answer's language.

interface TestPoint {
  x: number;
  y: number;
}

interface Diagnostics {
  dpiAwareness: string;
  monitors: unknown[];
  overlays: { coversMonitor: boolean }[];
}

/** Voice is a bonus: if it can't speak, the answer is still on screen. */
function speak(speech: Speech | null) {
  if (speech) invoke("voice_say", { ...speech }).catch(() => {});
}

/** Longest question the sidecar accepts. */
const MAX_QUESTION = 2000;
const questionLength = (text: string) => [...text.trim()].length;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function QuestionWindow() {
  const { t, lang, dir, setLanguage } = useLanguage();
  const [text, setText] = useState("");
  const [showTests, setShowTests] = useState(false);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState<Phase | null>(null);
  const [view, setView] = useState<View | null>(null);
  const [last, setLast] = useState<Outcome["timings"]>(undefined);
  const [guide, setGuide] = useState(false);
  const [shortcut, setShortcut] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLElement>(null);

  // Grow the window to fit a long answer (and shrink it back), so the
  // Open setup button is never cut off. Fonts arriving late can rewrap text.
  const asked = useRef(0);
  const fit = () => {
    if (!box.current) return;
    const height = neededHeight(measureBox(box.current));
    if (height === asked.current) return;
    asked.current = height;
    invoke("fit_question_box", { height }).catch(() => {});
  };
  useLayoutEffect(fit);
  useEffect(() => {
    document.fonts.addEventListener("loadingdone", fit);
    return () => document.fonts.removeEventListener("loadingdone", fit);
  }, []);

  useEffect(() => {
    const un = getCurrentWebviewWindow().listen<ProgressEvent>(
      "isensei://ask-progress",
      ({ payload }) => setBusy((b) => (b ? payload.phase : b)),
    );
    return () => {
      un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    invoke<QuestionShortcut>("question_shortcut").then(
      (s) => setShortcut(s.name),
      () => {},
    );
  }, []);

  const say = (o: Outcome) => {
    if (!boxSpeaks(o)) return;
    const speechLang = isLanguage(o.language) ? o.language : lang;
    speak(spokenText(o, i18n.getFixedT(speechLang)));
  };

  // The last question asked. An answer only touches the field while it still holds
  // that question: the person may be typing the next one by then.
  const lastAsked = useRef("");
  const clearAsked = () => setText((t) => (t === lastAsked.current ? "" : t));
  const selectAsked = () => {
    selectQuestion.current = input.current?.value === lastAsked.current;
  };

  // Put away with the shortcut or Alt+F4: the question was dropped, as with Esc.
  useEffect(() => {
    const un = getCurrentWebviewWindow().listen(
      "isensei://question-closed",
      () => {
        setBusy(null);
        setView(null);
        // New typing replaces a question that was asked, not one never sent.
        if (input.current?.value === lastAsked.current) input.current.select();
      },
    );
    return () => {
      un.then((f) => f());
    };
  }, []);

  // While a guide runs this box is hidden, but its page still reads each step aloud.
  useEffect(() => {
    const un = getCurrentWebviewWindow().listen<GuideCard>(
      "isensei://guide",
      ({ payload }) => {
        const speechLang = isLanguage(payload.language)
          ? payload.language
          : lang;
        speak(guideSpeech(payload, speechLang, i18n.getFixedT(speechLang)));
        if (payload.state === "done") clearAsked();
      },
    );
    return () => {
      un.then((f) => f());
    };
  }, [lang]);

  const ask = (question: string) => {
    setView(null);
    setStatus("");
    setBusy("reading");
    lastAsked.current = question;
    invoke<Outcome>("ask_question", { text: question, guide })
      .then((o) => {
        if (o.kind === "cancelled") return;
        setBusy(null);
        setLast(o.timings);
        if (guideStarted(o)) setGuide(false);
        const next = questionAfter(o.kind, o.guiding);
        if (next === "clear") clearAsked();
        if (next === "select") selectAsked();
        setView(o.guiding ? null : describeOutcome(o, lang));
        say(o);
      })
      .catch(() => {
        setBusy(null);
        selectAsked();
        setView({ tone: "error", lines: [{ key: "answer.failed" }] });
      });
  };

  // After an answer that didn't point, select the question once it is drawn,
  // so the next one typed replaces it.
  const selectQuestion = useRef(false);
  useEffect(() => {
    if (selectQuestion.current && !busy) {
      selectQuestion.current = false;
      input.current?.focus();
      input.current?.select();
    }
  }, [busy, view]);

  useEffect(() => {
    const focus = () => input.current?.focus();
    focus();
    window.addEventListener("focus", focus);
    return () => window.removeEventListener("focus", focus);
  }, []);

  const report = (e: unknown) => setStatus(String(e));

  // Esc closes the box wherever focus is in it, also after a click on one of
  // its buttons (language, Tests, Open setup).
  useEffect(() => {
    const onEsc = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.preventDefault();
      // Also drops the window read that started when the box opened.
      invoke("cancel_question").catch(report);
      setBusy(null);
      setView(null);
      // The box can open again with this text. If it was asked, typing replaces it;
      // a question never sent stays as it is.
      if (input.current?.value === lastAsked.current) input.current.select();
      invoke("hide_question_box").catch(report);
    };
    window.addEventListener("keydown", onEsc);
    return () => window.removeEventListener("keydown", onEsc);
  }, []);

  const length = questionLength(text);
  const tooLong = length > MAX_QUESTION;

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (
      e.key === "Enter" &&
      !busy &&
      text.trim() &&
      !tooLong &&
      !e.nativeEvent.isComposing
    ) {
      ask(text);
    }
  };

  const flyToMouse = async () => {
    for (let n = 3; n > 0; n--) {
      setStatus(t("question.countdown", { n }));
      await sleep(1000);
    }
    const p = await invoke<TestPoint>("point_at_mouse");
    setStatus(`→ (${p.x}, ${p.y})`);
  };

  const tour = async () => {
    const points = await invoke<TestPoint[]>("overlay_test_points");
    for (const [i, p] of points.entries()) {
      setStatus(`${i + 1}/${points.length} → (${p.x}, ${p.y})`);
      await invoke("point_at", {
        x: p.x,
        y: p.y,
        label: `${i + 1}/${points.length}`,
        showTarget: true,
      });
      await sleep(1600);
    }
    await invoke("hide_pointer");
  };

  const diagnostics = async () => {
    const d = await invoke<Diagnostics>("overlay_diagnostics");
    const ok = d.overlays.filter((o) => o.coversMonitor).length;
    setStatus(
      [
        `DPI ${d.dpiAwareness}`,
        t("question.monitors", { count: d.monitors.length }),
        t("question.overlaysExact", { ok, total: d.overlays.length }),
      ].join(" · "),
    );
    await navigator.clipboard.writeText(JSON.stringify(d, null, 2)).then(
      () => setStatus((s) => `${s} · ${t("question.copied")}`),
      () => {},
    );
  };

  return (
    <main ref={box} className="box" lang={lang} dir={dir}>
      <div className="field">
        <Mark size={26} />
        <input
          ref={input}
          dir={text ? "auto" : dir}
          value={text}
          placeholder={t("question.placeholder")}
          aria-label={t("question.placeholder")}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKeyDown}
          aria-busy={busy !== null}
        />
      </div>
      <label className="guide">
        <input
          type="checkbox"
          checked={guide}
          disabled={busy !== null}
          onChange={(e) => setGuide(e.target.checked)}
        />
        {t("guide.option")}
      </label>
      {guide && !busy && !view && (
        <>
          <p className="guide-note">{t("guide.selectFirst")}</p>
          <p className="guide-note">{t("guide.optionNote")}</p>
        </>
      )}
      {busy && (
        <div className="answer working" role="status">
          <span className="spinner" aria-hidden="true" />
          {t(phaseKey(busy))}
          <span className="key">
            <kbd dir="ltr">Esc</kbd> {t("answer.stop")}
          </span>
        </div>
      )}
      {!busy && tooLong && (
        <div className="answer" data-tone="warn" role="status">
          <p>{t("question.tooLong", { length, max: MAX_QUESTION })}</p>
        </div>
      )}
      {!busy && !tooLong && view && (
        <div
          className="answer"
          data-tone={view.tone}
          role="status"
          onCopy={copyPlain}
        >
          <div className="lines">
            {view.lines.map((line, i) => (
              <AnswerLine key={i} line={line} />
            ))}
          </div>
          {view.settings && (
            <button
              type="button"
              onClick={() => {
                // What it says may no longer be true after a visit there. An answer
                // that only couldn't be read aloud still is.
                if (view.settings !== "voice") setView(null);
                invoke("open_settings", { section: view.settings }).catch(
                  report,
                );
              }}
            >
              {t(
                view.settings === "setup"
                  ? "answer.openSetup"
                  : "answer.openSettings",
              )}
            </button>
          )}
        </div>
      )}
      <div className="row">
        <span className="grow hint">
          {!busy && (
            <>
              <Key k="Enter" action={t("question.hintAsk")} />
              <Key k="Esc" action={t("question.hintClose")} />
            </>
          )}
          {shortcut && <Key k={shortcut} action={t("question.hintOpen")} />}
        </span>
        <button
          type="button"
          lang={lang === "ar" ? "en" : "ar"}
          onClick={() => setLanguage(lang === "ar" ? "en" : "ar")}
        >
          {t("language.switchTo")}
        </button>
        <button
          type="button"
          className="quiet"
          aria-expanded={showTests}
          onClick={() => setShowTests(!showTests)}
        >
          {t("question.tests")}
        </button>
      </div>
      {showTests && (
        <div className="row">
          <button type="button" onClick={() => flyToMouse().catch(report)}>
            {t("question.flyToMouse")}
          </button>
          <button type="button" onClick={() => tour().catch(report)}>
            {t("question.tour")}
          </button>
          <button type="button" onClick={() => diagnostics().catch(report)}>
            {t("question.diagnostics")}
          </button>
        </div>
      )}
      {showTests && last && (
        <div className="row">
          {t("question.timings", {
            total: seconds(last.total),
            read: seconds(last.read),
            models: seconds(last.models),
            rounds: last.rounds,
            check: seconds(last.recheck),
          })}
        </div>
      )}
      {status && (
        <div className="row" dir="auto">
          {status}
        </div>
      )}
    </main>
  );
}

/** Copies an answer without the marks that keep its order on screen: a formula pasted
 * with one in front is only text to a spreadsheet. */
function copyPlain(e: React.ClipboardEvent) {
  const text = String(window.getSelection() ?? "");
  e.clipboardData.setData("text/plain", text.replace(/[\u2066-\u2069]/g, ""));
  e.preventDefault();
}

/** One line of an answer: our own wording, or the model's words in their own language. */
function AnswerLine({ line }: { line: Line }) {
  const { t } = useLanguage();
  if ("text" in line) {
    return (
      <p
        dir={answerDirection(line.text, line.lang)}
        lang={line.lang ?? undefined}
      >
        {displayText(line.text)}
      </p>
    );
  }
  return <p>{t(line.key, line.options ?? {})}</p>;
}

/** A key name (always Latin, left-to-right) and what it does. */
function Key({ k, action }: { k: string; action: string }) {
  return (
    <span className="key">
      <kbd dir="ltr">{k}</kbd> {action}
    </span>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <QuestionWindow />
  </React.StrictMode>,
);
