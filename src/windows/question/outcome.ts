// What the question box says while the loop runs and when it ends without pointing.
// Mirrors Rust `ask::flow::Outcome`. Pure functions, tested in outcome.test.ts.

import type { DocPage, LessonStep } from "../overlay/flight";
import { docLine, isolate, lessonOptions } from "../overlay/note";

/** Phase of the loop, sent as `isensei://ask-progress`. */
export type Phase = "reading" | "thinking" | "checking";

export type OutcomeKind =
  | "point"
  | "answer"
  | "not_sure"
  | "cannot_see"
  | "changed"
  | "error"
  | "cancelled";

/** A window on top of a control. Shown on screen, never spoken: speech can go to a
 * cloud voice, and a window's title can be private. */
export interface Cover {
  name: string;
  /** One of iSensei's own windows. */
  ours: boolean;
}

/** `answer.covered` or `guide.covered`, with the name of what is there when known. */
export function coverLine(
  section: "answer" | "guide",
  by?: Cover | null,
): Line {
  if (by?.ours) return { key: `${section}.coveredByUs` };
  return by?.name
    ? { key: `${section}.coveredBy`, options: { name: isolate(by.name) } }
    : { key: `${section}.covered` };
}

export interface Outcome {
  kind: OutcomeKind;
  reason: string;
  language: "ar" | "en" | null;
  explanation: string;
  risk: string[];
  bestGuess: boolean;
  lessSure: boolean;
  oneModelOnly: boolean;
  keyMissing: boolean;
  /** Voice is on but this computer can't read the answer's language aloud (told once per run). */
  voiceMissing?: boolean;
  target: { name: string; controlType: string; enabled: boolean } | null;
  point: { x: number; y: number } | null;
  alternatives: string[];
  /** The recorded lesson the answer came from, if any. */
  lesson?: LessonStep | null;
  /** The team's how-to page the answer came from, if any. */
  doc?: DocPage | null;
  /** What is on top of the control, when that is why it isn't pointed at. */
  cover?: Cover | null;
  /** In a guide: the explanation is a step to do, with nothing to point at. */
  stepInWords?: boolean;
  /** A step-by-step guide goes on from this answer: the box has nothing to show. */
  guiding?: boolean;
  /** Milliseconds per step. Mirrors Rust `AskTimings`. */
  timings?: {
    read: number;
    prefetched: boolean;
    brain: number;
    models: number;
    rounds: number;
    recheck: number;
    total: number;
  };
}

/** Seconds with one decimal, for the timings line in Tests. */
export function seconds(ms: number): string {
  return (Math.round(ms / 100) / 10).toFixed(1);
}

export interface ProgressEvent {
  id: number;
  phase: Phase;
}

/** One line to show: a string key (with options) or the model's own words. */
export type Line =
  | { key: string; options?: Record<string, unknown> }
  | { text: string; lang: string | null };

export type Tone = "info" | "warn" | "error";

export interface View {
  tone: Tone;
  lines: Line[];
  /** Settings section that can fix this, for an "Open Settings" button. */
  settings?: SettingsSection;
}

/** `setup` opens the first-run walk-through in the main window. */
export type SettingsSection = "setup" | "keys" | "models" | "voice";

export function phaseKey(p: Phase): string {
  switch (p) {
    case "reading":
      return "answer.thinking"; // "Looking at your screen…"
    case "thinking":
      return "answer.finding";
    case "checking":
      return "answer.checking";
  }
}

const ERROR_KEYS: Record<string, string> = {
  no_key: "answer.noKey",
  auth: "answer.badKey",
  no_credit: "answer.noCredit",
  rate_limit: "answer.rateLimit",
  overloaded: "answer.overloaded",
  timeout: "answer.timeout",
  unavailable: "answer.unreachable",
  local_down: "answer.localDown",
  refused: "answer.refused",
  bad_request: "answer.badRequest",
  bad_response: "answer.badReply",
  bad_reply: "answer.badReply",
  config: "answer.configError",
  local_only: "answer.localOnly",
  sidecar: "answer.sidecarDown",
  not_supported: "answer.notSupported",
};

/** Errors the settings screen can fix, and where. */
const SETTINGS_FOR: Record<string, SettingsSection> = {
  no_key: "setup",
  auth: "setup",
  no_credit: "keys",
  config: "models",
  local_only: "models",
  bad_request: "models",
  bad_response: "models",
  bad_reply: "models",
};

/** Why a table's size can't be shown on the grid. Its name says nothing new. */
const SIZE_KEYS: Record<string, string> = {
  size_too_big: "answer.sizeTooBig",
  size_unclear: "answer.sizeUnclear",
};

/** The step is known, but its control isn't on the screen. Not `lesson_say`: that step
 * is a shortcut key and never had a control. */
const NOT_ON_SCREEN = new Set(["lesson_not_on_screen", "lesson_other_control"]);

function notOnScreen(o: Outcome): boolean {
  // A page's step in words can be a shortcut key too; the reason doesn't tell.
  return (
    NOT_ON_SCREEN.has(o.reason) ||
    (o.reason === "docs_not_on_screen" && !o.stepInWords)
  );
}

const CANNOT_SEE_KEYS: Record<string, string> = {
  window_elevated: "answer.cantSee",
  window_private: "answer.privateWindow",
  window_minimized: "answer.minimized",
  window_no_app_window: "answer.noWindow",
};

const CHANGED_KEYS: Record<string, string> = {
  not_in_front: "answer.notInFront",
  minimized: "answer.minimized",
};

/** Notes that qualify an answer: how sure, and how it was found. */
function notes(o: Outcome): Line[] {
  const out: Line[] = [];
  if (o.keyMissing) out.push({ key: "answer.keyMissingNote" });
  else if (o.oneModelOnly) out.push({ key: "answer.oneModel" });
  if (o.lesson) {
    out.push({ key: "answer.lessonStep", options: lessonOptions(o.lesson) });
  } else if (o.doc) {
    out.push(docLine(o.doc));
  } else if (o.bestGuess) {
    out.push({ key: "answer.sourceGuess" });
  }
  if (notOnScreen(o)) out.push({ key: "answer.notOnScreen" });
  return out;
}

/**
 * What happens to the typed question once an answer comes back. After a point
 * it is cleared. Otherwise it is kept but selected, so the person can edit it,
 * or just type the next question over it instead of onto the end of it.
 * A guide keeps it until it is done, so a person who stops it can go on from there.
 */
export function questionAfter(
  kind: OutcomeKind,
  guiding = false,
): "clear" | "select" | "keep" {
  if (kind === "cancelled") return "keep";
  if (guiding) return "select";
  return kind === "point" ? "clear" : "select";
}

/** Whether the box reads this answer aloud. A guide reads the steps it shows itself,
 * all but the first one it points at. */
export function boxSpeaks(o: Outcome): boolean {
  return !o.guiding || o.kind === "point";
}

/**
 * What the box shows for an outcome, or `null` when it shows nothing
 * (the pointer flew, or the question was cancelled).
 */
export function describeOutcome(o: Outcome, uiLang: "ar" | "en"): View | null {
  switch (o.kind) {
    case "point":
    case "cancelled":
      return null;
    case "answer": {
      const words: Line = o.explanation
        ? { text: o.explanation, lang: o.language }
        : { key: "answer.notFound" };
      const settings: SettingsSection | undefined = o.keyMissing
        ? "setup"
        : o.voiceMissing
          ? "voice"
          : undefined;
      const voice: Line[] = o.voiceMissing ? [{ key: "answer.noVoice" }] : [];
      return { tone: "info", lines: [words, ...notes(o), ...voice], settings };
    }
    case "not_sure": {
      const checkerDown = o.reason === "checker_failed";
      const sizeKey = SIZE_KEYS[o.reason];
      const lines: Line[] = [
        {
          key:
            o.keyMissing || checkerDown
              ? "answer.oneAnswered"
              : (sizeKey ?? "answer.notSure"),
        },
      ];
      if (o.lesson && o.explanation) {
        // The lesson still knows the step, even if the control can't be pinned down.
        lines.push({ text: o.explanation, lang: o.language });
        lines.push({
          key: "answer.lessonStep",
          options: lessonOptions(o.lesson),
        });
      } else if (o.doc && o.explanation) {
        // The page still says what to do, even if the control can't be pinned down.
        lines.push({ text: o.explanation, lang: o.language });
        lines.push(docLine(o.doc));
      }
      const names = sizeKey ? [] : o.alternatives.map(isolate);
      if (names.length === 1) {
        lines.push({ key: "answer.maybeThis", options: { name: names[0] } });
      } else if (names.length > 1) {
        lines.push({
          key: "answer.maybeOneOf",
          options: { names: names.join(uiLang === "ar" ? "، " : ", ") },
        });
      }
      if (o.keyMissing) lines.push({ key: "answer.keyMissingNote" });
      else if (checkerDown) lines.push({ key: "answer.checkerDown" });
      return {
        tone: "warn",
        lines,
        settings: o.keyMissing || checkerDown ? "setup" : undefined,
      };
    }
    case "cannot_see":
      return {
        tone: "warn",
        lines: [{ key: CANNOT_SEE_KEYS[o.reason] ?? "answer.unreadable" }],
      };
    case "changed":
      if (o.reason === "covered") {
        return { tone: "warn", lines: [coverLine("answer", o.cover)] };
      }
      return {
        tone: "warn",
        lines: [{ key: CHANGED_KEYS[o.reason] ?? "answer.moved" }],
      };
    case "error":
      return {
        tone: "error",
        lines: [{ key: ERROR_KEYS[o.reason] ?? "answer.failed" }],
        settings: SETTINGS_FOR[o.reason],
      };
  }
}

/** Every string key this file can produce, for the test that checks they exist. */
export const ALL_KEYS: string[] = [
  "answer.thinking",
  "answer.finding",
  "answer.checking",
  "answer.notFound",
  "answer.notSure",
  ...Object.values(SIZE_KEYS),
  "answer.oneAnswered",
  "answer.maybeOneOf",
  "answer.maybeThis",
  "answer.notOnScreen",
  "answer.keyMissingNote",
  "answer.noVoice",
  "answer.checkerDown",
  "answer.oneModel",
  "answer.sourceGuess",
  "answer.lessonStep",
  "answer.docPage",
  "answer.docSection",
  "answer.unreadable",
  "answer.moved",
  "answer.failed",
  "answer.openSettings",
  "answer.openSetup",
  ...Object.values(ERROR_KEYS),
  "answer.covered",
  "answer.coveredBy",
  "answer.coveredByUs",
  ...Object.values(CANNOT_SEE_KEYS),
  ...Object.values(CHANGED_KEYS),
];

/** The guide choice is for one question: it ends once that question points or guides. */
export function guideStarted(o: Outcome): boolean {
  return o.kind === "point" || o.guiding === true;
}
