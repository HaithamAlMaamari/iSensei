// Flight maths for the pointer: a curved (quadratic bezier) path with ease-in-out,
// sampled every animation frame. Pure functions, tested in flight.test.ts.
//
// The arc idea follows Clicky (farzaa/clicky, OverlayWindow.swift) and the ClickyX
// flight loop (unn-Known1/clickyX, src/overlay/OverlayApp.tsx), both MIT. See
// THIRD_PARTY_NOTICES.md.

/** A point in global physical pixels (as the Rust core sends it). */
export interface Point {
  x: number;
  y: number;
}

/** The monitor an overlay window covers, physical pixels. Mirrors Rust `MonitorRect`. */
export interface Monitor {
  index: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
}

/** One leg of a flight. Mirrors Rust `FlightLeg`. */
export interface FlightLeg {
  monitor: number;
  from: Point;
  to: Point;
  delayMs: number;
  durationMs: number;
  isFinal: boolean;
}

/** Payload of the `isensei://flight` event. Mirrors Rust `FlightEvent`. */
export interface FlightEvent {
  id: number;
  monitor: Monitor;
  legs: FlightLeg[];
  label: string | null;
  target: Point | null;
  /** The answer to show when the pointer lands. Mirrors Rust `PointNote`. */
  note?: PointNote | null;
}

/** Global physical pixels. */
export interface ScreenRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** What the bubble says beside the pointer for an answer (WP5). */
export interface PointNote {
  /** Language of the question; the bubble's fixed wording follows it. */
  language: string;
  explanation: string;
  risk: string[];
  bestGuess: boolean;
  lessSure: boolean;
  oneModelOnly: boolean;
  disabled: boolean;
  /** What to keep in view: the whole control when the pointer is on one square of it, or
   * the open menu or the window the control is in. Mirrors Rust. */
  beside?: ScreenRect | null;
  /** Pressing the control opens a list or a menu next to it. Mirrors Rust. */
  opens?: boolean;
  /** This answer can't be read aloud: no voice for its language. Mirrors Rust. */
  voiceMissing?: boolean;
  /** The recorded lesson the answer came from, and which step (1-based). */
  lesson?: LessonStep | null;
  /** The team's how-to page the answer came from. */
  doc?: DocPage | null;
  /** Set in a step-by-step guide. Mirrors Rust `GuideNote`. */
  guide?: GuideNote | null;
}

export interface GuideNote {
  /** The step is typing into a field: the guide goes on when the typing stops. */
  typing: boolean;
  /** The step is a password: the guide can't tell when it is done. */
  byHand?: boolean;
  /** Names of the shortcuts for the next step and to stop. */
  next: string;
  stop: string;
  /** A guide was asked for but can't run now, so this is one answer. */
  unavailable: boolean;
}

/** Mirrors Rust `ask::flow::DocView`. */
export interface DocPage {
  title: string;
  section: string;
}

/** Mirrors Rust `ask::flow::LessonView`. */
export interface LessonStep {
  title: string;
  step: number;
  steps: number;
}

/**
 * Global physical pixels → CSS pixels inside the overlay window for `monitor`.
 * The window covers the monitor exactly, and CSS px × scale = physical px.
 */
export function toLocal(p: Point, monitor: Monitor): Point {
  return {
    x: (p.x - monitor.x) / monitor.scale,
    y: (p.y - monitor.y) / monitor.scale,
  };
}

/** Ease in and out (cubic). 0 → 0, 1 → 1, symmetric, slow at both ends. */
export function easeInOutCubic(t: number): number {
  const c = clamp01(t);
  return c < 0.5 ? 4 * c * c * c : 1 - (-2 * c + 2) ** 3 / 2;
}

/**
 * Control point that bends the path into a gentle arc: from the midpoint, push
 * sideways (perpendicular to the path) by a fraction of the distance, capped.
 * Always bends "up" on screen so the arc reads the same in both directions.
 */
export function controlPoint(from: Point, to: Point): Point {
  const mx = (from.x + to.x) / 2;
  const my = (from.y + to.y) / 2;
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const dist = Math.hypot(dx, dy);
  if (dist < 1) return { x: mx, y: my };
  const bend = Math.min(dist * 0.2, 160);
  // Unit normal; pick the one pointing up (negative y), or left on a vertical path.
  let nx = -dy / dist;
  let ny = dx / dist;
  if (ny > 0 || (ny === 0 && nx > 0)) {
    nx = -nx;
    ny = -ny;
  }
  return { x: mx + nx * bend, y: my + ny * bend };
}

/** Point on the quadratic bezier from → control → to at parameter t (0..1). */
export function bezier(
  from: Point,
  control: Point,
  to: Point,
  t: number,
): Point {
  const c = clamp01(t);
  const a = (1 - c) * (1 - c);
  const b = 2 * (1 - c) * c;
  const d = c * c;
  return {
    x: a * from.x + b * control.x + d * to.x,
    y: a * from.y + b * control.y + d * to.y,
  };
}

/** Where the pointer is on a leg `elapsedMs` after the leg started. Lands exactly on `to`. */
export function legPosition(leg: FlightLeg, elapsedMs: number): Point {
  if (leg.durationMs <= 0 || elapsedMs >= leg.durationMs) return leg.to;
  const t = easeInOutCubic(elapsedMs / leg.durationMs);
  return bezier(leg.from, controlPoint(leg.from, leg.to), leg.to, t);
}

/** What one overlay window should draw at `elapsedMs` since its flight began. */
export type FrameState =
  | { kind: "hidden"; done: boolean }
  | { kind: "flying"; at: Point }
  | { kind: "landed"; at: Point };

/**
 * Frame for this window's legs. Before its first leg and after a non-final leg the
 * pointer is on another monitor, so this window hides it. `done` = nothing left to animate.
 */
export function frameAt(legs: FlightLeg[], elapsedMs: number): FrameState {
  if (legs.length === 0) return { kind: "hidden", done: true };
  for (const leg of legs) {
    const local = elapsedMs - leg.delayMs;
    if (local < 0) return { kind: "hidden", done: false };
    if (local < leg.durationMs)
      return { kind: "flying", at: legPosition(leg, local) };
    if (leg.isFinal) return { kind: "landed", at: leg.to };
  }
  return { kind: "hidden", done: true };
}

function clamp01(t: number): number {
  return Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : 0;
}
