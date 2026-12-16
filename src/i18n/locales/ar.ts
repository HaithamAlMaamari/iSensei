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
    noKey: "لم يُجهَّز iSensei بعد. أضف مفاتيح API من الإعداد، ثم اسأل مرة أخرى.",
    badKey:
      "لم تقبل الشركة المزوّدة مفتاح API. افتح الإعداد لاختباره ولصقه من جديد.",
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
    keyMissingNote:
      "أحد النماذج بلا مفتاح API، لذلك تحقّق منه نموذج واحد فقط. أضف المفتاح من الإعداد.",
    lessSure: "ثقة أقل: حدّدته من الصورة فقط.",
    disabled: "هذا الخيار غير متاح حاليًا.",
    noCredit:
      "نفد رصيد حساب النموذج. أضف رصيدًا لدى المزوّد، أو اختر نموذجًا آخر من الإعدادات.",
    openSettings: "فتح الإعدادات",
    openSetup: "فتح الإعداد",
  },
  main: {
    tagline: "مدرّب على الشاشة: يشير إلى الخطوات ويشرحها، وأنت تضغط بنفسك.",
    version: "الإصدار {{version}}",
    quit: "إنهاء iSensei",
    closeHint: "إغلاق هذه النافذة لا يوقف iSensei. استخدم «إنهاء» لإيقافه.",
  },
  setup: {
    title: "قبل أن تبدأ",
    hotkey: "لتسأل عن أي تطبيق، اضغط هذه المفاتيح معًا:",
    ocrOk: "قراءة النص العربي مثبّتة.",
    ocrMissing:
      "قراءة النص العربي غير مثبّتة بعد، لذلك لا يستطيع iSensei قراءة العربية على الشاشة. تثبيتها يحتاج إلى صلاحيات المسؤول.",
    ocrStep1:
      "افتح إعدادات Windows، ثم «اللغة والمنطقة»، وأضف اللغة العربية مع إبقاء ميزاتها الاختيارية مفعّلة.",
    ocrStep2: "أو شغّل هذا الأمر في PowerShell بصلاحيات المسؤول:",
    ocrOpen: "فتح إعدادات اللغة",
    ocrCopy: "نسخ الأمر",
    copied: "تم النسخ.",
    checkAgain: "إعادة الفحص",
    ocrRestart: "بعد التثبيت، أعد تشغيل iSensei إذا بقيت غير مثبّتة.",
    englishMissing:
      "قراءة النص الإنجليزي غير مثبّتة. أضف اللغة الإنجليزية من «اللغة والمنطقة».",
    keysOk: "مفاتيح API محفوظة للنماذج الأساسية.",
    keysMissing:
      "أضف مفاتيح API للنماذج أدناه. يحتاج iSensei على الأقل إلى مفتاح «المحدِّد».",
    notWindows: "قراءة التطبيقات الأخرى متاحة على Windows فقط في هذا الإصدار.",
  },
  settings: {
    keysTitle: "مفاتيح API",
    keysIntro:
      "تُحفظ المفاتيح في «مدير بيانات الاعتماد» في Windows على هذا الجهاز، ولا تُكتب في أي ملف أو سجل. والدفع يكون للمزوّد مباشرة.",
    keyStored: "محفوظ",
    keyMissing: "غير مضاف",
    keyPlaceholder: "الصق المفتاح هنا",
    save: "حفظ",
    remove: "حذف",
    usedBy: "يستخدمه: {{roles}}",
    notUsed: "لا يستخدمه أي نموذج حاليًا",
    keySaved: "تم حفظ المفتاح.",
    keySavedTesting: "تم حفظ المفتاح. جارٍ اختباره…",
    keySavedWorks: "تم حفظ المفتاح وقبِلته {{provider}}.",
    keyRemoved: "تم حذف المفتاح.",
    modelsTitle: "النماذج",
    modelsIntro:
      "لا يشير iSensei إلا إذا اتفق نموذجان من شركتين مختلفتين. «المحدِّد» يختار، و«المدقِّق» يتأكد، و«الاحتياطي» يعتمد على الصورة وحدها عند الحاجة.",
    rolePicker: "المحدِّد",
    roleChecker: "المدقِّق",
    roleGrounder: "الاحتياطي",
    provider: "المزوّد",
    model: "النموذج",
    effort: "مستوى التفكير",
    effortDefault: "الافتراضي",
    effortLow: "منخفض",
    effortMedium: "متوسط",
    effortHigh: "مرتفع",
    effortXhigh: "مرتفع جدًا",
    effortMax: "أقصى حد",
    onThisComputer: "على هذا الجهاز",
    test: "اختبار",
    testing: "جارٍ الاختبار…",
    testOk: "يعمل.",
    localOnly: "النماذج المحلية فقط (لا يخرج شيء من هذا الجهاز)",
    localOnlyForced: "مفعّل من خلال إعداد ISENSEI_LOCAL_ONLY.",
    saveModels: "حفظ النماذج",
    saved: "تم الحفظ.",
    unsaved: "لديك تغييرات لم تُحفظ.",
    file: "ملف الإعدادات: {{path}}",
    builtIn: "تُستخدم الإعدادات الافتراضية.",
    sidecarDown:
      "الخدمة المساعدة في iSensei لا تعمل، لذلك تعذّر تحميل الإعدادات. أعد تشغيل iSensei.",
    theProvider: "المزوّد",
    errNoKey: "لم يُحفظ مفتاح {{provider}} بعد. أضفه من قسم «مفاتيح API».",
    errAuth:
      "لم تقبل {{provider}} هذا المفتاح. ربما فيه خطأ، أو حُذف، أو يخص حسابًا آخر. انسخه من جديد من حسابك في {{provider}}.",
    errNoCredit:
      "نفد الرصيد في حسابك لدى {{provider}}. أضف رصيدًا أو وسيلة دفع من موقع {{provider}}، ثم أعد الاختبار.",
    errRateLimit: "{{provider}} مشغولة حاليًا. انتظر دقيقة ثم أعد الاختبار.",
    errTimeout:
      "تأخّرت {{provider}} في الرد. تحقّق من اتصالك بالإنترنت ثم أعد الاختبار.",
    errUnavailable:
      "تعذّر الوصول إلى {{provider}}. تحقّق من اتصالك بالإنترنت، أو مما إذا كان جدار حماية أو VPN يحجبها.",
    errConfig: "إعدادات النماذج تحتاج إلى تصحيح. راجع قسم «النماذج».",
    errLocalOnly:
      "وضع النماذج المحلية مفعّل، لذلك لن يستخدم iSensei {{provider}}. أوقفه من قسم «النماذج» لاستخدامها.",
    errBadRequest:
      "رفضت {{provider}} الطلب. تحقّق من اسم النموذج في قسم «النماذج».",
    errRefused: "رفضت {{provider}} الرد على الاختبار. أعد الاختبار.",
    errBadResponse:
      "أرسلت {{provider}} ردًا لا يستطيع iSensei قراءته. تحقّق من اسم النموذج في قسم «النماذج».",
    errSidecar: "توقفت الخدمة المساعدة في iSensei. أعد تشغيل iSensei.",
    errFailed: "حدث خطأ ما. حاول مرة أخرى، وأعد تشغيل iSensei إذا تكرر ذلك.",
  },
  wizard: {
    title: "الإعداد",
    stepOf: "الخطوة {{n, n}} من {{total, n}}",
    introTitle: "أهلًا بك في iSensei",
    intro1:
      "يرى iSensei التطبيق الذي تستخدمه ويشير إلى الزر الذي تحتاجه، وأنت تضغط بنفسك.",
    intro2:
      "قبل أن يشير، يسأل نموذجَي ذكاء اصطناعي من شركتين مختلفتين، ولا يشير إلا إذا اتفقا. لذلك تحتاج إلى مفتاح API من كل شركة. المفتاح يشبه كلمة المرور، ويسمح لـ iSensei باستخدام حسابك.",
    intro3:
      "تدفع للشركتين مباشرة، والسؤال الواحد يكلّف عادةً نحو 4 سنتات أمريكية. وتبقى مفاتيحك في «مدير بيانات الاعتماد» في Windows على هذا الجهاز.",
    start: "ابدأ",
    later: "الإعداد لاحقًا",
    useLocal: "استخدام نماذج محلية بدلًا من ذلك",
    keyTitle: "أضف مفتاح {{provider}}",
    forPicker: "يختار هذا النموذج العنصر الذي سيشير إليه iSensei.",
    forChecker:
      "يتحقّق هذا النموذج من الاختيار، ولا يشير iSensei إلا إذا اتفق النموذجان.",
    get1: "سجّل الدخول إلى {{provider}}، أو أنشئ حسابًا.",
    openPage: "فتح صفحة مفاتيح {{provider}}",
    get2: "أنشئ مفتاح API جديدًا وانسخه.",
    get3: "الصقه هنا، ثم اضغط «حفظ واختبار».",
    keyLabel: "مفتاح API من {{provider}}",
    saveTest: "حفظ واختبار",
    testing: "جارٍ الاختبار…",
    testAgain: "إعادة الاختبار",
    works: "يعمل. قبِلت {{provider}} المفتاح.",
    savedEarlier: "يوجد مفتاح {{provider}} محفوظ مسبقًا.",
    keyEmpty: "الصق المفتاح أولًا.",
    keySpaces: "يحتوي المفتاح على مسافات. انسخه مرة أخرى دفعة واحدة.",
    keyShort: "هذا أقصر من أن يكون مفتاح API. انسخ المفتاح كاملًا.",
    keyOtherProvider:
      "يبدو أن هذا مفتاح من {{owner}}. الصق هنا مفتاحك من {{provider}}.",
    back: "رجوع",
    next: "التالي",
    skip: "تخطَّ الآن",
    doneTitle: "كل شيء جاهز",
    doneTitleNot: "اقتربت من النهاية",
    doneReady: "تم إعداد النموذجين واختبارهما.",
    doneMissing:
      "ما زال ينقص: {{providers}}. يحتاج iSensei إلى هذه المفاتيح قبل أن يشير، ويمكنك إضافتها متى شئت من قسم «مفاتيح API» أدناه.",
    doneHow:
      "اضغط على التطبيق الذي تحتاج مساعدة فيه، ثم اضغط هذه المفاتيح معًا واكتب سؤالك:",
    doneOcr:
      "قراءة النص العربي غير مثبّتة بعد. راجع «قبل أن تبدأ» أدناه لإضافتها.",
    finish: "إنهاء",
    runAgain: "إعادة الإعداد",
  },
} satisfies Record<keyof Strings, Record<string, string>>;
