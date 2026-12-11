import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { initI18n, useLanguage } from "../../i18n";
import { loadFonts } from "../../i18n/fonts";
import "./question.css";

initI18n();
loadFonts();

// Typed-question box (small, focusable window). Owned by WP1; strings by WP6.
// Typed questions only in v1; voice comes later.

interface TestPoint {
  x: number;
  y: number;
}

interface Diagnostics {
  dpiAwareness: string;
  monitors: unknown[];
  overlays: { coversMonitor: boolean }[];
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function QuestionWindow() {
  const { t, lang, dir, setLanguage } = useLanguage();
  const [text, setText] = useState("");
  const [showTests, setShowTests] = useState(false);
  const [status, setStatus] = useState("");
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const focus = () => input.current?.focus();
    focus();
    window.addEventListener("focus", focus);
    return () => window.removeEventListener("focus", focus);
  }, []);

  const report = (e: unknown) => setStatus(String(e));

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      invoke("hide_question_box").catch(report);
    } else if (e.key === "Enter" && text.trim() && !e.nativeEvent.isComposing) {
      invoke("submit_question", { text })
        .then(() => setText(""))
        .catch(report);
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
    <main className="box" lang={lang} dir={dir}>
      <input
        ref={input}
        dir="auto"
        value={text}
        placeholder={t("question.placeholder")}
        aria-label={t("question.placeholder")}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={onKeyDown}
      />
      <div className="row">
        <span className="grow hint">
          <Key k="Enter" action={t("question.hintAsk")} />
          <Key k="Esc" action={t("question.hintClose")} />
          <Key k="Ctrl+Shift+Space" action={t("question.hintOpen")} />
        </span>
        <button
          type="button"
          lang={lang === "ar" ? "en" : "ar"}
          onClick={() => setLanguage(lang === "ar" ? "en" : "ar")}
        >
          {t("language.switchTo")}
        </button>
        <button type="button" onClick={() => setShowTests(!showTests)}>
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
      {status && (
        <div className="row" dir="auto">
          {status}
        </div>
      )}
    </main>
  );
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
