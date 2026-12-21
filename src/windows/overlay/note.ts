// Lines of the answer bubble beside the pointer (WP5). Pure, tested in note.test.ts.

import type { LessonStep, PointNote } from "./flight";

export type NoteLine =
  | { kind: "words"; text: string }
  | {
      kind: "words" | "warn" | "small";
      key: string;
      options?: Record<string, unknown>;
    };

/** "Step 2 of 3 in the lesson …", for the bubble and the question box. */
export function lessonOptions(l: LessonStep): Record<string, unknown> {
  return { n: l.step, total: l.steps, title: l.title };
}

const RISK_KEYS: Record<string, string> = {
  delete: "answer.riskyDelete",
  send: "answer.riskySend",
  pay: "answer.riskyPay",
};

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
  if (note.disabled) out.push({ kind: "warn", key: "answer.disabled" });
  if (note.lessSure) out.push({ kind: "small", key: "answer.lessSure" });
  if (note.oneModelOnly) out.push({ kind: "small", key: "answer.oneModel" });
  if (note.lesson) {
    out.push({
      kind: "small",
      key: "answer.lessonStep",
      options: lessonOptions(note.lesson),
    });
  } else if (note.bestGuess) {
    out.push({ kind: "small", key: "answer.sourceGuess" });
  }
  out.push({ kind: "small", key: "answer.youClick" });
  if (note.voiceMissing) out.push({ kind: "small", key: "answer.noVoice" });
  return out;
}
