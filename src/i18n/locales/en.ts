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
    sourceDocs: "From your company's docs",
    sourceGuess: "Best guess, not from a lesson or docs",
    notSure: "I'm not sure which control that is, so I won't point.",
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
    moved:
      "The window changed while I was looking, so I won't point. Ask again.",
    notInFront:
      "You switched to another window, so I won't point. Go back to it and ask again.",
    noWindow: "Click the app you want help with, then ask again.",
    minimized: "That window is minimized. Open it, then ask again.",
    privateWindow:
      "This window looks private (passwords or private browsing), so I won't read it.",
    unreadable: "I couldn't read this window. Try again, or try another app.",
    noKey: "Add an API key for the model first, then ask again.",
    badKey: "The model didn't accept your API key. Check it, then ask again.",
    rateLimit: "The model is busy right now. Wait a moment and ask again.",
    timeout: "The model took too long to answer. Ask again.",
    unreachable: "I couldn't reach the model. Check your internet connection.",
    refused: "The model declined to answer. Try asking another way.",
    configError: "The model settings need fixing (see models.toml).",
    localOnly: "Local-only mode is on, so I won't send this to a cloud model.",
    sidecarDown: "iSensei's helper isn't running. Restart iSensei.",
    notSupported: "Reading windows isn't supported on this system yet.",
    failed: "Something went wrong. Ask again.",
    oneModel: "Checked by one model only.",
    keyMissingNote: "One model has no API key, so only one model checked this.",
    lessSure: "Less sure: I found it from the picture only.",
    disabled: "This control is greyed out right now.",
  },
  main: {
    tagline:
      "An on-screen teacher. It points and explains; you do the clicking.",
    skeleton: "Early build. Settings arrive in a later version.",
  },
};

/** The shape every language must match. */
export type Strings = typeof en;
