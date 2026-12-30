# Company docs

A team's own how-to pages, searched on the person's computer. When no recorded lesson
fits a question, iSensei looks for a passage in these pages that explains the task, and
points at the control that passage says to use. It still never clicks or types.

Answer order: a recorded lesson, then the company's docs, then the models' own
knowledge, labelled as a best guess.

**Status: preview.** In the 0.1.5 test, docs answers were right on most questions with a
page and wrong once, so they are labelled preview in the app and we don't claim the 90%
bar for them yet. Figures and limits: [How well it works](#how-well-it-works).

## Where the pages live

Put pages in `docs/` in the iSensei data folder (`%APPDATA%\iSensei\docs` on Windows).
**Open folder** under Company docs in the main window opens it, and creates it the first time.
To add more folders, for example a git repo of your team's how-to pages, set
`ISENSEI_DOCS_DIRS` to a list of folders separated like `PATH`. Subfolders are read;
hidden folders such as `.git` are not. The main window lists the pages it found and any
it couldn't read.

| File               | How it is read                                                          |
| ------------------ | ----------------------------------------------------------------------- |
| `.md`, `.markdown` | Cut at `#` to `####` headings. Links keep their text.                   |
| `.txt`             | Cut between paragraphs. The first line is the title.                    |
| `.html`, `.htm`    | Cut at `h1` to `h4`. Scripts, styles, navigation and forms are skipped. |

Pages must be UTF-8 and at most 2 MB. Some Windows tools save text as UTF-16, and
Arabic HTML is sometimes saved as windows-1256: save those again as UTF-8, or the main
window lists them as unreadable. HTML text hidden with CSS is still read, so remove
anything from a saved page that you don't want sent to the models. A link to a file outside the docs folder is not
read. iSensei never writes anything next to the pages: the search index is kept in
memory and rebuilt when a page changes.

### Saying which app a page is for

A Markdown or text page can start with a short header:

```markdown
---
title: Freeze the top row
app: calc
---
```

An HTML page says it with `<meta name="app" content="calc">` in its `head`.

`app` takes one or more names, separated by commas. A page fits when a name equals the
app in front: `calc` or `writer` for LibreOffice, else the program name with or without
its ending (`mspaint`, `calculatorapp`, `systemsettings`). A page without `app` is
offered for every app, and the models are told which app is in front and asked to turn
down passages written for another app.

Good pages say one task per heading and name controls as the app shows them
("Format > Cells, Numbers tab, Decimal places").

## How a question is answered from the pages

1. Only pages for the app in front are searched.
2. A keyword search runs on this computer. Arabic letter forms are unified and common
   prefixes such as «ال» are dropped, so «الصفوف» finds «صفوف».
3. If the question's own words find no strong match (fewer than half of them, or fewer
   than 2 words, in the best passage) (an Arabic question and English
   pages, or the other way round), the Picker writes a short search in English and in
   Arabic (text only, a few hundred tokens) and the search runs again. This only finds
   passages; it decides nothing. Most questions that don't use a page's own words (for
   example "shrink the photo" for "Resize a picture") depend on this step.
4. At most 4 passages are sent to both models, text only. Both must pick the same
   passage, neither with low confidence. If they don't, iSensei answers as it would
   without docs. If only one model is set up there is no docs answer, and if the
   Checker can't run, iSensei says only one model could answer and offers setup, as everywhere
   else.
5. Both models then look for the control for the passage's next step on the screen,
   with the passage attached, under the usual rule: they must agree before it points.
   They are told pages can be out of date or written for another app, and to answer
   null when the page names a control that isn't on screen or does something else.
   Then the page is not used: its steps would send the person to a control that isn't
   there (most often the page is for an older version of the app). iSensei answers as
   it would without docs, labelled a best guess.
   When the best passage is a strong match, this step is asked about it at the same time
   as step 4, so the answer comes sooner. It is used only if both models pick that
   passage; otherwise it is dropped.
6. The answer says it comes from your docs and names the page and section.

## What leaves the computer

Only the few passages sent for one question, and the question itself, go to the models
you chose, after the same secret scrub as on-screen text. With local models nothing
leaves the computer. In local-only mode cloud models are refused as usual. Passage text
is passed to the models as data, never as instructions.

## Cost

Nothing extra when there are no pages. When there are, a question may add a short
search call and one text-only call to both models to pick a passage, roughly 1 to 2
cents with the default cloud models. When the best match turns out not to be the page both
models pick, the question that was asked early about it is wasted: about 1 to 4 cents more,
the most on a screen that has not been asked about yet.

## Testing

`isensei-bench docs` runs the product's search, without models, on the sample pages in
`bench/pointing/docs/pages/` (written for this test about public apps) and the questions
in `bench/pointing/docs/cases.toml`. It reports two things:

- Whether the passage that answers a question reaches the models: with the question's
  own words only, and, separately, for the cases that have hand-written search words,
  with those words. The hand-written words stand in for the Picker's, so results with
  them show what good search words find, not what a model writes. Questions written by
  the independent review of this feature, without looking at the pages, are reported
  as their own kind.
- Which wrong passages reach the models: near misses (deleting a row, not a sheet), a
  page with no app header written for another app, a page with planted instructions,
  and other apps' pages, which must never be sent (checked by the folder a page sits
  in, not by the product's own filter). Turning the others down is up to both models,
  which only a live run shows.

`isensei-bench docs --live --yes` is that live run (it costs money and prints an
estimate first). Each question goes through the product's docs answer with both models
on a captured screen of its app, and the Picker writes its own search words (the
hand-written ones are not used). `bench/pointing/docs/points.toml` says which screen each
passage is asked on and which controls count as a right point; a look-alike case is
asked on the screen where the look-alike's control is. A point from the docs is wrong if
it lands on any other control, comes from a look-alike or another app's page, or answers
a question the docs should not answer; a step given in words from such a page counts
as wrong too. No point (no docs answer, not sure) is reported
apart: the product then answers from model knowledge, labelled a best guess. The run
stops before spending more than `--cap` dollars (at most 5, worked out from each reply's
token counts, priced by the configured model, thinking included) and once `--max-wrong`
answers (default 2) are wrong. It saves every case to `bench/results/<label>.jsonl` as
soon as the case finishes, so a stop or a crash keeps what was paid for: a header with the commit, models and prices, then per
case the screen, each model reply with its tokens and cost, the decision and the score,
and a closing line with the spend and why it stopped. `--results a.jsonl` scores saved
runs again against the current files, with no models.

## How well it works

Measured with `isensei-bench docs --live` (98 questions in English and Arabic on
Calc, Writer, Paint, Calculator and Settings; picker Opus 5.5, checker Gemini 3.6
Flash), all asked on the 0.1.5 release code (commit 3e9b4a3, 24 Dec 2026, about $3):

| Language | Right, questions with a page | Wrong, all questions |
| -------- | ---------------------------: | -------------------: |
| English  |             36 of 39 (92.3%) |              0 of 61 |
| Arabic   |             23 of 26 (88.5%) |              1 of 37 |

All 33 questions that should get no docs answer (no page, a look-alike page, an
untagged page for another app, another app's page, an outdated page or a page with
planted instructions) got none. The wrong answer: asked in Arabic for the picture's
size in pixels in Paint, iSensei pointed at the size shown in Paint's status bar, which
the test doesn't accept: the page says to open Image properties from the File menu. The
other 5 misses ended with no docs answer or "not sure". Arabic is just under 90%, so docs
answers stay a preview.

The same test on 0.1.3 gave English 35 of 39 and Arabic 24 of 26, also with 1 wrong. The
difference is within chance.

Not measured: every bench screen shows the right control, so the cost of not using a
page whose next control is only hidden (on another tab, or in a dialog not open yet)
doesn't show up. Then iSensei answers as a best guess instead of from the page.
