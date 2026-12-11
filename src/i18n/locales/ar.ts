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
    timings:
      "آخر إجابة {{total}} ث: النافذة {{read}} ث، النماذج {{models}} ث في {{rounds}} جولة، التحقق {{check}} ث",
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
    finding: "أبحث عن الزر المناسب…",
    checking: "أتأكد أنه ما زال في مكانه…",
    stop: "للإيقاف",
    clickHere: "اضغط هنا.",
    notFound: "لم أجد في هذه النافذة ما يناسب طلبك.",
    maybeOneOf: "ربما يكون أحد هذه: {{names}}.",
    moved: "تغيّرت النافذة أثناء البحث، لذلك لن أشير. اسأل مرة أخرى.",
    notInFront:
      "انتقلت إلى نافذة أخرى، لذلك لن أشير. ارجع إليها واسأل مرة أخرى.",
    noWindow: "اضغط على التطبيق الذي تريد المساعدة فيه، ثم اسأل مرة أخرى.",
    minimized: "النافذة مصغّرة. افتحها ثم اسأل مرة أخرى.",
    privateWindow:
      "تبدو هذه النافذة خاصة (كلمات مرور أو تصفّح خاص)، لذلك لن أقرأها.",
    unreadable: "تعذّرت قراءة هذه النافذة. حاول مرة أخرى أو جرّب تطبيقًا آخر.",
    noKey: "أضف مفتاح API للنموذج أولًا، ثم اسأل مرة أخرى.",
    badKey: "لم يقبل النموذج مفتاح API. تحقّق منه ثم اسأل مرة أخرى.",
    rateLimit: "النموذج مشغول حاليًا. انتظر قليلًا ثم اسأل مرة أخرى.",
    timeout: "تأخّر النموذج في الرد. اسأل مرة أخرى.",
    unreachable: "تعذّر الوصول إلى النموذج. تحقّق من اتصالك بالإنترنت.",
    refused: "رفض النموذج الإجابة. جرّب صياغة السؤال بطريقة أخرى.",
    configError: "إعدادات النموذج تحتاج إلى تصحيح (راجع ملف models.toml).",
    localOnly: "وضع التشغيل المحلي مفعّل، لذلك لن أرسل هذا إلى نموذج سحابي.",
    sidecarDown: "الخدمة المساعدة في iSensei لا تعمل. أعد تشغيل iSensei.",
    notSupported: "قراءة النوافذ غير مدعومة على هذا النظام حتى الآن.",
    failed: "حدث خطأ ما. اسأل مرة أخرى.",
    oneModel: "تحقّق منه نموذج واحد فقط.",
    keyMissingNote: "أحد النماذج بلا مفتاح API، لذلك تحقّق منه نموذج واحد فقط.",
    lessSure: "ثقة أقل: حدّدته من الصورة فقط.",
    disabled: "هذا الخيار غير متاح حاليًا.",
  },
  main: {
    tagline: "مدرّب على الشاشة: يشير إلى الخطوات ويشرحها، وأنت تضغط بنفسك.",
    skeleton: "نسخة تجريبية مبكرة. الإعدادات قادمة في تحديث لاحق.",
  },
} satisfies Record<keyof Strings, Record<string, string>>;
