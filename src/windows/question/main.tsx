import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { directionOf, type Language } from "../../lib/app";
import { STRINGS } from "./strings";
import "./question.css";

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
  const [lang, setLang] = useState<Language>(
    navigator.language.toLowerCase().startsWith("ar") ? "ar" : "en",
  );
  const [text, setText] = useState("");
  const [showTests, setShowTests] = useState(false);
  const [status, setStatus] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const t = STRINGS[lang];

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
      setStatus(t.countdown(n));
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
      `DPI ${d.dpiAwareness} · ${d.monitors.length} monitor(s) · ${ok}/${d.overlays.length} overlays exact`,
    );
    await navigator.clipboard.writeText(JSON.stringify(d, null, 2)).then(
      () => setStatus((s) => `${s} · ${t.copied}`),
      () => {},
    );
  };

  return (
    <main className="box" lang={lang} dir={directionOf(lang)}>
      <input
        ref={input}
        dir="auto"
        value={text}
        placeholder={t.placeholder}
        aria-label={t.placeholder}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={onKeyDown}
      />
      <div className="row">
        <span className="grow">{t.hint}</span>
        <button
          type="button"
          onClick={() => setLang(lang === "ar" ? "en" : "ar")}
        >
          {t.language}
        </button>
        <button type="button" onClick={() => setShowTests(!showTests)}>
          {t.tests}
        </button>
      </div>
      {showTests && (
        <div className="row">
          <button type="button" onClick={() => flyToMouse().catch(report)}>
            {t.flyToMouse}
          </button>
          <button type="button" onClick={() => tour().catch(report)}>
            {t.tour}
          </button>
          <button type="button" onClick={() => diagnostics().catch(report)}>
            {t.diagnostics}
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

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <QuestionWindow />
  </React.StrictMode>,
);
