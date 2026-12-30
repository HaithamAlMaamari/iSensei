import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  frameAt,
  toLocal,
  type FlightEvent,
  type FrameState,
  type Point,
  type ScreenRect,
} from "./flight";
import {
  i18n,
  initI18n,
  isLanguage,
  textDirection,
  currentLanguage,
} from "../../i18n";
import { answerDirection, displayText } from "../../i18n/direction";
import { bubbleSide, lookingLines, noteLines } from "./note";
import { cardFades, cardLines, cardStays, type GuideCardEvent } from "./guide";
import { bubbleLayout, withHeight, type Box } from "../../i18n/bubble";
import { loadFonts } from "../../i18n/fonts";
import { directionOf } from "../../lib/app";
import "../../lib/theme.css";
import "../../i18n/bubble.css";
import "./overlay.css";

initI18n();
loadFonts();

// Cursor overlay window (one per monitor). Owned by WP1.
// Transparent and click-through: it only draws. It never clicks or types.
// Safety (WP5): if anything here throws, the window draws nothing at all; it never
// shows an error page over the user's screen.

/** How long an answer stays beside the pointer before both fade away. */
const ANSWER_MS = 60_000;

const POINTER_W = 24;
const POINTER_H = 30;

interface View {
  frame: FrameState;
  event: FlightEvent | null;
}

function OverlayWindow() {
  const [view, setView] = useState<View>({
    frame: { kind: "hidden", done: true },
    event: null,
  });
  const [card, setCard] = useState<GuideCardEvent | null>(null);
  const raf = useRef(0);

  useEffect(() => {
    const win = getCurrentWebviewWindow();

    const report = () =>
      invoke("overlay_page_report", {
        report: {
          innerWidth: window.innerWidth,
          innerHeight: window.innerHeight,
          devicePixelRatio: window.devicePixelRatio,
        },
      }).catch(() => {});
    report();
    window.addEventListener("resize", report);

    const unFlight = win.listen<FlightEvent>(
      "isensei://flight",
      ({ payload }) => {
        cancelAnimationFrame(raf.current);
        setCard(null);
        const start = performance.now();
        const tick = (now: number) => {
          const frame = frameAt(payload.legs, now - start);
          setView({ frame, event: payload });
          const finished =
            frame.kind === "landed" || (frame.kind === "hidden" && frame.done);
          if (!finished) raf.current = requestAnimationFrame(tick);
        };
        raf.current = requestAnimationFrame(tick);
      },
    );
    const unHide = win.listen("isensei://hide", () => {
      cancelAnimationFrame(raf.current);
      setView({ frame: { kind: "hidden", done: true }, event: null });
      setCard(null);
    });
    const unCard = win.listen<GuideCardEvent>(
      "isensei://guide-card",
      ({ payload }) => setCard(payload),
    );

    return () => {
      cancelAnimationFrame(raf.current);
      window.removeEventListener("resize", report);
      unFlight.then((f) => f());
      unHide.then((f) => f());
      unCard.then((f) => f());
    };
  }, []);

  // Hide a landed answer after a while, unless a newer flight replaced it.
  // In a guide it stays until the step is done; the core hides it.
  const guiding = view.event?.note?.guide?.unavailable === false;
  const landed =
    view.frame.kind === "landed" && !guiding ? view.event?.id : undefined;
  useEffect(() => {
    if (landed === undefined) return;
    const timer = setTimeout(() => {
      setView((v) =>
        v.event?.id === landed
          ? { frame: { kind: "hidden", done: true }, event: null }
          : v,
      );
    }, ANSWER_MS);
    return () => clearTimeout(timer);
  }, [landed]);

  useEffect(() => {
    if (!card || !cardFades(card.card.state)) return;
    const timer = setTimeout(() => setCard(null), cardStays(card.card));
    return () => clearTimeout(timer);
  }, [card]);

  const { frame, event } = view;
  if (card && !card.beside) return <Card event={card} />;
  if (!event) return null;
  const monitor = event.monitor;
  const target =
    event.target && targetOnThisMonitor(event.target, event)
      ? toLocal(event.target, monitor)
      : null;
  const at = frame.kind === "hidden" ? null : toLocal(frame.at, monitor);
  // The step is done: its words stay, the pointer goes.
  if (card) {
    return at && frame.kind === "landed" && event.note ? (
      <NoteBubble at={at} event={event} looking opened={card.card.opened} />
    ) : null;
  }

  return (
    <>
      {target && <Target at={target} />}
      {at && frame.kind === "landed" && <Landing at={at} />}
      {at && <Pointer at={at} />}
      {at && frame.kind === "landed" && event.label && !event.note && (
        <Label at={at} text={event.label} />
      )}
      {at && frame.kind === "landed" && event.note && (
        <NoteBubble at={at} event={event} />
      )}
    </>
  );
}

function targetOnThisMonitor(p: Point, e: FlightEvent): boolean {
  const m = e.monitor;
  return (
    p.x >= m.x && p.x < m.x + m.width && p.y >= m.y && p.y < m.y + m.height
  );
}

/** The second cursor. Its tip is the SVG's (0, 0), so it sits exactly on the point. */
function Pointer({ at }: { at: Point }) {
  return (
    <div
      className="pointer"
      style={{ transform: `translate3d(${at.x}px, ${at.y}px, 0)` }}
    >
      <svg
        width={POINTER_W}
        height={POINTER_H}
        viewBox="0 0 24 30"
        aria-hidden="true"
      >
        <path
          d="M0 0 L0 23 L6.2 17.6 L10.4 27.4 L14.6 25.6 L10.4 16 L18.6 16 Z"
          style={{ fill: "var(--marker)", stroke: "var(--ink)" }}
          strokeWidth="1.6"
          strokeLinejoin="round"
        />
      </svg>
    </div>
  );
}

const LANDING_R = 18;

/**
 * Where the pointer landed: a soft marker ring around its tip, the same shape
 * as the app icon. Drawn under the pointer, only once it has landed.
 */
function Landing({ at }: { at: Point }) {
  return (
    <div
      className="landing"
      style={{
        transform: `translate3d(${at.x - LANDING_R}px, ${at.y - LANDING_R}px, 0)`,
      }}
    >
      <svg
        width={2 * LANDING_R}
        height={2 * LANDING_R}
        viewBox={`0 0 ${2 * LANDING_R} ${2 * LANDING_R}`}
        aria-hidden="true"
      >
        {/* Ink under the yellow, so the ring shows on white and yellow too. */}
        <circle
          cx={LANDING_R}
          cy={LANDING_R}
          r={LANDING_R - 3}
          style={{ fill: "var(--marker)", stroke: "var(--ink)" }}
          fillOpacity="0.16"
          strokeWidth="5"
        />
        <circle
          cx={LANDING_R}
          cy={LANDING_R}
          r={LANDING_R - 3}
          style={{ fill: "none", stroke: "var(--marker)" }}
          strokeWidth="2.5"
        />
      </svg>
    </div>
  );
}

/**
 * Explanation bubble beside the pointer. It opens on the reading side of its
 * text (right for English, left for Arabic) and flips near the monitor edges.
 * The pointer itself never mirrors. See src/i18n/bubble.ts.
 */
function Label({ at, text }: { at: Point; text: string }) {
  const dir = textDirection(text, directionOf(currentLanguage()));
  const [ref, height] = useHeight();
  const b = bubbleLayout(
    at,
    { width: window.innerWidth, height: window.innerHeight },
    dir,
    withHeight(height),
  );
  return (
    <div
      ref={ref}
      className="bubble"
      dir="auto"
      data-dir={dir}
      data-side={b.side}
      data-vertical={b.vertical}
      style={{
        transform: `translate3d(${b.x}px, ${b.y}px, 0) translate(${b.shift})`,
      }}
    >
      {text}
    </div>
  );
}

/**
 * The answer beside the pointer: the model's words (or "Click here."), any
 * delete/send/pay warning, and how sure it is. Fixed wording follows the
 * question's language so the bubble reads as one language.
 */
function NoteBubble({
  at,
  event,
  looking = false,
  opened,
}: {
  at: Point;
  event: FlightEvent;
  looking?: boolean;
  /** What the last press opened, which the words must not cover. */
  opened?: ScreenRect | null;
}) {
  const note = event.note;
  const [ref, height] = useHeight();
  if (!note) return null;
  const lang = isLanguage(note.language) ? note.language : currentLanguage();
  const t = i18n.getFixedT(lang);
  const lines = looking ? lookingLines(note) : noteLines(note);
  const dir = lang === "ar" ? "rtl" : "ltr";
  const monitor = event.monitor;
  const clear = opened ?? note.beside;
  const b = bubbleLayout(
    at,
    { width: window.innerWidth, height: window.innerHeight },
    bubbleSide(note, dir, looking),
    withHeight(height),
    clear ? localBox(clear, monitor) : undefined,
  );
  return (
    <div
      ref={ref}
      className={`bubble answer${note.risk.length > 0 && !looking ? " risky" : ""}`}
      lang={lang}
      dir={dir}
      data-dir={dir}
      data-side={b.side}
      data-vertical={b.vertical}
      style={{
        transform: `translate3d(${b.x}px, ${b.y}px, 0) translate(${b.shift})`,
      }}
    >
      {lines.map((l, i) => (
        <div
          key={i}
          className={`line ${l.kind}`}
          dir={"text" in l ? answerDirection(l.text, note.language) : dir}
        >
          {"text" in l ? displayText(l.text) : t(l.key, l.options ?? {})}
        </div>
      ))}
    </div>
  );
}

function localBox(r: ScreenRect, monitor: FlightEvent["monitor"]): Box {
  const from = toLocal({ x: r.left, y: r.top }, monitor);
  const to = toLocal({ x: r.right, y: r.bottom }, monitor);
  return { left: from.x, top: from.y, right: to.x, bottom: to.y };
}

/** A guide's message with no pointer, near the bottom of the screen. */
function Card({ event }: { event: GuideCardEvent }) {
  const { card } = event;
  const lang = isLanguage(card.language) ? card.language : currentLanguage();
  const t = i18n.getFixedT(lang);
  const dir = directionOf(lang);
  return (
    <div className="card-place">
      <div
        className="bubble answer card"
        data-state={card.state}
        lang={lang}
        dir={dir}
      >
        {cardLines(card, lang).map((l, i) => (
          <div
            key={i}
            className={`line ${i === 0 ? "words" : "small"}`}
            dir={"text" in l ? answerDirection(l.text, l.lang) : dir}
          >
            {"text" in l ? displayText(l.text) : t(l.key, l.options ?? {})}
          </div>
        ))}
      </div>
    </div>
  );
}

/**
 * The bubble's drawn height in CSS px, kept current as its text or font
 * changes, so it can be placed fully on screen. `null` until first drawn.
 */
function useHeight(): [React.RefObject<HTMLDivElement | null>, number | null] {
  const ref = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setHeight(el.offsetHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return [ref, height];
}

/** Draws nothing if the overlay page ever fails, so it can never cover the screen. */
class Safe extends React.Component<
  { children: React.ReactNode },
  { failed: boolean }
> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Test helper: a crosshair centred on the target point. */
function Target({ at }: { at: Point }) {
  const r = 14;
  return (
    <svg
      className="target"
      width={2 * r + 1}
      height={2 * r + 1}
      style={{ transform: `translate3d(${at.x - r}px, ${at.y - r}px, 0)` }}
      aria-hidden="true"
    >
      <circle
        cx={r}
        cy={r}
        r={r - 2}
        fill="none"
        stroke="#ff3b30"
        strokeWidth="1.5"
      />
      <line
        x1={r}
        y1={0}
        x2={r}
        y2={2 * r + 1}
        stroke="#ff3b30"
        strokeWidth="1"
      />
      <line
        x1={0}
        y1={r}
        x2={2 * r + 1}
        y2={r}
        stroke="#ff3b30"
        strokeWidth="1"
      />
    </svg>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Safe>
      <OverlayWindow />
    </Safe>
  </React.StrictMode>,
);
