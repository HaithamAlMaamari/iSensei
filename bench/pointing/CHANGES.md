# Answer key changes

Changes to targets and items after they were checked against real captures. Item
ids never change; only what an item accepts does. Results are scored against the
key as it is now, so older results can be re-scored with `isensei-bench report`.

## 2026-12-30: two Arabic Calc screens saved again

No change to the key and no model calls. `calc/delete_sheet.ar` was saved on 11 December,
before positions in Arabic LibreOffice windows were turned round, so its boxes lay on the
wrong buttons. It and `calc/sheet_dialog.ar` are saved again on the same LibreOffice, with
the main window read first as the app does. Both read as turned, and the boxes lie on the
buttons in the picture. The Delete Sheet answers in Arabic from before this day were given
on the faulty screen and don't count.

## 2026-12-30: two stricter rules for 0.1.6, checked on saved answers

No new model calls and no change to the key. Both rules only turn a point into "not
sure"; what the models are asked is the same, so the saved answers of the 0.1.5 test show
what the rules do. That test had 15 wrong points, 8 on ordinary questions and 7 in guides.

| Rule                                                                       | Wrong points stopped | Right points lost |
| -------------------------------------------------------------------------- | -------------------: | ----------------: |
| A picker that first found no box must be highly confident of the checker's |                    4 |                 2 |
| The words must not name another control of the same kind beside it         |                    1 |                 0 |

In all saved runs since 11 December together, the first rule stops the points of 7
questions that were wrong and 8 that were right, so such a point is wrong about half the
time. With high confidence, giving way to the checker was never wrong. The second rule is
for `writer.page.en.006`, "Add a header": both models wrote Header and gave Footer's number.
The rules were written after seeing these answers, so expect less on new questions.

## 2026-12-16: Calc result under the current rules

The Calc runs of 2026-12-11 replayed through the current decision rules, no new
model calls: `calc-{en,ar}-full2` (209 questions per language) and the later run of
the 4 Delete Sheet questions per language, whose screens were added after full2. 3
answers changed, all from a point to "not sure": `calc.sort.en.008` was pointed on
the picker alone when the checker was unavailable (PR 43), and
`calc.fc_alignment.ar.005` and `.007` pick Horizontal or Indent, whose boxes the
Arabic Alignment tab reports on top of each other (PR 44). The Delete Sheet answers
did not change. Scored with the current key:

| Questions in | Cases | Right       | Wrong    | Not sure |
| ------------ | ----: | ----------- | -------- | -------: |
| English      |   213 | 96.2% (205) | 0        |     3.8% |
| Arabic       |   213 | 93.0% (198) | 0.5% (1) |     6.6% |

## 2026-12-16: result on Paint, Calculator, Settings and Writer

After the review below, 107 cases were asked again on the current version
(prompt caching, PRs 43 and 44): the 84 fresh questions, the 6 reworded ones and the
17 Arabic Writer cases the checker never saw (Gemini was out of credit). All other
answers are the first run's recorded replies, replayed through the current decision
rules (`--pointer replay`). Where a case ran twice, the newer answer counts. The
result was re-scored independently from the result files before publishing.

| Questions in | Cases | Right       | Wrong    | Not sure |
| ------------ | ----: | ----------- | -------- | -------: |
| English      |   351 | 97.2% (341) | 0.6% (2) |     2.3% |
| Arabic       |   351 | 95.4% (335) | 1.1% (4) |     3.4% |

The fresh questions alone (keyed before any run of them): English 95.2% right, 1
wrong in 42; Arabic 97.6% right, 1 wrong in 42. 42 cases are too few to test the 2%
bar on their own.

### Caveats

- 309 of the 351 questions per language were scored with a key corrected after
  their first run (below). The fresh questions are the check that the key was not
  fitted to the answers, but they are easier than the main set (fewer "none" and
  first-step questions).
- 595 of the 702 answers were recorded with the earlier prompt layout. Prompt
  caching moved the box list before the question with the same wording; of the 17
  old questions asked again, the picker chose the same box in 16.
- Arabic questions on Paint, Calculator and Settings were asked on English Windows.
  Writer was tested with Arabic questions on the Arabic interface.
- "Under 2% wrong" is the measured rate. With 351 cases the 95% upper bound is 2.1%
  for English and 2.9% for Arabic.
- One PC, one run, one screen size and theme.

### Wrong points

| Item                                                 | Pointed at      | Expected            |
| ---------------------------------------------------- | --------------- | ------------------- |
| `calculator.length.{en,ar}.009` monthly loan payment | Open Navigation | none (no loan mode) |
| `paint.main.ar.013` upside down                      | Flip            | Rotate              |
| `paint.resize.ar.014` black and white                | File            | none                |
| `settings.colors.ar.013` black and white             | Accessibility   | none                |
| `settings.sound.en.007` record my screen             | Gaming          | none                |

Known issue: asked for something an app can't do, iSensei sometimes points at the
app's main menu ("look in here") instead of saying it isn't on this screen.

## 2026-12-16: review of the first run on Paint, Calculator, Settings and Writer

First run: 309 questions per language. 26 wrong points. Each was checked against
its screen. 21 looked like errors in the key, 2 came from Arabic questions that can be
read two ways, and 3 are real wrong points that stay wrong. A second, independent
check of this review rejected 3 of the 21 key changes; they are undone or reworded
below.

### Key changes

| Item                                                            | Change                                                 | Why                                                                                   |
| --------------------------------------------------------------- | ------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| `paint.main.{en,ar}.015` save                                   | Also `save_btn` (Save, title bar)                      | Paint now has a Save button next to the menus. One step, same result.                 |
| `calculator.main.{en,ar}.010` 15 percent                        | Also `multiply`; kind `first_step`                     | In Calculator, 15% of a number is "× 15 %": Multiply by is the first press.           |
| `settings.language.{en,ar}.004`, `.010` date format, week start | Also `lang_format_more` (the row's Show more settings) | That arrow opens Change formats, where both are set.                                  |
| `settings.language.{en,ar}.001` Windows in Arabic               | Also `lang_add`; kind `first_step`                     | Arabic is not installed on this PC, so the display language list cannot offer it yet. |
| `settings.colors.{en,ar}.010`, `.011` wallpaper, theme          | Also `breadcrumb_personalization`                      | The page heading's Personalisation link is a second one-step route.                   |
| `writer.font_effects.{en,ar}.011` underline words only          | Also `fe_underline`; kind `first_step`                 | Individual words is greyed out until an underline is chosen.                          |
| `writer.paragraph.{en,ar}.013` undo changes in this window      | Also `pa_cancel`                                       | Cancel also throws away the dialog's changes.                                         |
| `snd_troubleshoot`                                              | Also the Hyperlink inside the row                      | The link and its row are one control to a person.                                     |
| `snd_input`                                                     | Also each input device row's button                    | Same as the radio button in that row.                                                 |
| `lang_copy_welcome`, `lang_copy_newuser`                        | Match by automation id only                            | Both Copy buttons on the page share the name.                                         |

### Reworded (old results left out)

| Item                                | Now                                                | Why                                                                                                     |
| ----------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `paint.main.ar.021`                 | قرّب على الصورة عشان أشوف التفاصيل                  | "كبّر عرض اللوحة" also reads as "make the canvas wider".                                                 |
| `writer.font_effects.ar.013`        | حط لون تمييز ورا الكتابة                           | "ظلّل" also reads as "give it a shadow".                                                                 |
| `calculator.scientific.{en,ar}.015` | Which key goes between the 3 and the 8 in 3 × 10^8 | 1250 is already on the display, so "type 3 × 10^8" first needs Clear; pressing 3 or Exp alone is wrong. |
| `settings.sound_more.{en,ar}.008`   | Take a photo of me with the webcam (none)          | "Turn on my webcam" can mean the camera app or the Cameras page in Settings.                            |

### Undone

- `settings.sound.{en,ar}.007` record my screen is "none" again. Gaming > Captures only shows where recordings are saved; Settings cannot start one.

### Still wrong (not changed)

- `paint.main.ar.013` upside down -> Flip. Flip vertical mirrors the picture; rotate 180 is what was asked.
- `paint.resize.ar.014`, `settings.colors.ar.013` black and white: pointed although nothing on screen does it.
- `writer.page.ar.004` left margin: the right box was picked, but the pointer would land on Page layout (see Known limits), so it counts as wrong.

### Fresh confirmation questions

42 new questions per language (ids after the existing ones in each file), written
and keyed against the captures before any run, to check the fixed key is not
flattering. Not run yet.

### Known limits

- In the Arabic Page dialog, LibreOffice reports the Left, Right and Gutter margin boxes about 295 px away from where it draws them. The bench scores the control picked, not where the pointer lands, so this does not show in scores.
- Paint's text toolbar is a separate pop-up window: its buttons are read, but they are not in the window image.

## 2026-12-11: review of the first scored run (LibreOffice Calc 26.8)

The first run (75 questions per language) had 5 wrong points. All 5 were errors in
the key, not in the pointing. The rest of the key was then checked against the
captures from PR 23 for the same kinds of error.

### The 5 wrong points

| Item                                     | Change                                                                                                                   | Why                                                                                                                                                                                                |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `calc.sort.{en,ar}.006` headers          | `so_tab_options` -> new `so_headers` (Range contains column labels)                                                      | In 26.8 the box is on the Sort Criteria page, under Sort Options. The Options tab no longer has it.                                                                                                |
| `calc.sort.{en,ar}.007` left to right    | `so_tab_options` -> new `so_left_right` (Left to right (sort columns))                                                   | Same move: Direction is on the Sort Criteria page in 26.8. Untranslated in the Arabic UI.                                                                                                          |
| `calc.fc_alignment.{en,ar}.012` hyphen   | `fca_hyphen` -> `fca_wrap`, `fca_hyphen`; kind `first_step`                                                              | Hyphenation is greyed out until Wrap text automatically is on, so wrap is the right first step. The hyphenation box stays accepted because the accessibility tree reports it as enabled.           |
| `calc.fc_borders.{en,ar}.011` shadow     | `fcb_shadow` now accepts only the two downward positions (Cast Shadow to Bottom Right / Left; الظل أسفل اليمين / اليسار) | The Arabic names accepted only "No Shadow" (بلا ظل), the opposite of the question. "A shadow under the cells" means a downward cast shadow; top positions and No Shadow are now wrong in both UIs. |
| `calc.main.{en,ar}.102` sidebar settings | `sb_settings` also accepts the unnamed menu button in the Properties deck                                                | 26.8 gives that button no accessible name, so the item could not be scored at all.                                                                                                                 |

### Same kinds of error found elsewhere

| Target or item                         | Change                                                                                       | Why                                                                                                                        |
| -------------------------------------- | -------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `so_key1`, `so_key2`                   | Edit/ComboBox named Column (عمود) inside the Sort Key 1 / Sort Key 2 group                   | The old names ("Sort Key 1") belong to the group's label text, not the box.                                                |
| `so_asc`, `so_desc`                    | Only inside Sort Key 1                                                                       | Each key has its own Ascending and Descending; "biggest first" means the first key.                                        |
| `fcb_presets`                          | Split into `fcb_box` (Outer Border presets) and `fcb_no_borders` (No Borders, Remove border) | One target accepted both "box around" and "no borders", so pointing at No Borders for "put a box around" scored right.     |
| `fcb_color`                            | The line colour picker (shows "Black" / "أسود") inside Line                                  | The picker is named after the current colour; the old names matched only its label.                                        |
| `sb_close`                             | Dropped bare "Close" / "إغلاق" / "أغلق"                                                      | They matched the window's own close button, which closes Calc, not the sidebar deck.                                       |
| `sbp_grow`, `sbp_shrink`               | Increase / Decrease (زِد / قلل) in the Character panel only                                   | 26.8 names them just Increase / Decrease; the Alignment panel has another pair for indent.                                 |
| `sbp_more_number`                      | More Options in the Number Format panel only                                                 | Every panel has a More Options button; only this one opens number formats. The panel header itself does not open anything. |
| `sbp_cell_border`                      | Arabic UI also accepts "Borders"                                                             | The sidebar border button is untranslated in the Arabic UI.                                                                |
| `name_box`                             | The unnamed box in the Formula Tool Bar                                                      | 26.8 gives the Name Box no accessible name.                                                                                |
| `calc.fc_alignment.{en,ar}.007` indent | `fca_indent` -> `fca_horizontal`, `fca_indent`; kind `first_step`                            | Indent is greyed out until a horizontal alignment is set.                                                                  |
| `calc.main.{en,ar}.024` dotted borders | Also accepts `borders`                                                                       | Border Style is greyed out until the cells have borders.                                                                   |
| `calc.main.{en,ar}.078` delete rows    | Also accepts new `row_menu` (Row button, Standard toolbar)                                   | The Row button holds Delete Rows; it is the shortest path.                                                                 |
| `paint.main.{en,ar}.008` rectangle     | `shapes` -> new `shape_rect` (Rectangle in the Shapes gallery)                               | `shapes` matched Shape outline and Shape fill, which do not draw a rectangle.                                              |
| `paint` `layers`                       | The button inside the Layers group, any name                                                 | Its accessible name comes through garbled.                                                                                 |
| `paint` `size`                         | Also the Size slider                                                                         | The toolbar Size button is greyed out with no shape selected; the slider sets brush size.                                  |

### Matcher changes

- `"*"` matches any name, `""` matches only an unnamed control. Both are meant
  for use with a container or section, never alone.
- Text read by OCR counts only for a control with no name of its own. OCR
  sometimes attaches a neighbour's words to a named button (Find All read as
  Replace All).
- New `section_en` / `section_ar`: the control must sit under that panel header,
  for panels the accessibility tree does not group (sidebar Character, Number
  Format).

### Known limits, not changed

- The input line, the Justified toolbar button and the zoom slider are not
  exposed as candidates on these captures. Items that name them also accept
  another route, so they still score.
- The accessibility tree reports some greyed controls as enabled (Hyphenation,
  Merge cells). The key does not rely on the enabled flag.

## 2026-12-11: questions with two right readings

The Arabic rerun pointed at New for "كيف أفتح جدول بيانات ثاني؟". In everyday Gulf
Arabic "افتح ... ثاني" often means start a new one, so the question had two right
answers. Rather than accept both, these questions were reworded so each has one
right answer. Ids stay; results recorded with the old wording are scored with the
key they were recorded with.

| Item                     | Old question                                    | New question                                                                | Why                                   |
| ------------------------ | ----------------------------------------------- | --------------------------------------------------------------------------- | ------------------------------------- |
| `calc.main.ar.034`       | كيف أفتح جدول بيانات ثاني؟                      | كيف أفتح ملف جدول بيانات محفوظ عندي من قبل؟                                 | Open an existing file, or create one  |
| `calc.main.en.034`       | How do I open another spreadsheet?              | How do I open a spreadsheet I saved earlier?                                | Same ambiguity in English             |
| `calc.main.ar.007`       | الكتابة صغيرة جدًا، كيف أكبّرها؟                  | حجم الخط في هذه الخلايا صغير، كيف أكبّره؟                                    | Font size, or zoom the view           |
| `calc.main.en.007`       | The text is too small, how do I make it bigger? | The font in these cells is too small, how do I make it bigger?              | Same                                  |
| `calc.main.ar.070`       | كبّر العرض، كل شي صغير                           | كبّر الزوم، كل شي يبان صغير على الشاشة                                       | العرض also means width (column width) |
| `paint.main.{en,ar}.012` | Make the image smaller / صغّر الصورة             | Make the picture itself smaller, not just the view / صغّر أبعاد الصورة نفسها | Resize the image, or zoom out         |

Checked all other Arabic questions for the same kind of double reading (open vs
new, view vs content, width vs view); none found.

## 2026-12-11: rules for greyed controls, settings already in place, and twin controls

Three rules for what a good teacher points at, applied across the whole key in
both languages.

**1. The asked control is greyed out.** If another control on the screen must be
set first, that control is right, and so is the greyed one (the accessibility tree
sometimes reports greyed controls as enabled, and pointing at it with "first do X"
still teaches). If what is missing is not a control but the situation (one cell
selected for "merge", nothing to undo, nothing in memory), the greyed control stays
the answer: the teacher points at it and says what to do first. A refusal is never
wrong.

| Item                                                                                           | Greyed control | Now accepts                                | Change                                                 |
| ---------------------------------------------------------------------------------------------- | -------------- | ------------------------------------------ | ------------------------------------------------------ |
| `calc.fc_alignment.*.012` hyphenation                                                          | Hyphenation    | Wrap text automatically, Hyphenation       | none (done above); Shrink to fit stays wrong           |
| `calc.fc_alignment.*.007` indent                                                               | Indent         | Horizontal, Indent                         | none (done above)                                      |
| `calc.main.*.024` dotted borders                                                               | Border Style   | Borders, Border Style, Format menu         | none (done above)                                      |
| `calc.fc_numbers.*.013` two decimals                                                           | Decimal places | new `fcn_two_decimals`, Decimal places     | added: a format with two decimals (-1234.57 and so on) |
| `calc.sidebar_props.*.012`, `main.*.016` merge                                                 | Merge cells    | Merge cells (sidebar and toolbar)          | none: the fix is selecting cells, not a control        |
| `calc.main.*.040/041`, `paint.main.*.014/019` undo/redo, `calculator.main.*.023` memory recall | Undo, Redo, MR | the greyed control (and Edit menu in Calc) | none                                                   |
| `paint.main.*.011` crop                                                                        | Crop           | Select, Crop                               | none                                                   |

**2. The asked setting is already in place.** The capture of the Sort dialog
already has Ascending and "Range contains column labels" ticked. Pointing at the
setting (to show it is set) or at OK (to carry out the sort) are both right;
anything else is wrong.

| Item                        | Change                                 |
| --------------------------- | -------------------------------------- |
| `calc.sort.*.004` ascending | `so_asc` -> `so_asc`, `dlg_ok`         |
| `calc.sort.*.006` headers   | `so_headers` -> `so_headers`, `dlg_ok` |

"Biggest first" (`.005`) is not in place, so OK stays wrong there.

**3. Twin controls.** Every control on the screen that does the asked action in one
step is right. Checked every Calc item on the main and sidebar screens against the
pairs toolbar/sidebar/menu (wrap, merge, background, borders, decimals, number
categories, styles). Every pair is already accepted, including "all cell styles"
(sidebar Styles and the Styles menu): the remaining refusal there is the models',
not the key's. Sidebar controls behind an open dialog are not counted: the dialog
blocks them.

## 2026-12-11: after the full run (209 per language)

**Find and Replace buttons greyed.** With the Find box empty, Find All, Find
Previous, Find Next, Replace and Replace All are all greyed (the accessibility tree
reports them enabled). By the greyed-control rule, the Find box is the control to
set first, so it is right too; the button itself stays right. The Replace box is not
needed to enable them and stays wrong for these.

| Item                                  | Now accepts             |
| ------------------------------------- | ----------------------- |
| `calc.find_replace.*.006` find all    | Find box, Find All      |
| `calc.find_replace.*.007` next match  | Find box, Find Next     |
| `calc.find_replace.*.008` previous    | Find box, Find Previous |
| `calc.find_replace.*.009` replace one | Find box, Replace       |
| `calc.find_replace.*.010` replace all | Find box, Replace All   |

Hyphenation already accepts Wrap text automatically (set first); no change.

**Help questions with two readings.** "ساعدني في الترتيب" (help me with sorting)
reads naturally as "help me do the sort", for which OK or the sort settings are
fair answers, not only the Help button. The Find and Replace one ("أبي مساعدة في
البحث والاستبدال") has the same double reading, and Opus kept pointing at the
search box. Both reworded, in both languages, to ask for the help page.

| Item                      | New question                                                                           |
| ------------------------- | -------------------------------------------------------------------------------------- |
| `calc.sort.*.012`         | Open the help page for the Sort dialog / افتح صفحة التعليمات الخاصة بنافذة الترتيب     |
| `calc.find_replace.*.014` | Open the help page for Find and Replace / افتح صفحة التعليمات الخاصة بالبحث والاستبدال |

"أحتاج مساعدة في هذه النافذة" (I need help with this window, `fc_numbers.*.004`)
asks about the window itself, so the Help button is its one answer; unchanged.

## 2026-12-11: stage-1 rerun review

**Merge Cells toolbar button (twin control missed).** The Formatting toolbar has a
plain Merge Cells button (ادمج الخلايا) next to Merge and Center. It merges the
selected cells into one in one click, so it is right for "merge these cells". The
twin check in the earlier entry missed it because the key had no target for it.
New target `merge_cells`, added to `calc.main.*.016` and `calc.sidebar_props.*.012`.
It is greyed on the captures (one cell selected), which by the greyed-control rule
leaves it the answer. Not added to "center the text" (`main.*.012`): merging does
not center.

**Zoom factor in the status bar.** The `zoom` target always meant the slider, the
zoom buttons or the zoom factor, but the status bar is read by OCR only, and OCR
reads "100%" as "10096", so the target never matched. The zoom factor is LibreOffice's
zoom control (double-click opens Zoom and View Layout, right-click lists zoom
levels), so pointing at it is right; the key now matches its OCR text. The slider's
OCR text is garbled beyond matching and stays unmatched. On the Arabic capture OCR
did not read the zoom factor at all, so there the View menu remains the only answer.

**Not changed.** "ترجم هذه الخلية لليابانية" pointed at Tools: Calc 26.8 has no
translate feature in Tools, so that wrong point stands.

## 2026-12-22: Cancel in Writer's Paragraph dialog

`pa_cancel` no longer has to sit inside "Paragraph": LibreOffice stopped reporting that
title on a fresh read. There is one Cancel button on that screen, so the key means the same.

## 2026-12-22: settings that are already in place, before the last-look test

Decided before any answer of that test, by the rule of 2026-12-11.

- `writer.page.*.013` "Use A4 paper": the page is A4 already, so OK is right too.
- `calc.fc_borders.*.010` "Set the same padding on all sides": Synchronize is ticked
  already, so any of the four padding boxes sets all four. They are right too.

## 2026-12-23: guide steps whose screen another button opens

Two guide tasks told the models that a toolbar button had been pressed, while the next
screen showed a menu that button doesn't open: `calc_currency_open` (Currency, then the
Format menu) and `writer_table_open` (Table, then the Table menu). Step 1 now names the
menu; the button stays fair. Answers to their second step from before this day don't count.
A screen now says which control opens it (`opened_by`), and `isensei-bench guide` checks it.

`calc_box_open`, step 2: the Borders button beside the open menu is fair as well.

## 2026-12-23: eight more goals that don't name a menu

Fourteen goals were written before any was tried, and 4 per app drawn by a hash. Two Calc
goals that were drawn (a wider column, hiding a column) could not be used: on their screens
iSensei misses the entries of Format > Columns in English and the whole Column Width window
in Arabic. The next in the draw, a chart, took the place.

## 2026-12-23: questions about something that is already so

Four questions asked for a state the screen already has, or for a control that waits for
another one first. Reworded or re-keyed before being asked again. Ids stay; results recorded
with the old wording are left out.

| Item                           | Old question                      | New question                                 | Why                                                                                               |
| ------------------------------ | --------------------------------- | -------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `calc.fc_borders.en.010`       | Set the same padding on all sides | Leave 0.3 cm between the text and the border | Synchronize is ticked already, and pressing it would turn it off. Any of the four boxes is right. |
| `calc.fc_borders.ar.010`       | أبي نفس الحشوة من كل الجهات       | خلّ الكتابة بعيدة عن الإطار 0.3 سم            | Same                                                                                              |
| `calculator.scientific.en.001` | What's the sine of 30?            | Where is the sine function?                  | 1250 is on the display, so 30 has to be typed first.                                              |
| `calculator.scientific.ar.001` | كم جيب الزاوية 30؟                | وين ألقى دالة الجيب (sin)؟                   | Same                                                                                              |
| `writer.insert_table.en.003`   | No header row please              | I want a header row at the top of it         | Header is not ticked, so there was nothing to press.                                              |
| `writer.insert_table.ar.003`   | بدون صف عناوين لو سمحت            | أبغى صف عناوين فوق الجدول                    | Same                                                                                              |

`writer.insert_table.{en,ar}.004` "Repeat the header row on every page" keeps its words.
"Repeat header rows" is greyed until Header is ticked, so Header is right there too. Results already saved
for it are scored with this wider key, which turns one Arabic answer from wrong to right.

## 2026-12-23: two saved Arabic screens with boxes in the wrong place

`calc/delete_sheet.ar` and `calc/sheet_dialog.ar` were captured when a small LibreOffice
window with little Arabic text was taken as it reported itself. Their buttons are drawn
mirrored, so the saved boxes are off: No lies where nothing is drawn, and Cancel and Help
are swapped. An answer that names the right control on them still counts as right in the
results above, although the place was not. Don't score new answers on these two until they
are captured again, after 0.1.5.

## 2026-12-24: result on 0.1.5

Every set was asked again of both models at 3e9b4a3, the code of 0.1.5: one answer per
question, nothing replayed, no key changed after the answers were seen. The result was
re-scored independently from the result files before publishing.

| Set                                 | Questions in | Cases | Right       | Wrong    | Not sure |
| ----------------------------------- | ------------ | ----: | ----------- | -------- | -------: |
| Calc                                | English      |   213 | 97.2% (207) | 0        |        6 |
| Calc                                | Arabic       |   422 | 96.0% (405) | 0.2% (1) |       16 |
| Paint, Calculator, Settings, Writer | English      |   351 | 97.4% (342) | 0.9% (3) |        6 |
| Paint, Calculator, Settings, Writer | Arabic       |   351 | 96.0% (337) | 1.1% (4) |       10 |
| Guides                              | English      |   467 | 96.4% (450) | 0.4% (2) |       15 |
| Guides                              | Arabic       |   467 | 94.6% (442) | 1.1% (5) |       20 |

- `writer/table_grid` stands apart: 6 of 6 per language. The bench checks that the grid is
  chosen. The square named in the words was read by hand.
- Left out, because the screens above were not captured again: `calc.delete_sheet.ar.001`
  to `.004` on Calc in Arabic, and step 3 of `calc_new_sheet` there (2 questions). If all 6
  were wrong, every bar would still be met.
- The 105 Arabic questions on Writer in English were not asked, as on 16 December.
- `writer.page.ar.004`: the saved Arabic Page Style screen still has its left margin at the
  old, wrong place.
- Company docs: 36 of 39 and 23 of 26 right, 1 wrong, 33 of 33 without a fitting page quiet.

The wrong points are in words in the [0.1.5 release notes](../../docs/releases/v0.1.5.md#test-results).

Recorded lessons, the same day, at 76f3bd8 (the app's code is that of 0.1.5; only the
bench's dollar stop is newer): 270 cases, 257 right, 0 wrong, 13 without the point they
should have had. The 5 cases on `calc/delete_sheet.ar` were left out. Table and limits:
[docs/lessons.md](../../docs/lessons.md#how-well-it-works).

## 2026-12-30: lessons used in the other app language

`lesson-languages/` is new: 8 Calc and Writer tasks, each as a lesson recorded in English and
one recorded in Arabic, asked with the app in the other language (58 cases that should point,
46 that should not). 12 more ask in the lesson's own language with a menu open. The names and
pictures come from the saved screens, and the step words name controls as the app showed them
while recording, as the recorder writes them. None of the cases has been asked of a model.
States where the step's choice is already made are left out: iSensei can't tell that yet.
`lessons/` is unchanged, and for the 223 cases there in the lesson's own app language the
step proposed is the same as in 0.1.5.
