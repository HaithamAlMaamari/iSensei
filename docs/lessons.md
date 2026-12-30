# Recorded lessons

A lesson is a task someone did once, saved as plain files. When a question matches a
lesson, iSensei answers from it first: it works out which step the person is on, finds
that step's control on their screen, and points. It still never clicks or types.

Answer order: a recorded lesson, then the company's docs, then the models' own
knowledge, labelled as a best guess.

**Status: preview.** Lessons never pointed at a wrong control in the lesson test, but
they still say "not sure" more often than we'd like, so they are labelled preview in the
app and we don't claim the 90% bar for them yet. Figures and limits:
[How well it works](#how-well-it-works).

## Where lessons live

One folder per lesson, under `lessons/` in the iSensei data folder
(`%APPDATA%\iSensei\lessons` on Windows). **Open folder** under Recorded lessons in the
main window opens it. To add more folders, for example a git repo
of your team's lessons, set `ISENSEI_LESSONS_DIRS` to a list of folders separated like
`PATH`. New recordings are saved in the first folder.

```
lessons/
  calc-freeze-top-row/
    lesson.toml
    step-1.png
    step-2.png
    step-3.png
```

## The file

`lesson.toml` says what each step's control is, never where it was on screen. Unknown
keys are refused, so a coordinate cannot slip in.

```toml
format = 1
id = "calc-freeze-top-row"
recorded = "2026-12-16"
ui_language = "en"

[app]
name = "LibreOffice Calc"
process = "soffice.bin"

[title]
en = "Freeze the top row"
ar = "تثبيت الصف الأول"

[questions]
en = ["keep the header row visible when I scroll", "freeze the first row"]
ar = ["كيف أثبت صف العناوين", "أبغى الصف الأول يبقى ظاهر وأنا أنزل"]

[[steps]]
action = "click"
say.en = "Open the View menu."
say.ar = "افتح قائمة «عرض»."
[steps.target]
name = "View"
control_type = "MenuItem"
containers = ["Menu Bar"]
image = "step-1.png"
shown_at_start = true

[[steps]]
action = "click"
say.en = "Point to Freeze Cells."
say.ar = "مرّر الماوس على «تثبيت الخلايا»."
[steps.target]
name = "Freeze Cells"
control_type = "MenuItem"
containers = ["View"]
image = "step-2.png"
shown_at_start = false

[[steps]]
action = "click"
say.en = "Choose Freeze First Row. The top row now stays in place when you scroll."
say.ar = "اختر «تثبيت الصف الأول». سيبقى الصف الأول ظاهرًا وأنت تتنقل."
[steps.target]
name = "Freeze First Row"
control_type = "MenuItem"
containers = ["Freeze Cells"]
image = "step-3.png"
shown_at_start = false
```

| Key                      | Meaning                                                                                                                                                                  |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `id`                     | Lowercase letters, digits and dashes. Unique across your lesson folders.                                                                                                 |
| `[app] name`, `process`  | The app's name (`LibreOffice Calc`, `mspaint`) and its process name. Lessons only answer in an app with the same process.                                                |
| `[app] module`           | Only for a process that runs several apps: which one (`calc`, `writer`). Taken from fixed product names, never from document titles, and the same in every UI language.  |
| `[title]`, `[questions]` | The task in English and Arabic, and ways people ask for it. Used to match questions.                                                                                     |
| `ui_language`            | The language of the app's menus when it was recorded.                                                                                                                    |
| `action`                 | `click`, `double_click`, `right_click`, `type` (into a field) or `key` (a shortcut, with `keys = "Ctrl+S"`).                                                             |
| `say.en`, `say.ar`       | What iSensei tells the person at this step. Arabic uses Western digits (1, 2, 3).                                                                                        |
| `risk`                   | Any of `delete`, `send`, `pay`. Risky steps get a warning. The recorder sets it from the control's name; add it by hand where it missed.                                 |
| `[steps.target]`         | What the control is: `name`, `control_type`, `automation_id`, `containers` (the groups it sits in, nearest first), `nearby_text`, `image` (a small picture of it).       |
| `shown_at_start`         | Whether the control was on screen when recording started. A menu item that only shows once its menu is open was not, so seeing it tells iSensei the person got that far. |
| `sensitive`              | `true` for a password or other secret field. Its picture is greyed.                                                                                                      |

## How a question is answered from a lesson

1. Only lessons for the app in front are considered: same process, and the same module for
   a process that runs several apps (Calc and Writer are both `soffice.bin`).
2. Both models must pick the same lesson from a short list (text only, a fraction of a
   cent). They are told which app is in front. If they don't agree, or only one model is
   set up, iSensei answers as it would without lessons; if the second model can't run it
   refuses to point and offers setup, as everywhere else.
3. iSensei proposes the step the person is on: the latest step whose control is on
   screen now but wasn't at the start, found exactly once in the same group. Buttons that
   every dialog has (OK, Cancel ...) prove nothing. From there it goes back to the first
   step of the same dialog, even one that isn't on screen (the right dialog on the wrong
   tab). Right after iSensei points at a step, the next question moves on only when the
   next step's control proves it. When the app is in Arabic and the lesson was recorded in
   English, or the other way round, no name matches. Then both models are first asked, in
   text only, which step the person is on. If they don't agree, iSensei starts from what it
   found itself.
4. Both models must then agree on the step's control, with the step's small picture, and
   they are asked to answer "none" when this step doesn't fit the question on this screen
   (wrong tab, another dialog or app, an earlier step not done).
5. If the control they agree on isn't the kind of control the step uses (for example a
   tab when the step is a spinner on that tab), it doesn't point.
6. The answer uses the lesson's own words, says which step it is, and is labelled as
   coming from a recorded lesson. When the models answer "none", it says the step in
   words and doesn't point.

Pointing at an exact, unique match without the models is a setting (`lesson_exact`),
off by default, kept so the test bench can measure it (`isensei-bench lessons`).

## How well it works

Live test on version 0.1.5, 24 December 2026: 26 lessons in Calc, Writer, Paint,
Calculator and Windows Settings, asked on captured screens of their app (270 cases that
reach the models: right state, wrong dialog or tab, stale lesson, other app language,
follow-up questions). Method and cases: [bench/](../bench/README.md).

| question language | wrong points | right, all cases | pointed, of cases that should point |
| ----------------- | ------------ | ---------------- | ----------------------------------- |
| English           | 0 of 129     | 97.7% (126)      | 85 of 88 (96.6%)                    |
| Arabic            | 0 of 141     | 92.9% (131)      | 84 of 94 (89.4%)                    |

"Right, all cases" counts a correct "no point" as right, as the main pointing test does.
When no lesson applies, iSensei answers through the normal model path, which this test
doesn't score.

How to read it:

- Of the 13 times it should have pointed and didn't, 9 were in Arabic with a lesson
  recorded on the English app: 6 of the 14 plain cases of that kind, and 3 with an
  outdated lesson.
- The test lessons have no pictures. A lesson you record has them, and a question about it
  is checked with the usual setting, not the quicker one this test measured. In a
  step-by-step guide, the steps after the first use the quicker setting too.
- The cases were used before, and the check of the control's kind was built after two of
  them had gone wrong. 0 wrong is what we measured, not proof: the true rate could be up to
  2.9% in English and 2.7% in Arabic.
- 5 Arabic cases on one Calc window were left out, because its saved screen is faulty.
- On 17 December, before a fix to how a lesson is picked: 0 wrong in 275 cases, pointed
  79 of 88 times in English and 80 of 94 in Arabic. The quicker setting is new since
  then too, so the change can't be put down to one of them.

Known limits:

- LibreOffice in Arabic: clicks on the entries of an open menu are left out, so don't record
  a task that goes through menus there yet. A click on OK or Cancel that closes a small window
  is left out when it is the first click in that window, and so are clicks in a window with
  very little text. The main window says how many weren't saved.
- A lesson recorded with the app in one language, used with the app in the other, often
  got "not sure" in the test above, most of all in the middle of a dialog. iSensei now asks
  both models for the step first. An English lesson in the Arabic app, in the middle of the
  task: tried on 3 cases with both models, 3 pointed right. Such an answer takes one more
  short round. Recording in the language the app is used in is still the safest.
- With a submenu open, iSensei can't tell which submenu it is when the app lists its entries
  without the menu's name, as LibreOffice does. Asking again there points at the entry that
  opens the submenu, not at the one inside it. A step-by-step guide does go on.
- iSensei can't tell that a choice in an open dialog is already made, so asking again there
  can point at the same choice instead of the next step.
- The check that the models picked the right kind of control compares control types
  only. A wrong control of the same type (another spinner, the OK of another dialog) is
  caught only if the models catch it.
- When it refuses, it says the step in words, but not yet the earlier step that's
  missing (for example "open the Numbers tab first").
- The test lessons were written by hand from the captured screens, and Arabic app
  screens exist only for Calc and Writer.

## Recording

Recording only watches: iSensei notes which control the teacher clicked, in one app
window, and cuts a small picture around it. The click position is used for the picture
and then dropped. What the teacher types on the keyboard is never kept, only that they typed into a field;
shortcut keys are kept (AltGr characters count as typing). A picture can show text that is
already on the screen, such as what a field held when it was clicked. Password and hidden fields,
and secret-looking text on screen such as a card number, are painted over in the picture.
Nothing is written until the teacher stops, and cancelling throws everything away.
After stopping, one model call drafts the step wording in English and Arabic; if it
fails, plain wording is used. Edit `lesson.toml` to fix anything.

Lessons shared by other people are untrusted content: the file is checked strictly when
loaded, its text is passed to the models as data, not instructions, and a step picture
that is a link to another file is ignored.

Before sharing a lesson, read it: control names are saved as the app shows them, so a
file name, a cell's text or an email subject the teacher clicked can end up in it.
