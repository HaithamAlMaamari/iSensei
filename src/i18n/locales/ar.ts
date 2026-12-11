// Arabic strings. Modern, natural UI Arabic (as in current Windows and phone apps),
// not word-for-word translation. Reviewed by a native speaker before each release.
// Numbers use Western digits (1, 2, 3).
// Arabic plurals need six forms: _zero, _one, _two, _few (3–10), _many (11–99), _other.
// Keyboard key names (Enter, Esc, Ctrl) stay in Latin letters, as printed on the keys.

import type { Strings } from "./en";

export const ar = {
  language: {
    name: "العربية",
    switchTo: "English",
    label: "اللغة",
  },
  question: {
    placeholder: "اكتب سؤالك هنا…",
    hintAsk: "إرسال",
    hintClose: "إغلاق",
    hintOpen: "فتح",
    tests: "وضع الاختبار",
    flyToMouse: "حرّك المؤشر إلى مكان الماوس خلال 3 ثوانٍ",
    countdown: "ضع الماوس في أي مكان… {{n, n}}",
    tour: "جولة تجريبية للمؤشر",
    diagnostics: "تشخيص",
    copied: "تم نسخ التقرير.",
    monitors_zero: "لا توجد شاشات",
    monitors_one: "شاشة واحدة",
    monitors_two: "شاشتان",
    monitors_few: "{{count, n}} شاشات",
    monitors_many: "{{count, n}} شاشة",
    monitors_other: "{{count, n}} شاشة",
    overlaysExact: "تطابق الطبقات: {{ok, n}} من {{total, n}}",
  },
  answer: {
    thinking: "جارٍ قراءة الشاشة…",
    sourceLesson: "من شرح مسجّل",
    sourceDocs: "من مستندات الشركة",
    sourceGuess: "إجابة تقريبية، ليست من شرح مسجّل أو مستندات",
    notSure: "لم أتأكد من مكان هذا الزر، لذلك لن أشير إليه.",
    cantSee: "تعذّر قراءة هذه النافذة. قد تكون مفتوحة بصلاحيات المسؤول.",
    riskyDelete: "تنبيه: هذه الخطوة ستحذف بيانات.",
    riskySend: "تنبيه: هذه الخطوة ستُرسل شيئًا.",
    riskyPay: "تنبيه: هذه الخطوة تتضمن دفع مبلغ.",
    youClick: "أنا أشير، وأنت تضغط.",
    modelError: "تعذّر الاتصال بالنموذج. تأكد من مفتاح API في الإعدادات.",
  },
  main: {
    tagline: "مدرّب على الشاشة: يشير إلى الخطوات ويشرحها، وأنت تضغط بنفسك.",
    skeleton: "نسخة تجريبية مبكرة. الإعدادات قادمة في تحديث لاحق.",
  },
} satisfies Record<keyof Strings, Record<string, string>>;
