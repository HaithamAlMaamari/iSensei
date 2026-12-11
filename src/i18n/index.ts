// i18n for every window: i18next setup, the chosen language, page direction.
// All windows share one origin, so the choice is kept in localStorage and a
// change in one window reaches the others through the `storage` event.

import i18next from "i18next";
import { initReactI18next, useTranslation } from "react-i18next";
import { useCallback } from "react";
import { LANGUAGES, directionOf, type Language } from "../lib/app";
import { ar } from "./locales/ar";
import { en } from "./locales/en";

export { textDirection } from "./direction";

export const STORAGE_KEY = "isensei.language";

/**
 * Locale used for numbers. Arabic uses Arabic-Indic digits (٠١٢٣) as in Gulf
 * Arabic UIs; switch to "ar" for Western digits.
 */
export const NUMBER_LOCALE: Record<Language, string> = {
  en: "en",
  ar: "ar-u-nu-arab",
};

export function isLanguage(v: unknown): v is Language {
  return typeof v === "string" && (LANGUAGES as readonly string[]).includes(v);
}

/** First Arabic or English entry in the OS language list; English otherwise. */
export function detectLanguage(preferred: readonly string[]): Language {
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0];
    if (isLanguage(base)) return base;
  }
  return "en";
}

function storedLanguage(): Language | null {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    return isLanguage(v) ? v : null;
  } catch {
    return null;
  }
}

export function formatNumber(n: number, lang: Language): string {
  return new Intl.NumberFormat(NUMBER_LOCALE[lang]).format(n);
}

/** Set `lang` and `dir` on <html> so CSS logical properties flip. */
function applyToDocument(lang: Language): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = lang;
  document.documentElement.dir = directionOf(lang);
}

export const i18n = i18next.createInstance();

let started = false;

/** Call once per window, before rendering. Safe to call again. */
export function initI18n(lang?: Language): typeof i18n {
  if (started) return i18n;
  started = true;
  const initial =
    lang ??
    storedLanguage() ??
    detectLanguage(typeof navigator === "undefined" ? [] : navigator.languages);
  void i18n.use(initReactI18next).init({
    resources: { en: { translation: en }, ar: { translation: ar } },
    lng: initial,
    fallbackLng: "en",
    supportedLngs: [...LANGUAGES],
    interpolation: { escapeValue: false }, // React escapes already.
    initAsync: false, // Resources are bundled, so start synchronously.
  });
  // `{{count, n}}` formats a number with the language's digits.
  i18n.services.formatter?.add("n", (value, lng) =>
    isLanguage(lng) ? formatNumber(Number(value), lng) : String(value),
  );
  applyToDocument(initial);
  i18n.on("languageChanged", (l) => isLanguage(l) && applyToDocument(l));
  if (typeof window !== "undefined") {
    window.addEventListener("storage", (e) => {
      if (e.key === STORAGE_KEY && isLanguage(e.newValue)) {
        void i18n.changeLanguage(e.newValue);
      }
    });
  }
  return i18n;
}

/** Change the language in this window and, through localStorage, in all others. */
export function setLanguage(lang: Language): void {
  try {
    localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // Storage can be off; this window still switches.
  }
  void i18n.changeLanguage(lang);
}

export function currentLanguage(): Language {
  const l = i18n.resolvedLanguage ?? i18n.language;
  return isLanguage(l) ? l : "en";
}

/** `t`, the current language and its direction, re-rendering on change. */
export function useLanguage() {
  const { t, i18n: inst } = useTranslation();
  const lang: Language = isLanguage(inst.resolvedLanguage)
    ? inst.resolvedLanguage
    : "en";
  const change = useCallback((l: Language) => setLanguage(l), []);
  return { t, lang, dir: directionOf(lang), setLanguage: change };
}
