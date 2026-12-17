import { describe, expect, it } from "vitest";
import { en } from "../../i18n/locales/en";
import { ar } from "../../i18n/locales/ar";
import { noteLines } from "./note";
import type { PointNote } from "./flight";

const base: PointNote = {
  language: "en",
  explanation: "Click Bold on the toolbar.",
  risk: [],
  bestGuess: true,
  lessSure: false,
  oneModelOnly: false,
  disabled: false,
};

const keyOf = (l: ReturnType<typeof noteLines>[number]) =>
  "key" in l ? l.key : `text:${l.text}`;

describe("answer bubble", () => {
  it("leads with the model's words and labels the best guess", () => {
    expect(noteLines(base).map(keyOf)).toEqual([
      "text:Click Bold on the toolbar.",
      "answer.sourceGuess",
      "answer.youClick",
    ]);
  });

  it("uses its own words when the model's were in the wrong language", () => {
    expect(keyOf(noteLines({ ...base, explanation: " " })[0])).toBe(
      "answer.clickHere",
    );
  });

  it("warns before delete, send and pay, ahead of everything but the words", () => {
    const lines = noteLines({ ...base, risk: ["delete", "pay", "odd"] });
    expect(lines.slice(1, 3)).toEqual([
      { kind: "warn", key: "answer.riskyDelete" },
      { kind: "warn", key: "answer.riskyPay" },
    ]);
  });

  it("says when it is less sure, checked by one model, or greyed out", () => {
    const keys = noteLines({
      ...base,
      lessSure: true,
      oneModelOnly: true,
      disabled: true,
    }).map(keyOf);
    expect(keys).toContain("answer.lessSure");
    expect(keys).toContain("answer.oneModel");
    expect(keys).toContain("answer.disabled");
  });

  it("every key exists in both languages", () => {
    const all = noteLines({
      ...base,
      explanation: "",
      risk: ["delete", "send", "pay"],
      lessSure: true,
      oneModelOnly: true,
      disabled: true,
    });
    for (const l of all) {
      if (!("key" in l)) continue;
      const k = l.key.split(".")[1] as keyof typeof en.answer;
      expect(en.answer[k], l.key).toBeTruthy();
      expect(ar.answer[k], l.key).toBeTruthy();
    }
  });

  it("names the lesson and step instead of best guess", () => {
    const lines = noteLines({
      ...base,
      bestGuess: false,
      lesson: { title: "Freeze the top row", step: 1, steps: 3 },
    });
    expect(lines.map(keyOf)).toEqual([
      "text:Click Bold on the toolbar.",
      "answer.lessonStep",
      "answer.youClick",
    ]);
    expect(lines[1]).toEqual({
      kind: "small",
      key: "answer.lessonStep",
      options: { n: 1, total: 3, title: "Freeze the top row" },
    });
  });

  it("names the docs page and section instead of best guess", () => {
    const lines = noteLines({
      ...base,
      bestGuess: false,
      doc: { title: "Calc how-to", section: "Sort a list" },
    });
    expect(lines.map(keyOf)).toEqual([
      "text:Click Bold on the toolbar.",
      "answer.docSection",
      "answer.youClick",
    ]);
    expect(lines[1]).toEqual({
      kind: "small",
      key: "answer.docSection",
      options: { title: "Calc how-to", section: "Sort a list" },
    });
    const page = noteLines({
      ...base,
      bestGuess: false,
      doc: { title: "Calc how-to", section: "" },
    });
    expect(page[1]).toEqual({
      kind: "small",
      key: "answer.docPage",
      options: { title: "Calc how-to" },
    });
  });
});
