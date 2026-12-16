// What iSensei says aloud for an answer (v0.1.3): the same words the screen
// shows, never anything extra. Pure, tested in speech.test.ts.

import { noteLines } from "../overlay/note";
import type { Outcome } from "./outcome";

export interface Speech {
  text: string;
  language: "ar" | "en" | null;
}

/** Looks up a fixed string in the answer's language. */
export type Lookup = (key: string) => string;

/**
 * Pointing: the words in the bubble and any delete/send/pay warning, in the
 * bubble's order. A plain answer: its words. Anything else: nothing, because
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
      .filter((l) => l.kind === "words" || l.kind === "warn")
      .map((l) => ("text" in l ? l.text : t(l.key)))
      .join(" ")
      .trim();
    return text ? { text, language: o.language } : null;
  }
  if (o.kind === "answer" && o.explanation.trim()) {
    return { text: o.explanation.trim(), language: o.language };
  }
  return null;
}
