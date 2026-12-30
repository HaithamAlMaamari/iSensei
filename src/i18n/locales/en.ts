// English strings. Every key here must exist in ar.ts too (checked in i18n.test.ts).
// Plurals use i18next suffixes: English needs _one and _other; Arabic needs all six.

export const en = {
  language: {
    name: "English",
    switchTo: "عربي",
    label: "Language",
  },
  question: {
    placeholder: "Ask how to do something…",
    tooLong:
      "This question is too long: {{length, n}} characters, and the limit is {{max, n}}. Shorten it to ask.",
    hintAsk: "to ask",
    hintClose: "to close",
    hintOpen: "to open",
    tests: "Tests",
    flyToMouse: "Fly to my mouse in 3 s",
    countdown: "Move your mouse to a spot… {{n, n}}",
    tour: "Pointing tour",
    diagnostics: "Diagnostics",
    copied: "Copied the full report.",
    monitors_one: "{{count, n}} monitor",
    monitors_other: "{{count, n}} monitors",
    overlaysExact: "{{ok, n}} of {{total, n}} overlays fit exactly",
    timings:
      "Last answer {{total}} s: window {{read}} s, models {{models}} s in {{rounds}} round(s), re-check {{check}} s",
  },
  answer: {
    thinking: "Looking at your screen…",
    sourceLesson: "From a recorded lesson",
    lessonStep:
      "Step {{n, n}} of {{total, n}} in the lesson “{{title}}” (preview)",
    sourceDocs: "From your company's docs",
    docPage: "From your company's docs: “{{title}}” (preview)",
    docSection:
      "From your company's docs: “{{title}}”, section “{{section}}” (preview)",
    sourceGuess: "Best guess, not from a lesson or docs",
    notSure: "I'm not sure which control that is, so I won't point.",
    oneAnswered: "I won't point: only one of the two models could answer.",
    sizeTooBig:
      "That table is bigger than this grid allows. Open the Table menu, choose Insert Table and type the size.",
    sizeUnclear:
      "I couldn't work out the table's size. Ask again with the number of columns and rows, for example 4 columns and 3 rows.",
    cantSee: "I can't see this window. It may be running as administrator.",
    riskyDelete: "Careful: this step deletes something.",
    riskySend: "Careful: this step sends something.",
    riskyPay: "Careful: this step pays or spends money.",
    youClick: "You do the clicking.",
    modelError: "I couldn't reach the model. Check your API key in Settings.",
    finding: "Finding the right control…",
    checking: "Checking it's still there…",
    stop: "to stop",
    clickHere: "Click here.",
    notFound: "I couldn't find a control for that in this window.",
    maybeOneOf: "It might be one of these: {{names}}.",
    maybeThis: "It might be “{{name}}”.",
    notOnScreen:
      "I can't find this control on the screen. It may be in another tab or window, or your version may be different.",
    moved:
      "The window changed while I was looking, so I won't point. Ask again.",
    notInFront:
      "You switched to another window, so I won't point. Go back to it and ask again.",
    covered:
      "Something is covering that control, so I won't point. Close the pop-up or list on top of it, then ask again.",
    coveredBy:
      "The “{{name}}” window is on top of that control, so I won't point. Close it, then ask again.",
    coveredByUs:
      "iSensei's own window is on top of that control. Close it or move it, then ask again.",
    noWindow: "Click the app you want help with, then ask again.",
    minimized: "That window is minimized. Open it, then ask again.",
    privateWindow:
      "This window looks private (passwords or private browsing), so I won't read it.",
    unreadable: "I couldn't read this window. Try again, or try another app.",
    noKey:
      "iSensei isn't set up yet. Add your API keys in setup, then ask again.",
    badKey:
      "The model company didn't accept your API key. Open setup to test it and paste it again.",
    rateLimit:
      "The model isn't taking more questions right now. Wait a moment and ask again. If it keeps happening, your account may have reached its daily limit.",
    overloaded:
      "The model company's service is busy or having trouble right now. Wait a moment and ask again.",
    timeout: "The model took too long to answer. Ask again.",
    unreachable:
      "I couldn't reach the model. Check your internet connection, or whether a firewall or VPN blocks it.",
    localDown:
      "The model on this computer isn't answering. Start Ollama or LM Studio, then ask again.",
    refused: "The model declined to answer. Try asking another way.",
    badRequest:
      "The model refused the request. Its name may be wrong, or it can't read pictures. Check it under Models in Settings.",
    badReply:
      "I couldn't use the model's answer. Ask again. If it keeps happening, choose another model in Settings.",
    configError: "The model settings need fixing (see models.toml).",
    localOnly: "Local-only mode is on, so I won't send this to a cloud model.",
    sidecarDown:
      "iSensei's helper stopped. Ask again and it will start by itself. If this keeps happening, install iSensei again.",
    notSupported: "Reading windows isn't supported on this system yet.",
    failed: "Something went wrong. Ask again.",
    oneModel: "Checked by one model only.",
    noVoice:
      "This answer can't be read aloud: this computer has no voice for its language. Add one under Voice in iSensei's settings.",
    keyMissingNote:
      "One model has no API key, so the answer couldn't be double-checked. Add the key in setup.",
    checkerDown:
      "The second model may be busy. Wait a moment and ask again. If it keeps happening, test its key and credit in setup.",
    lessSure: "Less sure: I found it from the picture only.",
    disabled: "This control is greyed out right now.",
    noCredit:
      "The model's account is out of credit. Add credit with the provider, or choose another model in Settings.",
    openSettings: "Open Settings",
    openSetup: "Open setup",
  },
  guide: {
    option: "Guide me step by step",
    selectFirst:
      "If your task is about a cell, some text or a picture, select it before you ask.",
    optionNote:
      "After each step I look again and point at the next one. Every look is another paid question with a new screenshot. When I'm not sure, I look again by myself after you click something and the window changes, 3 times in a row at most. While I guide you, I notice where you click. I don't watch your keyboard, but text you've typed shows in the screenshot, except passwords and other secrets I hide.",
    keys: "Next step: {{next}} · Stop: {{stop}}",
    typing: "I'll go on when you're done with this field.",
    looking: "Looking for the next step…",
    nextWhenDone: "Press {{next}} when it's done, or {{stop}} to stop.",
    lookAgain: "Press {{next}} and I'll look again, or {{stop}} to stop.",
    looksAgain:
      "When you click and the window changes, I'll look again. Or press {{next}}. Stop: {{stop}}",
    maybeDone: "This may already be finished. Check the result.",
    checkerDown:
      "The second model may be busy. If it keeps happening, stop and test its key and credit in setup.",
    covered:
      "Something is on top of the next control. Close it or move it and I'll point.",
    coveredBy:
      "The “{{name}}” window is on top of the next control. Close it and I'll point.",
    coveredByUs:
      "iSensei's own window is on top of the next control. Close it or move it and I'll point.",
    moved: "The window changed while I was looking, so I won't point.",
    gone: "The next control is out of view. Scroll or go back to it.",
    done: "All done.",
    arrived: "You're there. Start with this field: {{field}}",
    arrivedHere: "You're there. Fill in the form from here.",
    stopped: "I've stopped guiding you.",
    stoppedOtherApp:
      "Another app came to the front, so I've stopped guiding you.",
    stoppedIdle: "Nothing happened for 5 minutes, so I've stopped guiding you.",
    stoppedSteps:
      "That was 15 questions, my limit for one guide. To go on, tick “Guide me step by step” and ask again.",
    unavailable: "I can't guide you step by step right now, only this step.",
    minimized: "The window is minimized. Open it and I'll point again.",
    windowClosed: "That window has closed. Press {{next}} and I'll look again.",
    stoppedClosed: "The app has closed, so I've stopped guiding you.",
  },
  main: {
    sections: "Sections",
    tagline:
      "An on-screen teacher. It points and explains; you do the clicking.",
    version: "Version {{version}}",
    quit: "Quit iSensei",
    closeHint:
      "Closing this window keeps iSensei running. Use Quit to stop it.",
    openFolder: "Open folder",
  },
  setup: {
    title: "Before you start",
    hotkey: "To ask about any app, press this keyboard shortcut:",
    ocrOk: "Arabic text reading is installed.",
    ocrMissing:
      "Arabic text reading isn't installed yet, so iSensei can't read Arabic on screen. Installing it needs administrator rights.",
    ocrStep1:
      "Open Windows Settings, go to Language & region, and add Arabic. Keep its optional features turned on.",
    ocrStep2: "Or run this command in PowerShell as administrator:",
    ocrOpen: "Open language settings",
    ocrCopy: "Copy command",
    copied: "Copied.",
    checkAgain: "Check again",
    ocrRestart:
      "After installing, restart iSensei if it still shows as missing.",
    englishMissing:
      "English text reading isn't installed. Add English in Language & region.",
    keysOk: "API keys are saved for the Picker and the Checker.",
    keysNotNeeded:
      "Both models run on this computer, so no API keys are needed.",
    keysMissing:
      "iSensei needs keys for both the Picker and the Checker before it can point. Run setup or add them below.",
    localOnlyBlocks:
      "Local models only is on, but the Picker or the Checker is still a cloud model, so iSensei can't answer. Choose local ones for both.",
    chooseModels: "Choose models",
    notWindows: "Reading other apps works on Windows only in this version.",
    hotkeyTaken:
      "Another program uses {{first}} and {{second}}, so the shortcut doesn't work. Close that program, then restart iSensei.",
  },
  settings: {
    keysTitle: "API keys",
    keysIntro:
      "Keys are kept in Windows Credential Manager on this computer, never in files or logs. You pay the provider directly.",
    keyStored: "Saved",
    keyMissing: "Not set",
    keyPlaceholder: "Paste your key",
    save: "Save",
    remove: "Remove",
    usedBy: "Used by: {{roles}}",
    notUsed: "Not used by any model right now",
    keySaved: "Key saved.",
    keyTesting: "Testing the key…",
    keySavedWorks: "Key saved, and {{provider}} accepted it.",
    keyRemoved: "Key removed.",
    modelsTitle: "Models",
    modelsIntro:
      "iSensei points only when two models from different companies agree. The Picker chooses, the Checker confirms, and the Fallback reads the picture alone when needed.",
    rolePicker: "Picker",
    roleChecker: "Checker",
    roleGrounder: "Fallback",
    provider: "Provider",
    model: "Model",
    effort: "Thinking effort",
    effortDefault: "Default",
    effortLow: "Low",
    effortMedium: "Medium",
    effortHigh: "High",
    effortXhigh: "Very high",
    effortMax: "Maximum",
    onThisComputer: "on this computer",
    test: "Test",
    testing: "Testing…",
    testOk: "Works.",
    localOnly: "Local models only (nothing leaves this computer)",
    modelMissing: "Enter a model name.",
    localOnlyBlocks:
      "The Picker or the Checker is still a cloud model, so iSensei won't be able to answer. For both, choose a provider marked “on this computer”.",
    localOnlyForced: "Turned on by the ISENSEI_LOCAL_ONLY setting.",
    saveModels: "Save models",
    saved: "Saved.",
    unsaved: "You have unsaved changes.",
    file: "Settings file: {{path}}",
    builtIn: "Using the built-in defaults.",
    sidecarDown:
      "iSensei's helper didn't answer, so settings can't load. Choose Quit iSensei, then open it again. If this keeps happening, install iSensei again.",
    theProvider: "The provider",
    errNoKey: "No {{provider}} key is saved yet. Add it under API keys.",
    errAuth:
      "{{provider}} didn't accept this key. It may be mistyped or deleted, or your account or country may not be allowed to use this model. Check it in your {{provider}} account.",
    errNoCredit:
      "Your {{provider}} account has no credit left. Add credit or billing on the {{provider}} website, then test again.",
    errRateLimit:
      "{{provider}} isn't taking more requests right now. Wait a minute, then test again. If it keeps happening, check your account's daily limit on the {{provider}} website.",
    errOverloaded:
      "{{provider}} is busy or having trouble right now. Wait a few minutes, then test again.",
    errLocalDown:
      "{{provider}} isn't running on this computer. Start it, then test again.",
    errTimeout:
      "{{provider}} took too long to answer. Check your internet connection and test again.",
    errUnavailable:
      "Couldn't reach {{provider}}. Check your internet connection, or whether a firewall or VPN blocks it.",
    errConfig: "The model settings need fixing. Check the Models section.",
    errLocalOnly:
      "Local models only is on, so iSensei won't use {{provider}}. Turn it off under Models to use it.",
    errBadRequest:
      "{{provider}} refused the request. Check the model name under Models.",
    errRefused: "{{provider}} declined to answer the test. Test again.",
    errBadResponse:
      "{{provider}} sent back an answer iSensei can't read. Check the model name under Models.",
    errSidecar:
      "iSensei's helper stopped. Try again and it will start by itself. If this keeps happening, install iSensei again.",
    errFailed:
      "Something went wrong. Try again, and restart iSensei if it keeps happening.",
  },
  voice: {
    title: "Voice",
    intro:
      "iSensei can read each answer aloud as it points: the same words you see on screen. The computer's own voice works with no key. For a more natural voice, add an Azure key (optional).",
    enabled: "Read answers aloud",
    engine: "Voice",
    engineAuto:
      "Automatic (Azure if its key is saved, else this computer's voice)",
    engineBuiltin: "This computer's voice (free, works offline)",
    engineAzureNote: "natural, needs a key",
    engineElevenNote: "optional, needs a key",
    usingBuiltin: "Answers will be read with this computer's own voice.",
    usingBuiltinLocal:
      "Local models only is on, so answers are read with this computer's own voice and nothing is sent out.",
    usingCloud:
      "Answers will be read with {{provider}}. The answer text is sent to {{provider}} to make the audio.",
    noArabicVoice:
      "This computer has no Arabic voice yet, so Arabic answers can't be read with it. In Language & region, add Arabic with its speech feature, or add an Azure key below.",
    builtinTitle: "This computer's voice",
    builtinIntro: "Pick a voice for each language, or keep the default.",
    voiceEnglish: "English voice",
    voiceArabic: "Arabic voice",
    systemDefault: "Default",
    azureIntro:
      "Azure's neural voices sound natural in Arabic and English. Its free tier covers 500,000 characters a month (about 2,500 answers); after that you pay Microsoft directly. Enter the region your Speech resource is in.",
    region: "Region",
    recommended: "recommended",
    multilingual: "multilingual",
    otherVoice: "Other voice…",
    otherVoiceHint: "Azure voice name, e.g. en-US-BrianNeural",
    regionHint: "For example: uaenorth",
    regionMissing:
      "Enter the region of your Azure Speech resource first, for example uaenorth. It's on the resource's Keys and Endpoint page.",
    regionInvalid:
      "That doesn't look like an Azure region. Copy it from the resource's Keys and Endpoint page, for example uaenorth or westeurope.",
    nameMissing: "Type an Azure voice name, or pick one from the list.",
    elevenIntro:
      "ElevenLabs voices are optional. Paste a voice ID for each language from its voice library; its multilingual model reads Arabic and English. Until you add an Arabic voice, Arabic answers use this computer's voice. You pay ElevenLabs directly.",
    voiceIdEnglish: "English voice ID",
    voiceIdArabic: "Arabic voice ID",
    pasteVoiceId: "Paste a voice ID",
    arabicIdMissing: "Add an Arabic voice ID first.",
    azureGet:
      "In the Azure portal, create a Speech resource, then copy Key 1 and its region from Keys and Endpoint.",
    elevenGet: "In ElevenLabs, create an API key with text to speech allowed.",
    testEnglish: "Test English",
    testArabic: "Test Arabic",
    save: "Save voice settings",
    speaking: "Speaking…",
    played: "You should hear {{provider}} now.",
    playedBuiltin: "You should hear this computer's voice now.",
    theComputer: "This computer",
    sample: "Hello! Click the Bold button, then type 25 in the first cell.",
    errNoVoice:
      "This computer has no voice for that language. Add the language with its speech feature in Language & region, or use Azure.",
    errNotSupported: "Reading aloud isn't supported on this system yet.",
    errConfig:
      "The voice settings need fixing. Check the region and voice names.",
    errBadRequest:
      "{{provider}} refused the request. Check the region and the voice names.",
    errLocalOnly:
      "Local models only is on, so iSensei won't send answers to {{provider}}. Turn it off under Models to use it.",
    errUnavailable:
      "Couldn't reach {{provider}}. Check your internet connection. If you use Azure, also check the region's spelling.",
    errAuth:
      "{{provider}} didn't accept this key. Copy it again. If you use Azure, the region must be the one the key belongs to.",
  },
  wizard: {
    title: "Setup",
    stepOf: "Step {{n, n}} of {{total, n}}",
    introTitle: "Welcome to iSensei",
    intro1:
      "iSensei looks at the app you're using and points at the button you need. You do the clicking.",
    intro2:
      "Before it points, it asks two AI models from different companies and points only when they agree. So you need an API key from each company. A key works like a password that lets iSensei use your account.",
    intro3:
      "You pay the companies directly. A question usually costs about 4 US cents. Your keys stay in Windows Credential Manager on this computer.",
    start: "Start",
    later: "Set up later",
    useLocal: "Use local models instead",
    keyTitle: "Add your {{provider}} key",
    forPicker: "this model chooses which control to point at.",
    forChecker:
      "this model checks that choice. iSensei points only when both agree.",
    get1: "Sign in to {{provider}}, or create an account.",
    openPage: "Open the {{provider}} key page",
    get2: "Create a new API key and copy it.",
    get3: "Paste it here, then press Save and test.",
    keyLabel: "{{provider}} API key",
    saveTest: "Save and test",
    testing: "Testing…",
    testAgain: "Test again",
    works: "It works. {{provider}} accepted the key.",
    savedEarlier: "Your {{provider}} key is already saved.",
    keyEmpty: "Paste the key first.",
    keySpaces: "The key has spaces in it. Copy it again in one piece.",
    keyCharacters:
      "The key has characters that don't belong in it. Copy it again with the website's copy button.",
    keyShort: "That's too short to be an API key. Copy the whole key.",
    keyOtherProvider:
      "This looks like a {{owner}} key. Paste your {{provider}} key here.",
    back: "Back",
    next: "Next",
    skip: "Skip for now",
    doneTitle: "You're ready",
    doneTitleNot: "Almost ready",
    doneReady: "Both models are set up and answered a test just now.",
    doneChecking: "Testing both models…",
    doneFix:
      "iSensei won't point until both models answer. Go back to fix the key, or fix it later under API keys.",
    doneFixLocal:
      "iSensei won't point until both models answer. Fix this, then test again.",
    keptOld:
      "{{provider}} didn't accept this key, so your saved key was kept. Copy the key again from your {{provider}} account.",
    doneMissing:
      "Still missing: {{providers}}. iSensei needs these keys before it can point. You can add them any time under API keys below.",
    doneHow:
      "Click the app you want help with, press this keyboard shortcut, and type your question:",
    doneOcr:
      "Arabic text reading isn't installed yet. See Before you start below to add it.",
    doneVoice:
      "iSensei also reads each answer aloud with this computer's voice. For a more natural voice, add an Azure key under Voice. It's optional.",
    doneVoiceNoArabic:
      "English answers are also read aloud with this computer's voice. Arabic answers can't be read aloud yet: this computer has no Arabic voice. Add Arabic with its speech feature in Language & region, or add an Azure key under Voice.",
    finish: "Finish",
    runAgain: "Run setup again",
  },
  lessons: {
    title: "Recorded lessons",
    preview: "Preview",
    previewNote:
      "Lessons are a preview. iSensei points from a lesson only when both models agree on the step. In our tests it never pointed at the wrong control, but it often said it wasn't sure instead, most of all when the lesson was recorded with the app in another language. Record lessons with the app in the language you use it in.",
    intro:
      "Do a task once while iSensei watches, and it answers from that lesson first. It saves which controls you used, with a small picture of each, never what you type on the keyboard. A picture can show text that is already on the screen.",
    titleLabel: "Lesson title",
    titlePlaceholder: "What it teaches, e.g. Freeze the top row",
    record: "Record",
    waiting:
      "First click once on an empty spot in the app you want to record. That click only picks the app and is not a step. Then do the steps.",
    recording_one: "Recording: {{count, n}} step so far.",
    recording_other: "Recording: {{count, n}} steps so far.",
    skipped_one: "{{count, n}} click couldn't be recorded.",
    skipped_other: "{{count, n}} clicks couldn't be recorded.",
    stopSave: "Stop and save",
    saving: "Saving…",
    cancel: "Cancel",
    saved_one:
      "Saved with {{count, n}} step in {{folder}}. Edit lesson.toml there to change the wording.",
    saved_other:
      "Saved with {{count, n}} steps in {{folder}}. Edit lesson.toml there to change the wording.",
    nothing: "Nothing was recorded, so no lesson was saved.",
    none: "No lessons yet.",
    steps_one: "{{count, n}} step",
    steps_other: "{{count, n}} steps",
    broken_one:
      "{{count, n}} lesson file couldn't be loaded. Check its lesson.toml.",
    broken_other:
      "{{count, n}} lesson files couldn't be loaded. Check their lesson.toml.",
    folder: "Lessons folder: {{folder}}",
    notSupported: "Recording works on Windows only in this version.",
    already: "A recording is already running.",
    needTitle: "Give the lesson a title first.",
    failed: "Recording couldn't start or save. Try again.",
  },
  docs: {
    title: "Company docs",
    preview: "Preview",
    previewNote:
      "Company docs are a preview. iSensei answers from a page only when both models agree on the passage and on the control. In our tests it was usually right and rarely wrong, but not yet often enough to drop the preview label. Keep each page up to date, with one task per section.",
    intro:
      "Put your team's how-to pages here (Markdown, text or HTML). iSensei searches them on this computer and sends only the few passages that fit a question to your models.",
    none: "No pages yet.",
    passages_one: "{{count, n}} part",
    passages_other: "{{count, n}} parts",
    broken_one: "{{count, n}} page couldn't be read.",
    broken_other: "{{count, n}} pages couldn't be read.",
    folder: "Docs folder: {{folder}}",
  },
};

/** The shape every language must match. */
export type Strings = typeof en;
