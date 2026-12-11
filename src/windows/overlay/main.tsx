import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  frameAt,
  toLocal,
  type FlightEvent,
  type FrameState,
  type Point,
} from "./flight";
import "./overlay.css";

// Cursor overlay window (one per monitor). Owned by WP1.
// Transparent and click-through: it only draws. It never clicks or types.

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
    });

    return () => {
      cancelAnimationFrame(raf.current);
      window.removeEventListener("resize", report);
      unFlight.then((f) => f());
      unHide.then((f) => f());
    };
  }, []);

  const { frame, event } = view;
  if (!event) return null;
  const monitor = event.monitor;
  const target =
    event.target && targetOnThisMonitor(event.target, event)
      ? toLocal(event.target, monitor)
      : null;
  const at = frame.kind === "hidden" ? null : toLocal(frame.at, monitor);

  return (
    <>
      {target && <Target at={target} />}
      {at && <Pointer at={at} />}
      {at && frame.kind === "landed" && event.label && (
        <Label at={at} text={event.label} />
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
          fill="#2f7bff"
          stroke="#fff"
          strokeWidth="1.6"
          strokeLinejoin="round"
        />
      </svg>
    </div>
  );
}

/** Short text beside the pointer. Flips to the left near the right edge of the monitor. */
function Label({ at, text }: { at: Point; text: string }) {
  const nearRight = at.x > window.innerWidth - 380;
  const nearBottom = at.y > window.innerHeight - 120;
  const x = nearRight ? at.x - 12 : at.x + POINTER_W;
  const y = nearBottom ? at.y - 12 : at.y + POINTER_H - 6;
  const shift = `${nearRight ? "-100%" : "0"}, ${nearBottom ? "-100%" : "0"}`;
  return (
    <div
      className="label"
      dir="auto"
      style={{
        transform: `translate3d(${x}px, ${y}px, 0) translate(${shift})`,
      }}
    >
      {text}
    </div>
  );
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
    <OverlayWindow />
  </React.StrictMode>,
);
