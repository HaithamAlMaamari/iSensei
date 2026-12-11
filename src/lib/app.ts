/** Product name, used in window titles and the about box. */
export const APP_NAME = "iSensei";

/** Languages that are first-class from v0.1. Arabic is right-to-left. */
export const LANGUAGES = ["en", "ar"] as const;
export type Language = (typeof LANGUAGES)[number];

export function directionOf(lang: Language): "ltr" | "rtl" {
  return lang === "ar" ? "rtl" : "ltr";
}
