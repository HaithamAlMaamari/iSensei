// Direction of text we did not write (model answers, app labels).

const RTL =
  /[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}]/u;
const LETTER = /\p{L}/u;

/**
 * Direction of the first strong letter, like `dir="auto"` does. Returns
 * `fallback` when the text has no letters (digits, punctuation, empty).
 */
export function textDirection(
  text: string,
  fallback: "ltr" | "rtl" = "ltr",
): "ltr" | "rtl" {
  for (const ch of text) {
    if (RTL.test(ch)) return "rtl";
    if (LETTER.test(ch)) return "ltr";
  }
  return fallback;
}
