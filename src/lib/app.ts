/** Product name, used in window titles and the about box. */
export const APP_NAME = "iSensei";

/** Languages that are first-class from v0.1. Arabic is right-to-left. */
export const LANGUAGES = ["en", "ar"] as const;
export type Language = (typeof LANGUAGES)[number];

export function directionOf(lang: Language): "ltr" | "rtl" {
  return lang === "ar" ? "rtl" : "ltr";
}

/** The shortcut that opens the question box, from the Rust core. */
export interface QuestionShortcut {
  /** `null` when other programs use both. */
  name: string | null;
  tried: [string, string];
}

/** Fields to type in keep the right-click menu, for copy and paste. */
const HAS_MENU = 'input:not([type="checkbox"]), textarea';

/** Elsewhere that menu is the browser's own, and its Reload loses what is on the page. */
export function hideBrowserMenu() {
  window.addEventListener("contextmenu", (e) => {
    if (!(e.target as Element).closest(HAS_MENU)) e.preventDefault();
  });
}
