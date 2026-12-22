// What iSensei says aloud for an answer (v0.1.3): the same words the screen
// shows, never anything extra. Pure, tested in speech.test.ts.

import { noteLines } from "../overlay/note";
import type { Outcome } from "./outcome";

export interface Speech {
  text: string;
  language: "ar" | "en" | null;
}

/** Looks up a fixed string in the answer's language. */
export type Lookup = (key: string, options: Record<string, unknown>) => string;

/** Small print that changes what the answer means, so a listener hears it too. */
const SPOKEN_SMALL = new Set(["answer.lessSure"]);

/**
 * Pointing: the words in the bubble, any delete/send/pay warning and "less
 * sure", in the bubble's order. "Best guess" is on every answer until lessons
 * and docs exist, so it stays unspoken for now. A plain answer: its words. Anything else: nothing, because
 * the box shows how to fix it and reading that aloud adds no help.
 */
export function spokenText(o: Outcome, t: Lookup): Speech | null {
  if (o.kind === "point") {
    const lines = noteLines({
      language: o.language ?? "",
      explanation: o.explanation,
      risk: o.risk,
      bestGuess: o.bestGuess,
      lessSure: o.lessSure,
      oneModelOnly: o.oneModelOnly,
      disabled: o.target ? !o.target.enabled : false,
    });
    const text = lines
      .filter(
        (l) =>
          l.kind === "words" ||
          l.kind === "warn" ||
          l.kind === "notice" ||
          ("key" in l && SPOKEN_SMALL.has(l.key)),
      )
      .map((l) => ("text" in l ? l.text : t(l.key, {})))
      .join(" ")
      .trim();
    return text ? { text, language: o.language } : null;
  }
  if (o.kind === "answer" && o.explanation.trim()) {
    return { text: o.explanation.trim(), language: o.language };
  }
  return null;
}
