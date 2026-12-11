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
  },
  main: {
    tagline:
      "An on-screen teacher. It points and explains; you do the clicking.",
    skeleton: "Early build. Settings arrive in a later version.",
  },
};

/** The shape every language must match. */
export type Strings = typeof en;
