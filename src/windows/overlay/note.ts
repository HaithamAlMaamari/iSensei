// Lines of the answer bubble beside the pointer (WP5). Pure, tested in note.test.ts.

import { guideKeys } from "./keys";
import type { DocPage, LessonStep, PointNote } from "./flight";

export type NoteLine =
  | { kind: "words"; text: string }
  | {
      kind: "words" | "warn" | "notice" | "small";
      key: string;
      options?: Record<string, unknown>;
    };

/**
 * A name from a file (a page or lesson title) to put inside a sentence. Wrapped in
 * Unicode isolates so an Arabic title with an English word keeps its word order in
 * an English sentence, and the other way round.
 */
export function isolate(text: string): string {
  return `\u2068${text}\u2069`;
}

/** "Step 2 of 3 in the lesson …", for the bubble and the question box. */
export function lessonOptions(l: LessonStep): Record<string, unknown> {
  return { n: l.step, total: l.steps, title: isolate(l.title) };
}

/** "From your company's docs: …", naming the page and its section. */
export function docLine(d: DocPage): {
  key: string;
  options: Record<string, unknown>;
} {
  return d.section && d.section !== d.title
    ? {
        key: "answer.docSection",
        options: { title: isolate(d.title), section: isolate(d.section) },
      }
    : { key: "answer.docPage", options: { title: isolate(d.title) } };
}

const RISK_KEYS: Record<string, string> = {
  delete: "answer.riskyDelete",
  send: "answer.riskySend",
  pay: "answer.riskyPay",
};

/** The step just done, while the next one is looked for: its words stay readable. */
export function lookingLines(note: PointNote): NoteLine[] {
  return [
    ...noteLines(note).slice(0, 1),
    { kind: "notice", key: "guide.looking" },
  ];
}

/**
 * The side the bubble opens on. A list opens in the reading direction, so once its
 * button is pressed the bubble makes room for it on the other side.
 */
export function bubbleSide(
  note: PointNote,
  dir: "ltr" | "rtl",
  looking: boolean,
): "ltr" | "rtl" {
  if (!looking || !note.opens) return dir;
  return dir === "ltr" ? "rtl" : "ltr";
}

/** Words first, then warnings, then how sure, then "you do the clicking". */
export function noteLines(note: PointNote): NoteLine[] {
  const out: NoteLine[] = [];
  out.push(
    note.explanation.trim()
      ? { kind: "words", text: note.explanation.trim() }
      : { kind: "words", key: "answer.clickHere" },
  );
  for (const r of note.risk) {
    const key = RISK_KEYS[r];
    if (key) out.push({ kind: "warn", key });
  }
  if (note.disabled) out.push({ kind: "notice", key: "answer.disabled" });
  if (note.lessSure) out.push({ kind: "small", key: "answer.lessSure" });
  if (note.oneModelOnly) out.push({ kind: "small", key: "answer.oneModel" });
  if (note.lesson) {
    out.push({
      kind: "small",
      key: "answer.lessonStep",
      options: lessonOptions(note.lesson),
    });
  } else if (note.doc) {
    out.push({ kind: "small", ...docLine(note.doc) });
  } else if (note.bestGuess) {
    out.push({ kind: "small", key: "answer.sourceGuess" });
  }
  if (note.guide && !note.guide.unavailable) {
    const keys = guideKeys(note.guide);
    if (note.guide.byHand) {
      out.push({ kind: "notice", key: "guide.nextWhenDone", options: keys });
    } else {
      if (note.guide.typing) out.push({ kind: "notice", key: "guide.typing" });
      out.push({ kind: "small", key: "guide.keys", options: keys });
    }
  } else {
    if (note.guide) out.push({ kind: "notice", key: "guide.unavailable" });
    out.push({ kind: "small", key: "answer.youClick" });
  }
  if (note.voiceMissing) out.push({ kind: "small", key: "answer.noVoice" });
  return out;
}
