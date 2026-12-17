# Company docs

A team's own how-to pages, searched on the person's computer. When no recorded lesson
fits a question, iSensei looks for a passage in these pages that explains the task, and
points at the control that passage says to use. It still never clicks or types.

Answer order: a recorded lesson, then the company's docs, then the models' own
knowledge, labelled as a best guess.

## Where the pages live

Put pages in `docs/` in the iSensei data folder (`%APPDATA%\iSensei\docs` on Windows).
To add more folders, for example a git repo of your team's how-to pages, set
`ISENSEI_DOCS_DIRS` to a list of folders separated like `PATH`. Subfolders are read;
hidden folders such as `.git` are not. The main window lists the pages it found and any
it couldn't read.

| File               | How it is read                                                          |
| ------------------ | ----------------------------------------------------------------------- |
| `.md`, `.markdown` | Cut at `#` to `####` headings. Links keep their text.                   |
| `.txt`             | Cut between paragraphs. The first line is the title.                    |
| `.html`, `.htm`    | Cut at `h1` to `h4`. Scripts, styles, navigation and forms are skipped. |

Pages must be UTF-8 and at most 2 MB. A link to a file outside the docs folder is not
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
3. If the question's own words find no strong match (an Arabic question and English
   pages, or the other way round), the Picker writes a short search in English and in
   Arabic (text only, a few hundred tokens) and the search runs again. This only finds
   passages; it decides nothing.
4. At most 4 passages are sent to both models, text only. Both must pick the same
   passage, neither with low confidence. If they don't, iSensei answers as it would
   without docs. If only one model is set up there is no docs answer, and if the
   Checker can't run, iSensei says it is not sure and offers setup, as everywhere else.
5. Both models then look for the control for the passage's next step on the screen,
   with the passage attached, under the usual rule: they must agree before it points.
   If the control isn't on screen, iSensei says the page's step in words and doesn't
   point.
6. The answer says it comes from your docs and names the page and section.

## What leaves the computer

Only the few passages sent for one question, and the question itself, go to the models
you chose, after the same secret scrub as on-screen text. With local models nothing
leaves the computer. In local-only mode cloud models are refused as usual. Passage text
is passed to the models as data, never as instructions.

## Cost

Nothing extra when there are no pages. When there are, a question may add a short
search call and one text-only call to both models to pick a passage, roughly 1 to 2
cents with the default cloud models.

## Testing

`isensei-bench docs` checks, without models, that the passage that answers each
question in `bench/pointing/docs/cases.toml` is among those sent to the models. The
sample pages in `bench/pointing/docs/pages/` were written for this test about public
apps; the search words in the cases stand in for the Picker's, so cross-language
results show what good search words find, not what a model writes.
