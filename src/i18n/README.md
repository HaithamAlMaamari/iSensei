# i18n

Arabic and English strings, the bundled Arabic font and right-to-left helpers. Owned by WP6.

- `locales/en.ts`, `locales/ar.ts`: every UI string. Write Arabic as a modern Arabic app would say it, not a word-for-word translation. Add a key to both; `i18n.test.ts` fails if Arabic is missing one, a placeholder differs, or an Arabic plural lacks any of its six forms (`_zero`, `_one`, `_two`, `_few`, `_many`, `_other`).
- `index.ts`: `initI18n()` once per window, then `useLanguage()` in components for `t`, `lang`, `dir` and `setLanguage`. The choice is saved in localStorage and reaches every open window. First run follows the Windows language list (Arabic if listed, else English).
- Numbers: `{{count, n}}` in a string formats with the language's digits. Both languages use Western digits (1, 2, 3), set in `NUMBER_LOCALE`.
- `fonts.ts`: IBM Plex Sans Arabic for Arabic letters and IBM Plex Sans for Latin (both SIL OFL 1.1, bundled). Anything else falls through to Segoe UI. Use `var(--isensei-font)`.
- `bubble.ts`, `bubble.css`: the explanation bubble opens on the reading side of its text (right for English, left for Arabic) and flips near monitor edges. The pointer and all screen coordinates never mirror.
- `direction.ts`: `textDirection()` for text we did not write. `answerDirection()` and `displayText()` for a model's words on screen: they keep formulas, negative numbers and quoted names in order, and digits Western.

Rules (checked in `i18n.test.ts`): CSS logical properties only (`margin-inline-start`, not `margin-left`); a physical side is allowed only for screen positions, marked `/* screen */`. `dir={answerDirection(…)}` on any text the model writes, and `dir="auto"` on other text we did not write. No `letter-spacing` (it breaks Arabic joins). Keyboard key names stay in Latin letters inside `<kbd dir="ltr">`.
