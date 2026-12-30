// What a step-by-step guide says when it is not pointing: looking, a step in words,
// not sure, done, stopped. Mirrors Rust `ask::guide::Shown`. Pure, tested in guide.test.ts.

import type { Monitor, ScreenRect } from "./flight";
import { guideKeys } from "./keys";
import { isolate } from "./note";
import {
  coverLine,
  describeOutcome,
  type Cover,
  type Line,
  type Outcome,
} from "../question/outcome";
import { spokenText, type Lookup, type Speech } from "../question/speech";

export type GuideState =
  "looking" | "step" | "moved" | "words" | "unsure" | "done" | "stopped";

/** Payload of `isensei://guide`, and the card in `isensei://guide-card`. */
export interface GuideCard {
  state: GuideState;
  /** Why it stopped (`other_app`, `closed`, `idle`, `steps`), why the control can't be
   * pointed at any more (`gone`, `covered`, `minimized`, `window_closed`), or empty (see
   * the outcome). */
  reason: string;
  /** Language of the question; the card's fixed wording follows it. */
  language: string;
  outcome: Outcome | null;
  /** What is on top of the control, when it is covered. */
  cover?: Cover | null;
  /** The menu or window that the last press opened, while looking for the next step. */
  opened?: ScreenRect | null;
  /** iSensei looks again by itself after the person's next press. */
  looksAgain?: boolean;
  /** Names of the shortcuts for the next step and to stop. */
  next: string;
  stop: string;
}

export interface GuideCardEvent {
  monitor: Monitor;
  card: GuideCard;
  /** Keep the last step's words where they are, and say this under them. */
  beside: boolean;
}

const STOPPED_KEYS: Record<string, string> = {
  other_app: "guide.stoppedOtherApp",
  closed: "guide.stoppedClosed",
  idle: "guide.stoppedIdle",
  steps: "guide.stoppedSteps",
};

export function cardLines(card: GuideCard, lang: "ar" | "en"): Line[] {
  const o = card.outcome;
  const keys = guideKeys(card);
  const said = (o ? (describeOutcome(o, lang)?.lines ?? []) : []).map((l) =>
    // A guide has its own way to go on: nothing to ask again.
    "key" in l && l.key === "answer.checkerDown"
      ? { key: "guide.checkerDown" }
      : l,
  );
  switch (card.state) {
    case "looking":
      return [{ key: "guide.looking" }];
    case "done":
      if (arrived(card)) return [arrivedLine(o)];
      return [
        { key: "guide.done" },
        ...(o?.explanation ? [{ text: o.explanation, lang: o.language }] : []),
      ];
    case "stopped":
      return said.length > 0
        ? [...said, { key: "guide.stopped" }]
        : [{ key: STOPPED_KEYS[card.reason] ?? "guide.stopped" }];
    case "words":
      return [
        ...said,
        {
          key: card.looksAgain ? "guide.looksAgain" : "guide.nextWhenDone",
          options: keys,
        },
      ];
    case "unsure": {
      if (isCovered(card)) {
        // It points by itself once nothing is on top.
        return [
          coverLine("guide", card.cover),
          { key: "guide.keys", options: keys },
        ];
      }
      if (isMinimized(card)) {
        // The same here, once the window is open.
        const byItself = card.reason === "minimized" || card.looksAgain;
        return [
          { key: "guide.minimized" },
          { key: byItself ? "guide.keys" : "guide.lookAgain", options: keys },
        ];
      }
      if (card.reason === "window_closed") {
        return [{ key: "guide.windowClosed", options: keys }];
      }
      const lines: Line[] =
        card.reason === "gone"
          ? [{ key: "guide.gone" }]
          : o?.reason === "done_unsure"
            ? [{ key: "guide.maybeDone" }]
            : o?.kind === "changed"
              ? [{ key: "guide.moved" }]
              : said;
      return [
        ...lines,
        {
          key: card.looksAgain
            ? "guide.looksAgain"
            : o?.stepInWords
              ? "guide.nextWhenDone"
              : "guide.lookAgain",
          options: keys,
        },
      ];
    }
    case "step":
    case "moved":
      return [];
  }
}

/** Seen while a step was shown, or when the window was read for the next one. */
function isMinimized(card: GuideCard): boolean {
  const reason = card.reason || card.outcome?.reason;
  return reason === "minimized" || reason === "window_minimized";
}

function isCovered(card: GuideCard): boolean {
  return card.reason === "covered" || card.outcome?.reason === "covered";
}

/** The person asked for a place, and its form is open: nothing was done for them yet. */
function arrived(card: GuideCard): boolean {
  return card.state === "done" && card.outcome?.reason === "arrived";
}

function arrivedLine(o: Outcome | null): Line {
  // Some apps put a colon in the field's name.
  const field = (o?.target?.name ?? "").replace(/[\s:：*]+$/, "");
  return field
    ? { key: "guide.arrived", options: { field: isolate(field) } }
    : { key: "guide.arrivedHere" };
}

/** How long "done" or "stopped" stays. */
const CARD_MS = 15_000;
/** The person still has to find the field it names, and read what to fill in. */
const ARRIVED_MS = 60_000;

export function cardStays(card: GuideCard): number {
  return arrived(card) ? ARRIVED_MS : CARD_MS;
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
      const unnamed = isCovered(card) && !card.cover?.ours;
      const said = unnamed ? { ...card, cover: null } : card;
      const first = cardLines(said, lang)
        .slice(0, card.state === "done" ? 2 : 1)
        .map((l) => ("text" in l ? l.text : t(l.key, l.options ?? {})))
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
  "guide.arrived",
  "guide.arrivedHere",
  "guide.stopped",
  "guide.nextWhenDone",
  "guide.lookAgain",
  "guide.looksAgain",
  "guide.maybeDone",
  "guide.checkerDown",
  "guide.covered",
  "guide.coveredBy",
  "guide.coveredByUs",
  "guide.keys",
  "guide.gone",
  "guide.moved",
  "guide.minimized",
  "guide.windowClosed",
  ...Object.values(STOPPED_KEYS),
];
