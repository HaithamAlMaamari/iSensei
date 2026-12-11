// Question box strings. Temporary home: WP6 moves these into src/i18n/ (i18next).
import type { Language } from "../../lib/app";

export const STRINGS = {
  en: {
    placeholder: "Ask how to do something…",
    hint: "Enter to ask · Esc to close · Ctrl+Shift+Space to open",
    tests: "Tests",
    flyToMouse: "Fly to my mouse in 3 s",
    countdown: (n: number) => `Move your mouse to a spot… ${n}`,
    tour: "Pointing tour",
    diagnostics: "Diagnostics",
    copied: "Copied the full report.",
    language: "عربي",
  },
  ar: {
    placeholder: "اسأل كيف تفعل شيئًا…",
    hint: "Enter للسؤال · Esc للإغلاق · Ctrl+Shift+Space للفتح",
    tests: "اختبارات",
    flyToMouse: "اذهب إلى مؤشر الفأرة بعد ٣ ثوانٍ",
    countdown: (n: number) => `حرّك الفأرة إلى مكان ما… ${n}`,
    tour: "جولة الإشارة",
    diagnostics: "التشخيص",
    copied: "تم نسخ التقرير كاملًا.",
    language: "English",
  },
} satisfies Record<Language, Record<string, unknown>>;
