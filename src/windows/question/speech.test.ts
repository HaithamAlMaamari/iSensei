import { describe, expect, it } from "vitest";
import { i18n, initI18n } from "../../i18n";
import type { Outcome } from "./outcome";
import { spokenText } from "./speech";

initI18n("en");

function outcome(o: Partial<Outcome>): Outcome {
  return {
    kind: "point",
    reason: "agreed",
    language: "en",
    explanation: "Click Bold to make the text bold.",
    risk: [],
    bestGuess: true,
    lessSure: false,
    oneModelOnly: false,
    keyMissing: false,
    target: { name: "Bold", controlType: "Button", enabled: true },
    point: { x: 1, y: 2 },
    alternatives: [],
    ...o,
  };
}

const en = i18n.getFixedT("en");
const ar = i18n.getFixedT("ar");

describe("spoken explanations", () => {
  it("says the shown words, not the small print", () => {
    expect(spokenText(outcome({}), en)).toEqual({
      text: "Click Bold to make the text bold.",
      language: "en",
    });
  });

  it("adds the risk warning the bubble shows", () => {
    const s = spokenText(
      outcome({
        language: "ar",
        explanation: "اضغط على حذف الورقة.",
        risk: ["delete"],
      }),
      ar,
    );
    expect(s?.language).toBe("ar");
    expect(s?.text).toBe(`اضغط على حذف الورقة. ${ar("answer.riskyDelete")}`);
  });

  it("says Click here when the model gave no words", () => {
    expect(spokenText(outcome({ explanation: " " }), en)?.text).toBe(
      en("answer.clickHere"),
    );
  });

  it("says a greyed-out control is greyed out, as shown", () => {
    const s = spokenText(
      outcome({
        target: { name: "Bold", controlType: "Button", enabled: false },
      }),
      en,
    );
    expect(s?.text).toContain(en("answer.disabled"));
  });

  it("says less sure aloud, but not best guess or the voice note", () => {
    const s = spokenText(
      outcome({ lessSure: true, bestGuess: true, voiceMissing: true }),
      en,
    );
    expect(s?.text).toBe(
      `Click Bold to make the text bold. ${en("answer.lessSure")}`,
    );
  });

  it("reads a plain answer, and stays quiet for everything else", () => {
    expect(
      spokenText(outcome({ kind: "answer", explanation: "Use Ctrl+B." }), en),
    ).toEqual({ text: "Use Ctrl+B.", language: "en" });
    expect(spokenText(outcome({ kind: "answer", explanation: "" }), en)).toBe(
      null,
    );
    for (const kind of ["not_sure", "error", "cancelled", "changed"] as const) {
      expect(spokenText(outcome({ kind }), en)).toBe(null);
    }
  });
});
