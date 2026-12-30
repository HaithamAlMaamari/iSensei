import { describe, expect, it } from "vitest";
import { en } from "../../i18n/locales/en";
import { ar } from "../../i18n/locales/ar";
import { bubbleSide, docLine, lookingLines, noteLines } from "./note";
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
  it("keeps the step's words while the next one is looked for", () => {
    const step = { ...base, risk: ["delete"] };
    expect(lookingLines(step).map(keyOf)).toEqual([
      "text:Click Bold on the toolbar.",
      "guide.looking",
    ]);
  });

  it("makes room for the list a press opens, in both directions", () => {
    const button = { ...base, opens: true };
    expect(bubbleSide(button, "ltr", false)).toBe("ltr");
    expect(bubbleSide(button, "ltr", true)).toBe("rtl");
    expect(bubbleSide(button, "rtl", true)).toBe("ltr");
    expect(bubbleSide(base, "ltr", true)).toBe("ltr");
  });

  it("leads with the model's words and labels the best guess", () => {
    expect(noteLines(base).map(keyOf)).toEqual([
      "text:Click Bold on the toolbar.",
      "answer.sourceGuess",
      "answer.youClick",
    ]);
  });

  it("ends with the voice note when the answer can't be read aloud", () => {
    const lines = noteLines({ ...base, voiceMissing: true }).map(keyOf);
    expect(lines.at(-1)).toBe("answer.noVoice");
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

  it("in a guide says how to go on and stop, and what typing does", () => {
    const guide = {
      typing: true,
      next: "Ctrl+Shift+Enter",
      stop: "Ctrl+Shift+F7",
      unavailable: false,
    };
    const keys = noteLines({ ...base, guide }).map(keyOf);
    expect(keys.slice(-2)).toEqual(["guide.typing", "guide.keys"]);
    expect(keys).not.toContain("answer.youClick");
    expect(noteLines({ ...base, guide }).at(-1)).toMatchObject({
      options: {
        next: "\u2066Ctrl+Shift+Enter\u2069",
        stop: "\u2066Ctrl+Shift+F7\u2069",
      },
    });
    const off = { typing: false, next: "", stop: "", unavailable: true };
    expect(noteLines({ ...base, guide: off }).map(keyOf)).toContain(
      "guide.unavailable",
    );
  });

  it("never promises to go on by itself after a password", () => {
    const guide = {
      typing: false,
      byHand: true,
      next: "Ctrl+Shift+Enter",
      stop: "Ctrl+Shift+Space",
      unavailable: false,
    };
    const keys = noteLines({ ...base, guide }).map(keyOf);
    expect(keys.at(-1)).toBe("guide.nextWhenDone");
    expect(keys).not.toContain("guide.typing");
    expect(keys).not.toContain("guide.keys");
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
      options: { n: 1, total: 3, title: "\u2068Freeze the top row\u2069" },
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
      options: {
        title: "\u2068Calc how-to\u2069",
        section: "\u2068Sort a list\u2069",
      },
    });
    const page = noteLines({
      ...base,
      bestGuess: false,
      doc: { title: "Calc how-to", section: "" },
    });
    expect(page[1]).toEqual({
      kind: "small",
      key: "answer.docPage",
      options: { title: "\u2068Calc how-to\u2069" },
    });
  });

  it("keeps an Arabic page title in order inside an English sentence", async () => {
    const { i18n, initI18n } = await import("../../i18n");
    initI18n();
    const line = docLine({
      title: "دليل إعدادات Windows",
      section: "إضافة لغة",
    });
    for (const lng of ["en", "ar"]) {
      const text = i18n.t(line.key, { ...line.options, lng });
      expect(text).toContain("\u2068دليل إعدادات Windows\u2069");
      expect(text).toContain("\u2068إضافة لغة\u2069");
    }
  });
});
