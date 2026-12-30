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

const ARABIC_LETTERS = /(?=\p{L})\p{Script=Arabic}/gu;
const LATIN_LETTERS = /\p{Script=Latin}/gu;

/**
 * `dir` for a model's words in the language they were asked for in. `auto` alone turns
 * an Arabic answer around when it starts with an English name. It still decides when the
 * language isn't known, or the words are clearly in the other one.
 */
export function answerDirection(
  text: string,
  lang: string | null,
): "ltr" | "rtl" | "auto" {
  const arabic = text.match(ARABIC_LETTERS)?.length ?? 0;
  const latin = text.match(LATIN_LETTERS)?.length ?? 0;
  if (lang === "ar" && arabic > 0) return "rtl";
  if (lang === "en" && latin > 0 && latin >= arabic) return "ltr";
  return "auto";
}

/** A name quoted from the screen. */
const QUOTED = '«[^»]*»|“[^”]*”|"[^"\\n]*"';

const ARABIC_DIGITS = new RegExp(`${QUOTED}|[٠-٩۰-۹]|[٫٬](?=[٠-٩۰-۹])`, "g");

/** What is between a formula's brackets, up to four deep: spaces too, but no Arabic
 * outside quotes, so a bracket that is never closed doesn't swallow the sentence. */
const nested = (inner: string) =>
  `\\((?:"[^"]*"|[^()"«»\\u0600-\\u06FF\\u2066-\\u2069]${inner})*\\)`;
const BRACKETS = nested(`|${nested(`|${nested(`|${nested("")}`)}`)}`);

const PIECE = `${BRACKETS}|"[^"]*"|[^\\s)"«»“”\\u0600-\\u06FF\\u2066-\\u2069]`;

/** The spaces around an operator, as in `=A1 - B1`: the formula goes on after them. */
const OPERATOR = "[+\\-−*/^&<>=×÷]";
const OPERAND = `[+\\-−]?[A-Za-z0-9($"]`;
const SPACES = `\\s+(?=${OPERATOR}{1,2}\\s*${OPERAND})|(?<=${OPERATOR})\\s+(?=${OPERAND})`;

/** A formula or a signed number, and names in quotes. */
const LTR_OR_QUOTED = new RegExp(
  `(?<=^|[\\s(])(?:=(?=[+\\-−]?[A-Za-z0-9($"])(?:${PIECE}|${SPACES})*|[+\\-−](?=[A-Za-z0-9($"])(?:${PIECE})*)|${QUOTED}`,
  "g",
);

/**
 * A model's words as shown on screen. Only for display: never spoken, never sent back.
 * Digits are always 1 2 3, and Unicode isolates keep `=SUM(A1:A5)`, `-5` and
 * «Save As...» in their own order inside an Arabic sentence. What stands in quotes is a
 * name on the person's screen, so its characters are left as they are.
 */
export function displayText(text: string): string {
  return text
    .replace(ARABIC_DIGITS, (m) => {
      if (m.length > 1) return m;
      if (m === "٫") return ".";
      if (m === "٬") return ",";
      return String(m.charCodeAt(0) & 0xf);
    })
    .replace(LTR_OR_QUOTED, (m) => {
      if (/^[«“"]/.test(m)) {
        const name = m.slice(1, -1);
        return !name || /^[\u2066-\u2068]/.test(name)
          ? m
          : `${m[0]}\u2068${name}\u2069${m.at(-1)}`;
      }
      const end = m.search(/[.,;:!?…]*$/);
      return `\u2066${m.slice(0, end)}\u2069${m.slice(end)}`;
    });
}
