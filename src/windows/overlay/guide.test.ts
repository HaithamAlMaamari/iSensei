import { describe, expect, it } from "vitest";
import { ar } from "../../i18n/locales/ar";
import { en } from "../../i18n/locales/en";
import type { Outcome } from "../question/outcome";
import {
  cardFades,
  cardLines,
  cardStays,
  GUIDE_KEYS,
  guideSpeech,
} from "./guide";
import type { GuideCard, GuideState } from "./guide";

const outcome: Outcome = {
  kind: "answer",
  reason: "both_none",
  language: "en",
  explanation: "Press Ctrl+S.",
  risk: [],
  bestGuess: true,
  lessSure: false,
  oneModelOnly: false,
  keyMissing: false,
  target: null,
  point: null,
  alternatives: [],
};
const card = (
  state: GuideState,
  o: Partial<Outcome> | null = null,
  reason = "",
): GuideCard => ({
  state,
  reason,
  language: "en",
  outcome: o && { ...outcome, ...o },
  next: "Ctrl+Shift+Enter",
  stop: "Ctrl+Shift+Space",
});
const said = (c: GuideCard) =>
  cardLines(c, "en").map((l) => ("text" in l ? l.text : l.key));
const t = (key: string) => key;

describe("guide card", () => {
  it("says a step in words and how to go on", () => {
    const lines = said(card("words", {}));
    expect(lines[0]).toBe("Press Ctrl+S.");
    expect(lines.at(-1)).toBe("guide.nextWhenDone");
  });

  it("says done with the models' words", () => {
    expect(said(card("done", { explanation: "It is sorted." }))).toEqual([
      "guide.done",
      "It is sorted.",
    ]);
  });

  it("says you're there, with the field to start with, and stays longer", () => {
    const target = { name: "Username:", controlType: "Edit", enabled: true };
    const there = card("done", { reason: "arrived", explanation: "", target });
    expect(cardLines(there, "en")).toEqual([
      { key: "guide.arrived", options: { field: "\u2068Username\u2069" } },
    ]);
    const nameless = card("done", { reason: "arrived", explanation: "" });
    expect(said(nameless)).toEqual(["guide.arrivedHere"]);
    expect(cardStays(there)).toBeGreaterThan(cardStays(card("done", {})));
    const spoken = guideSpeech(there, "en", (k, o) => `${k} ${o?.field}`);
    expect(spoken?.text).toBe("guide.arrived \u2068Username\u2069");
  });

  it("never says done when only one model thinks so", () => {
    const c = card("unsure", {
      kind: "not_sure",
      reason: "done_unsure",
      explanation: "",
    });
    expect(said(c)).toEqual(["guide.maybeDone", "guide.lookAgain"]);
  });

  it("says only one model answered, and doesn't tell the person to ask again", () => {
    const c = card("unsure", { kind: "not_sure", reason: "checker_failed" });
    expect(said(c)).toEqual([
      "answer.oneAnswered",
      "guide.checkerDown",
      "guide.lookAgain",
    ]);
    expect(guideSpeech(c, "en", t)?.text).toBe("answer.oneAnswered");
  });

  it("names what covers the control on screen, but never aloud", () => {
    const covered = { kind: "changed" as const, reason: "covered" };
    const c = card("unsure", covered);
    const by = (name: string, ours = false) => ({
      ...c,
      cover: { name, ours },
    });
    expect(said(c)).toEqual(["guide.covered", "guide.keys"]);
    expect(said(by("", true))[0]).toBe("guide.coveredByUs");
    const named = by("Find and Replace");
    expect(cardLines(named, "en")[0]).toEqual({
      key: "guide.coveredBy",
      options: { name: "\u2068Find and Replace\u2069" },
    });
    const spoken = guideSpeech(named, "en", (k, o) => `${k} ${o?.name ?? ""}`);
    expect(spoken?.text.trim()).toBe("guide.covered");
    // The same while a step is shown, when there is no answer to go with it.
    const later = { ...card("unsure", null, "covered"), cover: named.cover };
    expect(said(later)[0]).toBe("guide.coveredBy");
    expect(guideSpeech(later, "en", (k) => k)?.text).toBe("guide.covered");
  });

  it("never offers to tick off words that are not a step", () => {
    const cannot = { explanation: "I can't see the next step." };
    expect(said(card("unsure", cannot)).at(-1)).toBe("guide.lookAgain");
    const step = { kind: "not_sure" as const, stepInWords: true };
    expect(said(card("unsure", step)).at(-1)).toBe("guide.nextWhenDone");
  });

  it("says when it will look again by itself", () => {
    const step = { kind: "answer" as const, stepInWords: true };
    for (const c of [card("words", step), card("unsure", {})]) {
      expect(said({ ...c, looksAgain: true }).at(-1)).toBe("guide.looksAgain");
      expect(said(c).at(-1)).not.toBe("guide.looksAgain");
    }
  });

  it("says when the control went out of view", () => {
    expect(said(card("unsure", null, "gone"))).toEqual([
      "guide.gone",
      "guide.lookAgain",
    ]);
  });

  it("says that the window is minimized, never to ask again", () => {
    expect(said(card("unsure", null, "minimized"))).toEqual([
      "guide.minimized",
      "guide.keys",
    ]);
    // Read for the next question, or minimized while the models were thinking.
    for (const o of [
      { kind: "cannot_see" as const, reason: "window_minimized" },
      { kind: "changed" as const, reason: "minimized" },
    ]) {
      const c = card("unsure", o);
      expect(said(c)).toEqual(["guide.minimized", "guide.lookAgain"]);
      expect(said({ ...c, looksAgain: true })).toEqual([
        "guide.minimized",
        "guide.keys",
      ]);
    }
  });

  it("says that the control's window has closed", () => {
    expect(said(card("unsure", null, "window_closed"))).toEqual([
      "guide.windowClosed",
    ]);
  });

  it("says why it stopped", () => {
    expect(said(card("stopped", null, "closed"))).toEqual([
      "guide.stoppedClosed",
    ]);
    expect(said(card("stopped", null, "idle"))).toEqual(["guide.stoppedIdle"]);
    expect(
      said(card("stopped", { kind: "cannot_see", reason: "window_private" })),
    ).toEqual(["answer.privateWindow", "guide.stopped"]);
  });

  it("only cards that end the guide fade", () => {
    expect(cardFades("done") && cardFades("stopped")).toBe(true);
    expect(cardFades("words") || cardFades("looking")).toBe(false);
  });

  it("reads each new step aloud once", () => {
    expect(guideSpeech(card("words", {}), "en", t)?.text).toBe("Press Ctrl+S.");
    expect(guideSpeech(card("moved", {}), "en", t)).toBeNull();
    expect(guideSpeech(card("looking"), "en", t)).toBeNull();
    expect(guideSpeech(card("done", {}), "en", t)?.text).toBe(
      "guide.done Press Ctrl+S.",
    );
  });

  it("every key exists in both languages", () => {
    for (const key of GUIDE_KEYS) {
      const [ns, name] = key.split(".") as ["guide", keyof typeof en.guide];
      expect(en[ns][name], key).toBeTruthy();
      expect(ar[ns][name], key).toBeTruthy();
    }
  });
});
