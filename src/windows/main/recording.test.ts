import { describe, expect, it } from "vitest";
import { en } from "../../i18n/locales/en";
import { ar } from "../../i18n/locales/ar";
import {
  lessonTitle,
  recordErrorKey,
  sortLessons,
  titleAfterStop,
  type LessonInfo,
} from "./recording";

const lesson = (id: string, app: string, en?: string, ar?: string) =>
  ({
    id,
    app,
    process: `${app}.exe`,
    title: { en, ar },
    steps: 3,
    folder: null,
  }) as LessonInfo;

describe("lessons", () => {
  it("shows the title in the UI language, then the other, then the id", () => {
    expect(lessonTitle(lesson("x", "a", "Save", "حفظ"), "ar")).toBe("حفظ");
    expect(lessonTitle(lesson("x", "a", "Save"), "ar")).toBe("Save");
    expect(lessonTitle(lesson("x", "a"), "en")).toBe("x");
  });

  it("sorts by app, then title", () => {
    const sorted = sortLessons(
      [
        lesson("b", "scalc", "Sort"),
        lesson("c", "mspaint", "Crop"),
        lesson("a", "scalc", "Freeze"),
      ],
      "en",
    );
    expect(sorted.map((l) => l.id)).toEqual(["c", "a", "b"]);
  });

  it("keeps the typed title when no lesson was saved", () => {
    expect(titleAfterStop("Freeze a row", { saved: false })).toBe(
      "Freeze a row",
    );
    expect(titleAfterStop("Freeze a row", { saved: true })).toBe("");
  });

  it("every recording error has words in both languages", () => {
    for (const code of [
      "not_supported",
      "already_recording",
      "no_title",
      "x",
    ]) {
      const k = recordErrorKey(code).split(".")[1] as keyof typeof en.lessons;
      expect(en.lessons[k], code).toBeTruthy();
      expect(ar.lessons[k], code).toBeTruthy();
    }
  });
});
