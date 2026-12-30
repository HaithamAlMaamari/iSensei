import { describe, expect, it } from "vitest";
import { en } from "../../i18n/locales/en";
import { ar } from "../../i18n/locales/ar";
import {
  ALL_KEYS,
  boxSpeaks,
  describeOutcome,
  guideStarted,
  phaseKey,
  type Line,
  type Outcome,
  questionAfter,
} from "./outcome";

function outcome(o: Partial<Outcome>): Outcome {
  return {
    kind: "point",
    reason: "agreed",
    language: "en",
    explanation: "",
    risk: [],
    bestGuess: true,
    lessSure: false,
    oneModelOnly: false,
    keyMissing: false,
    target: null,
    point: null,
    alternatives: [],
    ...o,
  };
}

const keys = (lines: Line[] | undefined) =>
  (lines ?? []).map((l) => ("key" in l ? l.key : `text:${l.text}`));

function lookup(table: object, key: string): unknown {
  return key
    .split(".")
    .reduce<unknown>((t, k) => (t as Record<string, unknown>)?.[k], table);
}

describe("question box states", () => {
  it("every key it can show exists in English and Arabic", () => {
    for (const k of ALL_KEYS) {
      expect(typeof lookup(en, k), k).toBe("string");
      expect(typeof lookup(ar, k), k).toBe("string");
    }
  });

  it("says once when an answer can't be read aloud, with a way to fix it", () => {
    const v = describeOutcome(
      outcome({
        kind: "answer",
        explanation: "Use Ctrl+B.",
        voiceMissing: true,
      }),
      "ar",
    );
    expect(keys(v?.lines)).toContain("answer.noVoice");
    expect(v?.settings).toBe("voice");
  });

  it("names each working phase", () => {
    expect(phaseKey("reading")).toBe("answer.thinking");
    expect(phaseKey("thinking")).toBe("answer.finding");
    expect(phaseKey("checking")).toBe("answer.checking");
  });

  it("shows nothing when the pointer flew or the question was dropped", () => {
    expect(describeOutcome(outcome({ kind: "point" }), "en")).toBeNull();
    expect(describeOutcome(outcome({ kind: "cancelled" }), "en")).toBeNull();
  });

  it("not sure says so and never points", () => {
    const v = describeOutcome(
      outcome({ kind: "not_sure", alternatives: ["Sum", "Bold"] }),
      "en",
    );
    expect(v?.tone).toBe("warn");
    expect(keys(v?.lines)).toEqual(["answer.notSure", "answer.maybeOneOf"]);
    expect(v?.lines[1]).toEqual({
      key: "answer.maybeOneOf",
      options: { names: "\u2068Sum\u2069, \u2068Bold\u2069" },
    });
    const ar = describeOutcome(
      outcome({ kind: "not_sure", alternatives: ["جمع", "غامق"] }),
      "ar",
    );
    expect(ar?.lines[1]).toMatchObject({
      options: { names: "\u2068جمع\u2069، \u2068غامق\u2069" },
    });
    const one = describeOutcome(
      outcome({ kind: "not_sure", alternatives: ["Bold"] }),
      "en",
    );
    expect(one?.lines[1]).toEqual({
      key: "answer.maybeThis",
      options: { name: "\u2068Bold\u2069" },
    });
  });

  it("says what is wrong with a table's size, not that it can't find the table", () => {
    for (const [reason, key] of [
      ["size_too_big", "answer.sizeTooBig"],
      ["size_unclear", "answer.sizeUnclear"],
    ]) {
      const v = describeOutcome(
        outcome({ kind: "not_sure", reason, alternatives: ["Table"] }),
        "en",
      );
      expect(keys(v?.lines)).toEqual([key]);
    }
  });

  it("says when a known step's control isn't on the screen, but not for a shortcut key", () => {
    const lesson = { title: "Freeze the top row", step: 2, steps: 3 };
    const doc = { title: "Calc how-to", section: "" };
    const last = (o: Partial<Outcome>) =>
      keys(
        describeOutcome(
          outcome({ kind: "answer", explanation: "Choose Sort.", ...o }),
          "en",
        )?.lines,
      ).at(-1);
    for (const reason of ["lesson_not_on_screen", "lesson_other_control"]) {
      expect(last({ reason, lesson, stepInWords: true })).toBe(
        "answer.notOnScreen",
      );
    }
    expect(last({ reason: "docs_not_on_screen", doc })).toBe(
      "answer.notOnScreen",
    );
    expect(last({ reason: "docs_not_on_screen", doc, stepInWords: true })).toBe(
      "answer.docPage",
    );
    expect(last({ reason: "lesson_say", lesson, stepInWords: true })).toBe(
      "answer.lessonStep",
    );
  });

  it("an answer with nothing to point at shows the model's words and the best-guess label", () => {
    const v = describeOutcome(
      outcome({
        kind: "answer",
        explanation: "Use the Insert menu.",
        language: "en",
      }),
      "ar",
    );
    expect(v?.lines[0]).toEqual({ text: "Use the Insert menu.", lang: "en" });
    expect(keys(v?.lines)).toContain("answer.sourceGuess");
    const empty = describeOutcome(outcome({ kind: "answer" }), "en");
    expect(keys(empty?.lines)[0]).toBe("answer.notFound");
  });

  it("missing keys, bad keys and other errors each have plain words", () => {
    const err = (reason: string) =>
      keys(describeOutcome(outcome({ kind: "error", reason }), "en")?.lines)[0];
    expect(err("no_key")).toBe("answer.noKey");
    expect(err("auth")).toBe("answer.badKey");
    expect(err("timeout")).toBe("answer.timeout");
    expect(err("sidecar")).toBe("answer.sidecarDown");
    expect(err("local_only")).toBe("answer.localOnly");
    expect(err("overloaded")).toBe("answer.overloaded");
    expect(err("local_down")).toBe("answer.localDown");
    expect(err("bad_request")).toBe("answer.badRequest");
    expect(err("bad_response")).toBe("answer.badReply");
    expect(err("bad_reply")).toBe("answer.badReply");
    expect(err("something_new")).toBe("answer.failed");
    expect(
      describeOutcome(outcome({ kind: "error", reason: "no_key" }), "en")?.tone,
    ).toBe("error");
  });

  it("key, credit and model errors lead to the right part of Settings", () => {
    const settings = (o: Partial<Outcome>) =>
      describeOutcome(outcome(o), "en")?.settings;
    expect(settings({ kind: "error", reason: "no_credit" })).toBe("keys");
    expect(
      keys(
        describeOutcome(outcome({ kind: "error", reason: "no_credit" }), "en")
          ?.lines,
      ),
    ).toEqual(["answer.noCredit"]);
    expect(settings({ kind: "error", reason: "no_key" })).toBe("setup");
    expect(settings({ kind: "error", reason: "auth" })).toBe("setup");
    expect(settings({ kind: "error", reason: "config" })).toBe("models");
    for (const reason of ["bad_request", "bad_response", "bad_reply"]) {
      expect(settings({ kind: "error", reason })).toBe("models");
    }
    expect(settings({ kind: "error", reason: "timeout" })).toBeUndefined();
    expect(
      settings({ kind: "not_sure", reason: "disagree", keyMissing: true }),
    ).toBe("setup");
    expect(settings({ kind: "not_sure", reason: "disagree" })).toBeUndefined();
  });

  it("a checker that failed means it won't point, with a way to fix it", () => {
    const v = describeOutcome(
      outcome({ kind: "not_sure", reason: "checker_failed" }),
      "en",
    );
    expect(keys(v?.lines)).toEqual([
      "answer.oneAnswered",
      "answer.checkerDown",
    ]);
    expect(v?.settings).toBe("setup");
    const noKey = describeOutcome(
      outcome({ kind: "not_sure", reason: "checker_failed", keyMissing: true }),
      "en",
    );
    expect(keys(noKey?.lines)).toEqual([
      "answer.oneAnswered",
      "answer.keyMissingNote",
    ]);
  });

  it("windows it cannot or may not read", () => {
    const see = (reason: string) =>
      keys(
        describeOutcome(outcome({ kind: "cannot_see", reason }), "en")?.lines,
      )[0];
    expect(see("window_elevated")).toBe("answer.cantSee");
    expect(see("window_private")).toBe("answer.privateWindow");
    expect(see("window_no_app_window")).toBe("answer.noWindow");
    expect(see("window_unreadable")).toBe("answer.unreadable");
  });

  it("a window that changed while thinking is refused", () => {
    const ch = (reason: string) =>
      keys(
        describeOutcome(outcome({ kind: "changed", reason }), "en")?.lines,
      )[0];
    expect(ch("control_gone")).toBe("answer.moved");
    expect(ch("not_in_front")).toBe("answer.notInFront");
  });

  it("names the lesson and step instead of best guess", () => {
    const lesson = { title: "Freeze the top row", step: 2, steps: 3 };
    const v = describeOutcome(
      outcome({
        kind: "answer",
        reason: "lesson_say",
        explanation: "Press Ctrl+S.",
        bestGuess: false,
        lesson,
      }),
      "en",
    );
    expect(keys(v?.lines)).toContain("answer.lessonStep");
    expect(keys(v?.lines)).not.toContain("answer.sourceGuess");
    const step = v?.lines.find(
      (l) => "key" in l && l.key === "answer.lessonStep",
    );
    expect(step && "options" in step ? step.options : null).toEqual({
      n: 2,
      total: 3,
      title: "\u2068Freeze the top row\u2069",
    });
  });

  it("still gives the lesson's step when not sure where the control is", () => {
    const v = describeOutcome(
      outcome({
        kind: "not_sure",
        reason: "disagree",
        explanation: "Choose Freeze First Row.",
        bestGuess: false,
        lesson: { title: "Freeze the top row", step: 3, steps: 3 },
      }),
      "en",
    );
    expect(v?.lines[1]).toEqual({
      text: "Choose Freeze First Row.",
      lang: "en",
    });
    expect(keys(v?.lines)).toContain("answer.lessonStep");
  });

  it("names the docs page, and keeps its words when not sure", () => {
    const doc = { title: "Calc how-to", section: "Sort a list" };
    const answered = describeOutcome(
      outcome({
        kind: "answer",
        reason: "docs_agreed",
        explanation: "Open the Data menu.",
        bestGuess: false,
        doc,
      }),
      "en",
    );
    expect(keys(answered?.lines)).toContain("answer.docSection");
    expect(keys(answered?.lines)).not.toContain("answer.sourceGuess");
    const unsure = describeOutcome(
      outcome({
        kind: "not_sure",
        reason: "disagree",
        explanation: "Open the Data menu.",
        bestGuess: false,
        doc,
      }),
      "en",
    );
    expect(unsure?.lines[1]).toEqual({
      text: "Open the Data menu.",
      lang: "en",
    });
    expect(keys(unsure?.lines)).toContain("answer.docSection");
  });
});

describe("questionAfter", () => {
  it("clears the question after a point", () => {
    expect(questionAfter("point")).toBe("clear");
  });

  it("selects it after any other answer, so typing replaces it", () => {
    for (const kind of [
      "answer",
      "not_sure",
      "cannot_see",
      "changed",
      "error",
    ] as const) {
      expect(questionAfter(kind)).toBe("select");
    }
  });

  it("leaves it alone when the question was cancelled", () => {
    expect(questionAfter("cancelled")).toBe("keep");
  });
});

describe("boxSpeaks", () => {
  it("leaves a guide's step in words to the guide, so it is read once", () => {
    expect(boxSpeaks(outcome({ kind: "answer", guiding: true }))).toBe(false);
    expect(boxSpeaks(outcome({ guiding: true }))).toBe(true);
    expect(boxSpeaks(outcome({ kind: "answer" }))).toBe(true);
  });
});

describe("guideStarted", () => {
  it("unticks the guide once the question points or guides, and only then", () => {
    expect(guideStarted(outcome({}))).toBe(true);
    expect(guideStarted(outcome({ kind: "answer", guiding: true }))).toBe(true);
    expect(guideStarted(outcome({ kind: "not_sure" }))).toBe(false);
  });
});
