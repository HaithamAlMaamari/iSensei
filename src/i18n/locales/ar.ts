// Arabic strings. Reviewed by a native speaker before each release.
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
    placeholder: "اسأل كيف تفعل شيئًا…",
    hintAsk: "للسؤال",
    hintClose: "للإغلاق",
    hintOpen: "للفتح",
    tests: "اختبارات",
    flyToMouse: "انتقل إلى مؤشر الفأرة بعد ٣ ثوانٍ",
    countdown: "حرّك الفأرة إلى مكان ما… {{n, n}}",
    tour: "جولة الإشارة",
    diagnostics: "التشخيص",
    copied: "تم نسخ التقرير كاملًا.",
    monitors_zero: "لا توجد شاشات",
    monitors_one: "شاشة واحدة",
    monitors_two: "شاشتان",
    monitors_few: "{{count, n}} شاشات",
    monitors_many: "{{count, n}} شاشة",
    monitors_other: "{{count, n}} شاشة",
    overlaysExact: "الطبقات المطابقة تمامًا: {{ok, n}} من {{total, n}}",
  },
  answer: {
    thinking: "أنظر إلى شاشتك…",
    sourceLesson: "من درس مسجّل",
    sourceDocs: "من مستندات شركتك",
    sourceGuess: "أفضل تخمين، وليس من درس أو مستندات",
    notSure: "لست متأكدًا أي عنصر تقصد، لذلك لن أشير.",
    cantSee: "لا أستطيع رؤية هذه النافذة. ربما تعمل بصلاحيات المسؤول.",
    riskyDelete: "انتبه: هذه الخطوة تحذف شيئًا.",
    riskySend: "انتبه: هذه الخطوة ترسل شيئًا.",
    riskyPay: "انتبه: هذه الخطوة تدفع أو تنفق مالًا.",
    youClick: "أنت من يضغط.",
    modelError: "تعذّر الوصول إلى النموذج. تحقّق من مفتاح API في الإعدادات.",
  },
  main: {
    tagline: "معلّم على الشاشة. يشير ويشرح، وأنت من يضغط.",
    skeleton: "نسخة مبكرة. تأتي الإعدادات في إصدار لاحق.",
  },
} satisfies Record<keyof Strings, Record<string, string>>;
