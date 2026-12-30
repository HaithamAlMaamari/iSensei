import { describe, expect, it } from "vitest";
import { ar } from "./locales/ar";
import { en } from "./locales/en";
import { boxOf, bubbleLayout, withHeight, type Box } from "./bubble";
import { detectLanguage, formatNumber, i18n, initI18n } from "./index";
import { answerDirection, displayText, textDirection } from "./direction";

const PLURAL = /_(zero|one|two|few|many|other)$/;

/** Keys with plural suffixes folded into one base key. */
function baseKeys(o: Record<string, Record<string, string>>): string[] {
  return Object.entries(o)
    .flatMap(([ns, v]) =>
      Object.keys(v).map((k) => `${ns}.${k.replace(PLURAL, "")}`),
    )
    .filter((k, i, a) => a.indexOf(k) === i)
    .sort();
}

describe("strings", () => {
  it("Arabic has every English key and no extra ones", () => {
    expect(baseKeys(ar)).toEqual(baseKeys(en));
  });

  it("Arabic plurals have all six forms", () => {
    for (const [ns, v] of Object.entries(ar)) {
      const plurals = Object.keys(v as object).filter((k) => PLURAL.test(k));
      const bases = new Set(plurals.map((k) => k.replace(PLURAL, "")));
      for (const b of bases) {
        for (const f of ["zero", "one", "two", "few", "many", "other"]) {
          expect(plurals, `${ns}.${b}`).toContain(`${b}_${f}`);
        }
      }
    }
  });

  it("no string is empty and Arabic strings are in Arabic", () => {
    for (const v of Object.values(ar)) {
      for (const [k, s] of Object.entries(v as Record<string, string>)) {
        expect(s.trim(), k).not.toBe("");
        if (k !== "switchTo") expect(s, k).toMatch(/[؀-ۿ]/);
      }
    }
  });

  it("Arabic strings use Western digits only", () => {
    for (const v of Object.values(ar)) {
      for (const [k, s] of Object.entries(v as Record<string, string>)) {
        expect(s, k).not.toMatch(/[\u0660-\u0669\u06F0-\u06F9]/);
      }
    }
  });

  it("placeholders match between languages", () => {
    const vars = (s: string) =>
      [...s.matchAll(/{{\s*(\w+)/g)].map((m) => m[1]).sort();
    for (const [ns, v] of Object.entries(en)) {
      for (const [k, s] of Object.entries(v as Record<string, string>)) {
        const base = k.replace(PLURAL, "");
        const arV = ar[ns as keyof typeof ar] as Record<string, string>;
        const arKeys = Object.keys(arV).filter(
          (x) => x.replace(PLURAL, "") === base,
        );
        const wanted = vars(s).filter((x) => x !== "count");
        for (const ak of arKeys) {
          expect(
            vars(arV[ak]).filter((x) => x !== "count"),
            `${ns}.${ak}`,
          ).toEqual(wanted);
        }
      }
    }
  });
});

describe("i18next", () => {
  initI18n("en");

  it("uses Arabic plural rules and Western digits", async () => {
    await i18n.changeLanguage("ar");
    expect(i18n.t("question.monitors", { count: 0 })).toBe("لا توجد شاشات");
    expect(i18n.t("question.monitors", { count: 1 })).toBe("شاشة واحدة");
    expect(i18n.t("question.monitors", { count: 2 })).toBe("شاشتان");
    expect(i18n.t("question.monitors", { count: 3 })).toBe("3 شاشات");
    expect(i18n.t("question.monitors", { count: 11 })).toBe("11 شاشة");
    await i18n.changeLanguage("en");
    expect(i18n.t("question.monitors", { count: 1 })).toBe("1 monitor");
    expect(i18n.t("question.monitors", { count: 2 })).toBe("2 monitors");
  });

  it("formats numbers with Western digits in both languages", () => {
    expect(formatNumber(1234, "ar")).toBe("1,234");
    expect(formatNumber(1234, "en")).toBe("1,234");
    expect(formatNumber(3, "ar")).toBe("3");
  });

  it("picks Arabic or English from the OS language list", () => {
    expect(detectLanguage(["ar-OM", "en-US"])).toBe("ar");
    expect(detectLanguage(["fr-FR", "en-GB"])).toBe("en");
    expect(detectLanguage(["fr-FR"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });
});

describe("textDirection", () => {
  it("follows the first strong letter", () => {
    expect(textDirection("اضغط على زر Save")).toBe("rtl");
    expect(textDirection("Click Save، ثم")).toBe("ltr");
    expect(textDirection("123 ثم")).toBe("rtl");
    expect(textDirection("…", "rtl")).toBe("rtl");
  });
});

describe("answerDirection", () => {
  it("keeps an answer's own direction when it starts with an English name", () => {
    expect(answerDirection("Format، ثم اختر «Cells».", "ar")).toBe("rtl");
    expect(answerDirection("“إدراج” is the menu to open.", "en")).toBe("ltr");
  });

  it("leaves it to the words when the language doesn't fit them", () => {
    expect(answerDirection("Ctrl+S", "ar")).toBe("auto");
    expect(answerDirection("٣ صفوف", "en")).toBe("auto");
    // A lesson recorded in Arabic only, asked about in English.
    expect(answerDirection("اكتب القيمة ثم اضغط Enter.", "en")).toBe("auto");
    expect(answerDirection("Click Save.", null)).toBe("auto");
    expect(answerDirection("Click Save.", "")).toBe("auto");
  });
});

describe("displayText", () => {
  // Shown as ⟨…⟩, so a failure can be read.
  const shown = (s: string) =>
    displayText(s)
      .replace(/[\u2066\u2068]/g, "⟨")
      .replace(/\u2069/g, "⟩");

  it("keeps formulas and signed numbers in order, without the full stop after them", () => {
    expect(shown("اكتب =SUM(A1:A5) في هذه الخلية.")).toBe(
      "اكتب ⟨=SUM(A1:A5)⟩ في هذه الخلية.",
    );
    expect(shown("اكتب =SUM(A1:A5).")).toBe("اكتب ⟨=SUM(A1:A5)⟩.");
    expect(shown("اكتب -5، ثم اضغط Enter")).toBe("اكتب ⟨-5⟩، ثم اضغط Enter");
    expect(shown("الصيغة (=A1+B1) تجمع.")).toBe("الصيغة (⟨=A1+B1⟩) تجمع.");
    expect(shown("=$A$1*2")).toBe("⟨=$A$1*2⟩");
  });

  it("keeps a formula whole, spaces and quotes too", () => {
    expect(shown('اكتب =IF(SUM(A1:A3) > 5, "نعم", "no")، ثم')).toBe(
      'اكتب ⟨=IF(SUM(A1:A3) > 5, "نعم", "no")⟩، ثم',
    );
    // Never closed: only what is typed first, not the sentence after it.
    expect(shown("اكتب =SUM( ثم حدّد الخلايا واكتب )")).toBe(
      "اكتب ⟨=SUM(⟩ ثم حدّد الخلايا واكتب )",
    );
  });

  it("keeps both sides of a formula in order when it has spaces", () => {
    expect(shown("اكتب =A1 - B1 في الخلية")).toBe("اكتب ⟨=A1 - B1⟩ في الخلية");
    expect(shown("اكتب =SUM(A1:A5) / 2.")).toBe("اكتب ⟨=SUM(A1:A5) / 2⟩.");
    expect(shown('اكتب =A1 & " " & B1، ثم')).toBe('اكتب ⟨=A1 & " " & B1⟩، ثم');
    expect(shown("اكتب =(A1 + B1) * -2 ثم اضغط Enter")).toBe(
      "اكتب ⟨=(A1 + B1) * -2⟩ ثم اضغط Enter",
    );
    expect(shown("اكتب =A1- B1 >= $C$1 هنا")).toBe(
      "اكتب ⟨=A1- B1 >= $C$1⟩ هنا",
    );
    expect(shown("اكتب =-A1 + 5 هنا")).toBe("اكتب ⟨=-A1 + 5⟩ هنا");
    // The sentence goes on after the formula.
    expect(shown("اكتب =A1 - ثم اضغط Enter")).toBe(
      "اكتب ⟨=A1⟩ - ثم اضغط Enter",
    );
    expect(shown("اكتب =A1 Enter")).toBe("اكتب ⟨=A1⟩ Enter");
  });

  it("keeps a quoted name in order, once", () => {
    expect(shown("اضغط «Save As...».")).toBe("اضغط «⟨Save As...⟩».");
    expect(shown("Click “حفظ باسم...”.")).toBe("Click “⟨حفظ باسم...⟩”.");
    const once = displayText("اضغط «Save As...» واكتب -5");
    expect(displayText(once)).toBe(once);
  });

  it("shows Western digits, except in a name on the person's screen", () => {
    expect(shown("اكتب ٢٥ في الصف ۳")).toBe("اكتب 25 في الصف 3");
    expect(shown("اكتب -٥")).toBe("اكتب ⟨-5⟩");
    expect(shown("١٬٢٣٤٫٥")).toBe("1,234.5");
    expect(shown("افتح «ورقة ٢» واكتب ٣")).toBe("افتح «⟨ورقة ٢⟩» واكتب 3");
    expect(shown('افتح "ورقة ٢"')).toBe('افتح "⟨ورقة ٢⟩"');
  });

  it("leaves plain words and dashes alone", () => {
    for (const s of [
      "Click Bold - the B on the toolbar.",
      "اضغط Ctrl+S - للحفظ",
      "Press Ctrl+- to zoom out.",
      "",
    ]) {
      expect(displayText(s)).toBe(s);
    }
  });
});

describe("bubbleLayout", () => {
  const screen = { width: 1920, height: 1080 };
  const mid = { x: 960, y: 500 };

  it("opens right for English and left for Arabic", () => {
    expect(bubbleLayout(mid, screen, "ltr").side).toBe("right");
    expect(bubbleLayout(mid, screen, "rtl").side).toBe("left");
  });

  it("flips near the edges", () => {
    expect(bubbleLayout({ x: 1800, y: 500 }, screen, "ltr").side).toBe("left");
    expect(bubbleLayout({ x: 40, y: 500 }, screen, "rtl").side).toBe("right");
    expect(bubbleLayout({ x: 960, y: 1050 }, screen, "ltr").vertical).toBe(
      "above",
    );
  });

  it("keeps a long explanation on screen near the bottom edge", () => {
    const tall = withHeight(300);
    const near = bubbleLayout({ x: 960, y: 900 }, screen, "ltr", tall);
    expect(near.vertical).toBe("above");
    expect(near.y + 300).toBeLessThanOrEqual(screen.height);
    expect(near.y).toBeGreaterThanOrEqual(0);
    // Taller than the room above and below: moved, not cut off.
    const huge = withHeight(700);
    for (const y of [100, 540, 1000]) {
      const l = bubbleLayout({ x: 960, y }, screen, "ltr", huge);
      expect(l.y).toBeGreaterThanOrEqual(0);
      expect(l.y + 700).toBeLessThanOrEqual(screen.height);
    }
  });

  it("stays on a narrow screen when neither side has room for it", () => {
    const size = withHeight(100);
    for (const width of [683, 720]) {
      const narrow = { width, height: 500 };
      const at = { x: width / 2, y: 120 };
      for (const dir of ["ltr", "rtl"] as const) {
        const l = bubbleLayout(at, narrow, dir, size);
        expect(l.side).toBe(dir === "ltr" ? "right" : "left");
        const b = boxOf(l, size);
        expect(b.left).toBeGreaterThanOrEqual(0);
        expect(b.right).toBeLessThanOrEqual(width);
        // It is under the pointer now, so it starts below the tail.
        expect(b.top).toBeGreaterThanOrEqual(at.y + size.pointerH);
        const low = boxOf(
          bubbleLayout({ ...at, y: 480 }, narrow, dir, size),
          size,
        );
        expect(low.bottom).toBeLessThan(480);
      }
    }
  });

  it("uses the measured height to choose below or above", () => {
    const at = { x: 960, y: 900 };
    expect(bubbleLayout(at, screen, "ltr", withHeight(60)).vertical).toBe(
      "below",
    );
    expect(bubbleLayout(at, screen, "ltr", withHeight(200)).vertical).toBe(
      "above",
    );
  });

  it("stays beside a whole grid of squares, on either side", () => {
    const grid = { left: 900, top: 300, right: 1050, bottom: 540 };
    const size = withHeight(100);
    const r = bubbleLayout(mid, screen, "ltr", size, grid);
    expect([r.side, r.x]).toEqual(["right", 1062]);
    const l = bubbleLayout(mid, screen, "rtl", size, grid);
    expect([l.side, l.x]).toEqual(["left", 888]);
    // No room to its right: the other side, not over it.
    const edge = { left: 1600, top: 120, right: 1760, bottom: 360 };
    const at = { x: 1610, y: 160 };
    const f = bubbleLayout(at, screen, "ltr", size, edge);
    expect([f.side, f.x]).toEqual(["left", 1588]);
    // No room anywhere: next to the pointer, as always.
    const small = { width: 500, height: 400 };
    const wide = { left: 0, top: 0, right: 500, bottom: 400 };
    expect(bubbleLayout({ x: 110, y: 90 }, small, "ltr", size, wide)).toEqual(
      bubbleLayout({ x: 110, y: 90 }, small, "ltr", size),
    );
  });

  it("covers no open menu or window, wherever there is room", () => {
    const size = withHeight(150);
    // LibreOffice Writer in Arabic: the Format menu, and the Page Style window.
    const menu = { left: 1552, top: 45, right: 1753, bottom: 687 };
    const page = { left: 554, top: 235, right: 1366, bottom: 789 };
    const cases: [{ x: number; y: number }, Box][] = [
      [{ x: 1652, y: 312 }, menu],
      [{ x: 1730, y: 670 }, menu],
      [{ x: 1200, y: 400 }, page],
      [{ x: 600, y: 700 }, page],
      [{ x: 1652, y: 312 }, page], // it opened after the press on the menu
    ];
    for (const [at, clear] of cases) {
      for (const dir of ["ltr", "rtl"] as const) {
        const b = boxOf(bubbleLayout(at, screen, dir, size, clear), size);
        const apart =
          b.right <= clear.left ||
          b.left >= clear.right ||
          b.bottom <= clear.top ||
          b.top >= clear.bottom;
        expect(apart, `${dir} ${at.x},${at.y}`).toBe(true);
        expect(b.left >= 0 && b.right <= 1920).toBe(true);
        expect(b.top >= 0 && b.bottom <= 1080).toBe(true);
        const onTip =
          b.left < at.x + 1 &&
          b.right > at.x &&
          b.top <= at.y &&
          b.bottom > at.y;
        expect(onTip).toBe(false);
      }
    }
  });

  it("doesn't go far from the pointer to cover nothing", () => {
    const size = withHeight(150);
    // A wide window that leaves room only at its far end.
    const wide = { left: 0, top: 20, right: 1540, bottom: 1060 };
    const at = { x: 300, y: 500 };
    expect(bubbleLayout(at, screen, "ltr", size, wide)).toEqual(
      bubbleLayout(at, screen, "ltr", size),
    );
  });

  it("stays by the pointer when that covers nothing that opened", () => {
    const size = withHeight(100);
    const far = { left: 100, top: 100, right: 500, bottom: 300 };
    expect(bubbleLayout(mid, screen, "ltr", size, far)).toEqual(
      bubbleLayout(mid, screen, "ltr", size),
    );
  });

  it("never moves the anchor off the pointer's side", () => {
    const l = bubbleLayout(mid, screen, "rtl");
    expect(l.x).toBeLessThan(mid.x);
    expect(l.shift.startsWith("-100%")).toBe(true);
    const r = bubbleLayout(mid, screen, "ltr");
    expect(r.x).toBeGreaterThan(mid.x);
  });
});

describe("CSS rules for right-to-left", () => {
  const css = import.meta.glob("../**/*.css", {
    query: "?raw",
    import: "default",
    eager: true,
  }) as Record<string, string>;

  it("found the stylesheets", () => {
    expect(Object.keys(css).sort()).toEqual([
      "../lib/theme.css",
      "../windows/main/main.css",
      "../windows/overlay/overlay.css",
      "../windows/question/question.css",
      "./bubble.css",
      "./fonts.css",
    ]);
  });

  it("uses logical properties, except lines marked /* screen */", () => {
    const physical =
      /^\s*(margin|padding|border)-(left|right)\b|^\s*(left|right)\s*:|text-align:\s*(left|right)|float:\s*(left|right)/;
    for (const [file, text] of Object.entries(css)) {
      text.split("\n").forEach((line, i) => {
        if (line.includes("/* screen */")) return;
        expect(physical.test(line), `${file}:${i + 1} ${line}`).toBe(false);
      });
    }
  });

  it("never sets letter-spacing (it breaks Arabic joins)", () => {
    for (const [file, text] of Object.entries(css)) {
      expect(text, file).not.toMatch(/letter-spacing\s*:/);
    }
  });
});
