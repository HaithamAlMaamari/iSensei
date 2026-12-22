// What a step-by-step guide says when it is not pointing: looking, a step in words,
// not sure, done, stopped. Mirrors Rust `ask::guide::Shown`. Pure, tested in guide.test.ts.

import type { Monitor } from "./flight";
import { NEXT_KEY, STOP_KEY } from "./keys";
import { describeOutcome, type Line, type Outcome } from "../question/outcome";
import { spokenText, type Lookup, type Speech } from "../question/speech";

export type GuideState =
  "looking" | "step" | "moved" | "words" | "unsure" | "done" | "stopped";

/** Payload of `isensei://guide`, and the card in `isensei://guide-card`. */
export interface GuideCard {
  state: GuideState;
  /** Why it stopped: `other_app`, `idle`, `steps`, or empty (see the outcome). */
  reason: string;
  /** Language of the question; the card's fixed wording follows it. */
  language: string;
  outcome: Outcome | null;
}

export interface GuideCardEvent {
  monitor: Monitor;
  card: GuideCard;
}

const STOPPED_KEYS: Record<string, string> = {
  other_app: "guide.stoppedOtherApp",
  idle: "guide.stoppedIdle",
  steps: "guide.stoppedSteps",
};

const keys = { next: NEXT_KEY, stop: STOP_KEY };

export function cardLines(card: GuideCard, lang: "ar" | "en"): Line[] {
  const o = card.outcome;
  const said = o ? (describeOutcome(o, lang)?.lines ?? []) : [];
  switch (card.state) {
    case "looking":
      return [{ key: "guide.looking" }];
    case "done":
      return [
        { key: "guide.done" },
        ...(o?.explanation ? [{ text: o.explanation, lang: o.language }] : []),
      ];
    case "stopped":
      return said.length > 0
        ? [...said, { key: "guide.stopped" }]
        : [{ key: STOPPED_KEYS[card.reason] ?? "guide.stopped" }];
    case "words":
      return [...said, { key: "guide.nextWhenDone", options: keys }];
    case "unsure": {
      const lines: Line[] =
        o?.reason === "done_unsure"
          ? [{ key: "guide.maybeDone" }]
          : o?.kind === "changed" && o.reason === "covered"
            ? [{ key: "guide.covered" }]
            : o?.kind === "changed"
              ? [{ key: "guide.moved" }]
              : said;
      // With the lesson's or page's words there is a step to do; without, look again.
      const step = o?.kind === "not_sure" && o.explanation !== "";
      return [
        ...lines,
        {
          key: step ? "guide.nextWhenDone" : "guide.lookAgain",
          options: keys,
        },
      ];
    }
    case "step":
    case "moved":
      return [];
  }
}

/** Cards that say the guide is over go away on their own; the others wait. */
export function cardFades(state: GuideState): boolean {
  return state === "done" || state === "stopped";
}

/** What is read aloud for each thing a guide shows, or nothing. */
export function guideSpeech(
  card: GuideCard,
  lang: "ar" | "en",
  t: Lookup,
): Speech | null {
  const o = card.outcome;
  switch (card.state) {
    case "step":
    case "words":
      return o && spokenText(o, t);
    case "done":
    case "unsure":
    case "stopped": {
      const first = cardLines(card, lang)
        .slice(0, card.state === "done" ? 2 : 1)
        .map((l) => ("text" in l ? l.text : t(l.key)))
        .join(" ");
      return { text: first, language: lang };
    }
    case "looking":
    case "moved":
      return null;
  }
}

/** Every string key this file can produce, for the test that checks they exist. */
export const GUIDE_KEYS: string[] = [
  "guide.looking",
  "guide.done",
  "guide.stopped",
  "guide.nextWhenDone",
  "guide.lookAgain",
  "guide.maybeDone",
  "guide.covered",
  "guide.moved",
  ...Object.values(STOPPED_KEYS),
];
