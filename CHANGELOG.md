# Changelog

All notable changes to iSensei. Versions follow [Semantic Versioning](https://semver.org/). Each release is on the [releases page](https://github.com/HaithamAlMaamari/iSensei/releases) with its installer.

## [Unreleased]

## [0.1.6] - date to be set

What was rough in daily use is repaired: the question box, setup, messages and guides. Company docs answers and guide steps wait less, and secrets are hidden more reliably. The accuracy test was not repeated for this version. Before the release, 11 questions from the 0.1.5 test were asked again with both models: 10 right, 1 not sure, 0 wrong. That checks that it works, it is not an accuracy figure.

### Added

- **Open folder** under Company docs and Recorded lessons. It creates the docs folder the first time: iSensei showed its path, but the folder wasn't there. Both lists refresh when you come back to the window.
- A second shortcut for the question box: when another program owns **Ctrl+Shift+Space**, iSensei uses **Ctrl+Shift+F7**, and names the one that works everywhere. If both are taken, **Before you start** says so. Until now nothing said so, and the box could not be opened again.

### Changed

- Guide steps come sooner: iSensei reads the window while it checks that the window is still, where it used to read it afterwards, and after typing it reads it during the pause it waits for anyway. If the window changes meanwhile, it is read again.
- Text on the screen is recognised in English and Arabic at the same time instead of one after the other.
- Answers from company docs come sooner, about 3 seconds in the middle when worked out from our saved test runs: when one page is a strong match, iSensei looks for its control on the screen while both models still pick the page. Both must still pick that page and agree on the control. If they pick another page, the early question is dropped, which costs about 1 to 4 cents.
- When the two models don't agree at first, the closer look at both suggestions starts while Gemini thinks again. It counts only if Gemini stays with its suggestion. If not, the early look is wasted, which costs about 2 cents; worked out from our saved test runs, that happens in a bit under half of these cases.
- Answers and guide steps wait less for the network: iSensei keeps its connections to Anthropic, Google and OpenAI open between questions, and opens them when the question box opens. It used to open new ones for every question, about 0.25 to 0.4 seconds each time on the computer we measured. No key, question or picture is sent before you ask.

### Fixed

- Recorded lessons, used with the app in another language than they were recorded in (English and Arabic): when no control name matches, both models are first asked which step you are on. iSensei used to start from step 1 there, so it often said "not sure" in the middle of a dialog. Both must still agree on the control before it points.
- Recorded lessons: with the menu of the next step open, a new question now goes on to the entry in that menu. It used to point at the menu itself again. Entries of a submenu are not covered yet.
- iSensei says it isn't sure in two more cases where it used to point, sometimes at the wrong control. One is when the first model found nothing on the whole screen and then only gave way to the other one's choice: it must now be highly confident of it. The other is when the words name the entry beside the one picked, such as "Click Header" with the pointer on Footer in Writer's Page Style window. On the saved answers of the 0.1.5 test, this stops 5 of 15 wrong points and costs 2 right ones.
- LibreOffice in Arabic: buttons and options of a small window you have moved to the side are no longer missed. LibreOffice marks the ones it reports outside the window as hidden, though they are on the screen. iSensei now shows them to your models where they are drawn.
- Lists in LibreOffice: rows scrolled out of view are left out. In Writer's **Attributes** window (Find and Replace), LibreOffice calls four such rows shown, and two of them lie on **OK**, so iSensei could point at OK for an attribute that wasn't in view.
- Secrets on the screen are hidden before long text is shortened. Half a key or card number no longer looked like one, so its start could be sent to your models. A card number, account, ID, key or password in the name of a list row, cell, link or text is painted over in the picture when text recognition missed it. More Arabic field labels count as secret (such as رقم بطاقة الائتمان and رمز المرور), and so do email addresses beside Arabic punctuation and IBANs with dashes or Arabic-Indic digits.
- With **Local models only**, questions to a model on your computer no longer go through a proxy set in Windows.
- Asking about something like an API key no longer ends in a long wait when the answer itself holds words such as `api_key=...`. The same goes for full-size windows on 5K to 8K screens.
- What you type while iSensei works on a question is no longer erased, and after Esc new typing replaces a question you had asked. A question over 2,000 characters is kept and the box says it is too long; the end used to be cut off without a word. Closing the box with the shortcut or Alt+F4 now drops the question, as Esc does; the pointer or the voice could follow later.
- When iSensei won't point or can't answer, it names the real cause in more cases: only one of the two models could answer, the provider is overloaded, Ollama or LM Studio isn't running, the model's name may be wrong, a table is too big for Writer's grid, or the step's control isn't on the screen. Messages about a finished setup no longer stay in the box.
- Fewer false "Careful" lines: converting text or units, presentations, scanning, unsubscribing, and Send to Back or Bring Forward no longer count as paying, sending or deleting.
- Arabic answers keep formulas, negative numbers and English names in the right order, stay right-to-left when they start with an English word, and always show 1, 2, 3. Lists and paths in the main window read in order too, and dropdowns no longer cut the dots off ي.
- The bubble wraps long names and isn't cut at the edge of narrow screens. The question box opens centred on a screen with another scaling.
- Guides: pressing **Ctrl+Shift+Enter** while iSensei is thinking no longer skips the step that comes next. When you minimize or close the app, or close a dialog with Enter, the guide says so. If another app comes to the front then, it stops and says that. It used to leave the pointer on the desktop or tell you to scroll. The first step of some lessons is no longer read aloud twice.
- Setup finishes when both models run on your computer, and says "You're ready" only after each has answered a test. **Local models only** with a cloud model still chosen now says so. Settings: "Saved." shows again, two keys can be saved one after the other, a changed model no longer keeps the old "Works.", a mistyped Azure region says so and no longer keeps you from turning the voice off, and an ElevenLabs key can be added from the Arabic interface.
- Settings files saved by Notepad are read, and one in another encoding no longer stops iSensei from starting.

## [0.1.5] - 2026-12-24

First answers come sooner, and LibreOffice in Arabic is read more exactly. No new features.

### Changed

- First answers come about 1 to 1.5 seconds sooner in the middle of our tests, measured on different days: Gemini checks an ordinary question with less thinking first, as it already does in a guide, and is asked again with its usual thinking when the two models don't agree. Both must still agree before iSensei points. When they don't agree, about 1 answer in 10 in our test, it takes about 3 seconds longer than before. Steps of a recorded lesson that has pictures, and company docs, are asked as before.
- When your question gives no size for a Writer table ("a big table"), iSensei still points at 2 by 2, and now tells you to press a square further along or down for a bigger one.
- After you type and pause in a guide, iSensei waits half a second less before it looks for the next step: the app already had 3 seconds to react.
- The first answer after iSensei starts comes sooner: it loads the libraries for your models in the background at start, where the first question used to wait for them.

### Fixed

- Small LibreOffice dialogs in Arabic with only a few words, such as Calc's Column Width: their buttons and fields are now read. Such a dialog has too little text to show that LibreOffice draws it mirrored, so iSensei goes by the app's main window, once it has read that one.
- The list under Calc's **Select Function** button is read in Arabic too.
- Recording a lesson in LibreOffice in Arabic: a click on a toolbar button is saved as that button, not as the one at the mirrored place. When a small window closes on the very first click in it, or has too little text to tell which way it is drawn, that click is left out and counted under the recording as not saved. So are clicks on the entries of an open menu: don't record a task that goes through menus there yet.
- Recording a lesson: a click on something with no name, no ID and no text near it is left out and counted. It used to be saved as a step without a name.
- In a guide, the words beside Writer's **Table** button now say that a grid of squares opens. They sometimes said the Insert Table window would open. The pointer was right.
- LibreOffice in Arabic: the Left, Right and Gutter margins in Writer's Page Style window are now read where they are drawn. Their boxes were put on the lists beside them, because those lists hold the same words, so iSensei could not point at them. Six more controls had the same fault: Name and Category in Page Style, and in Calc Indent in Format Cells, the result field in Insert Function, the first column list in Sort and Find All in Find and Replace.
- In a guide over Chrome Remote Desktop, your presses are now noticed. Windows marks them as sent by a program, and a guide ignored those, so it moved on only with **Ctrl+Shift+Enter**. Any program's presses count in a guide now: on the control, one is taken as the step done. iSensei still never presses anything itself. A lesson recording still ignores them, so record at the computer itself.
- LibreOffice in Arabic: small windows are read where they are drawn after you move them. LibreOffice mirrors their controls around the middle of the window they were opened from, and iSensei turned them back around the middle of the small one, so it could point beside a control or at another one. If the text on the screen doesn't fit, iSensei leaves that window's controls out. The entries of an open list in such a window are read where they are drawn too, and a control behind the list is left out.

## [0.1.4] - 2026-12-23

Adds "Guide me step by step" as a preview, for desktop apps and websites in Chrome, and stops LibreOffice Calc's folder paths from being sent to your models.

### Added

- **Guide me step by step** (preview): tick it under the question, ask once, and iSensei points at each next control after you've done the step before it. It is off by default, and you still do all the clicking. Both models must agree on every step and on "done"; if only one thinks the task is finished, iSensei says it isn't sure. For typing steps it goes on when the field has not changed for 3 seconds or you press something else, and **Ctrl+Shift+Enter** (or Ctrl+Shift+F9 when another app uses that) says "next" for shortcut keys, passwords and steps with nothing to point at. It follows a recorded lesson or a company page to the end when the first step came from one.
- A guide stops with **Ctrl+Shift+Space**, a new question, another app, a private window, after 15 questions or after 5 quiet minutes. Every step is another question to your models, with a new screenshot. Scrolling costs nothing: the pointer follows its control. After you press, the words stay where they are until the next step shows. Mouse presses are watched only while a guide runs, and the keyboard is not watched: see [docs/privacy.md](docs/privacy.md).
- In a guide, Gemini checks each next step with less thinking first, and is asked again with its usual thinking when the two models don't agree. Both must still agree before iSensei points.
- When a guide isn't sure, or a step has nothing to point at, it looks again by itself once you have pressed something and the window has changed and is still. Each look is another question to your models. It does this 3 times in a row at most, never twice for the same screen, and never counts the step as done. Then it waits for the shortcut.
- Pressing Writer's **Table** button in a guide: the size in your question is read by both models while you press, so the square shows soon after the grid opens.
- Ask a guide where something is ("where do I change my phone number?") and it ends at the form with "You're there" and the name of the field to start with. When it reaches a field you haven't typed in, both models are asked, in text only, whether you just wanted to get there. If they don't both say so within 5 seconds, it points at the field and goes on.

### Fixed

- The grid of squares under Writer's **Table** button: iSensei can now point at it, and points at the one square for the size you asked for, also in Arabic, where the columns start on the right. LibreOffice reports the grid without a name, so it was missing from the list. If you give no size, it points at 2 by 2 and says you can add more later. Both models must read the same size in your question. Buttons behind an open LibreOffice drop-down are left out. The words stay beside the whole grid, so the other squares can be seen.
- In a guide, after you press a button that opens a list or a menu, the words move to its other side, so they don't cover what opened. They also stay clear of the open menu or small window that the control is in, and move aside when a window opens while iSensei looks for the next step. If there is no room, they cover as little as they can.
- LibreOffice Calc names its sheet area after the open file's full address, so the folder path, often with the Windows user name in it, was sent to your models although it isn't on screen, and was saved in a lesson when you recorded a click on a cell. Now only the file's name is read. If you recorded a lesson on Calc with an earlier version, open its file and look for `file://` before you share it. If you find it, record the lesson again, or delete the folders and leave only the file's name.
- A long answer that has to be cut now ends after a whole sentence where it can, followed by "…".
- Just before pointing, iSensei looks at what is on top at that spot. If a pop-up, an open list or another window covers the control, it doesn't point and names the window on top (for another app only the app's name; the name is never read aloud). A guide then points by itself once nothing is on top. The question box gets up to a second to leave the screen first. Controls behind a web page's pop-up are still in the list a browser gives, so a wrong point was possible there.
- Chrome Incognito windows are treated as private, like Edge InPrivate and Firefox private windows: iSensei does not capture or read them. Chrome says a window is Incognito only in the name it gives accessibility tools, so that name is now checked before anything is captured, and again after reading.
- Open menus are read: iSensei adds an app's open menu and its submenus to the picture of the window and lists their items, including Paint's, which it could not see before. Controls hidden behind an open menu are left out. A browser's own menus and pop-ups are not captured, because they can hold saved addresses, cards and passwords.
- LibreOffice in Arabic: a press on a toolbar button is now recognised as that button. LibreOffice answers for the mirror image of a point, so a guide took many of these presses for another button and waited for the shortcut.
- LibreOffice in Arabic: open submenus get their true place on screen (they were reported on the wrong side), and every other control is placed more exactly (boxes could be about 20 pixels off).
- The first question after Chrome starts: iSensei now waits a moment (up to about 2 seconds) for the page, where it used to see only the browser's toolbar.
- Long web pages: the parts of a page scrolled out of view are left for last, so they no longer use up the reading limit before the part on screen is reached. A busy page can list 300 controls instead of 200, and unnamed table cells are dropped before anything with words.

## [0.1.3] - 2026-12-21

Reads answers aloud, adds recorded lessons and company docs answers as previews, and gives iSensei a new look and icon.

### Added

- Spoken explanations: when iSensei points, it reads the answer aloud in the question's language, with the same words the bubble shows (and any delete, send or pay warning, and "less sure"). Plain answers are read too. It only speaks; it still never clicks or types.
- The computer's own voice works with no key and nothing leaves the computer. Azure neural voices are the default cloud voice and ElevenLabs is optional, both with your own key, kept in Windows Credential Manager. If a cloud voice fails (wrong key, no credit, offline), the answer is read with the computer's voice instead.
- **Voice** settings in the main window: turn reading aloud on or off, choose the voice for each language from a list (Andrew for English and Hamdan for Arabic by default, or type any other Azure voice), add or test a cloud key, and test English and Arabic. Setup mentions the voice and that a key is optional.
- Local models only also keeps answers away from cloud voices.
- If an answer can't be read aloud (for example Arabic with no Arabic voice on the computer and no cloud key), iSensei says so once, with how to fix it.
- Recorded lessons (preview): record a task once in the main window, and iSensei answers matching questions from that lesson first, pointing at the step the person is on. Lessons are plain TOML files with small pictures and no screen coordinates; typed text is never recorded. Both models must agree on the lesson and on the step's control before it points. The Lessons section and answers from a lesson are marked preview. Lesson test (275 cases, 5 apps): 0 wrong points; pointed when it should 89.8% in English and 85.1% in Arabic (measured before the lesson output limit fix listed below). A lesson recorded with the app in one language often says "not sure" on the other. Details: [docs/lessons.md](docs/lessons.md).
- Company docs (preview): put your team's how-to pages (Markdown, text or HTML) in the docs folder, and iSensei answers from them after recorded lessons. The search runs on your computer; only the few passages that fit a question are sent to your models, both models must agree on the passage and then on the control, and the answer names the page it came from. The Company docs section and answers from a page are marked preview. Docs test on the release code (98 questions, 5 apps): right 35 of 39 in English and 24 of 26 in Arabic on questions that have a page; 1 wrong answer (Arabic); all 33 questions that should get no docs answer got none. Details: [docs/company-docs.md](docs/company-docs.md).
- Docs search bench (`isensei-bench docs`): sample how-to pages for Calc, Writer, Paint, Calculator and Settings (including an HTML page, an untagged page, an outdated page and one with planted instructions), and 98 questions in English and Arabic, checked without models; a live mode asks both models on captured screens, with a dollar cap, a stop after 2 wrong points and every case saved.
- Pointing test asked live on 0.1.3: LibreOffice Calc 213 questions in English and 426 in Arabic (Calc in English and in Arabic), right 96.2% in both, wrong 0 and 1; Paint 82 per language, right 98.8% in English and 97.6% in Arabic, wrong 1 and 2. Calculator, Windows Settings and LibreOffice Writer were not re-tested; their latest figures are from the 0.1.2 test.
- Lesson test bench (`isensei-bench lessons`): 26 lessons and 305 cases, a free check with no models, and a paid live run that saves every case (what each model picked, the decision and its reason) so runs can be scored and reported together again for free.

### Changed

- New look: an iSensei app icon (the pointer landing inside its highlight ring) in place of the placeholder icon, ink and marker-yellow colours, and IBM Plex Sans for English to match the IBM Plex Sans Arabic already used for Arabic.
- The pointer is marker yellow, so it stands out from the blue most apps use for links and selections, and a ring with an ink edge marks where it lands, on white and yellow too. A delete, send or pay step gets a careful-red border on its bubble.
- The question box shows the mark in the field, larger text, and a quieter Tests button. "Not sure, so I won't point" sits in a dashed box so it can't be mistaken for an answer.
- The main window has a side menu that highlights the section you're in, with Quit at its foot, shows the shortcut as large keys, and is a little wider. Remove on a key card is now a quiet button.
- The app icon has a bolder drawing for 16 to 32 px, so it reads in the taskbar, including a dark one.
- Releases stay unsigned for now: the SignPath Foundation application was not accepted. The code signing policy and README say so, and show how to check a download's SHA-256 checksum.

### Fixed

- Upgrading now shows the new app icon on the taskbar, desktop and Start menu: the installer rewrites the existing shortcuts and tells Windows the icon changed. On Windows 11 the Start menu can keep the old icon until you sign out once. The installer's own pages use iSensei artwork.
- "One model has no API key" no longer shows when only the optional fallback model has no key.
- The question box grows to fit a longer answer, so a "not sure" answer keeps its Open setup button in view. If an answer is longer still, only its text scrolls.
- After an answer that didn't point (for example "not sure"), the question stays in the box but is selected, so the next question typed replaces it instead of being added to the end.
- A long explanation for a control near the bottom of the screen now stays on screen. The bubble is placed by its real height and moved up when needed.
- Esc closes the question box even after one of its buttons (such as the language switch) was clicked.
- Picking a recorded lesson no longer uses its own short output limit. The models think within that limit, so a reply could be cut off mid-answer and the lesson treated as not agreed or "not sure". The role's own limit now applies.

## [0.1.2] - 2026-12-17

Easier to set up, measured on more apps, and cheaper per question. Version 0.1.1 was never released; its changes are in this release.

### Added

- First-run setup in the main window. It walks through the two API keys iSensei needs (Anthropic for the Picker, Google Gemini for the Checker), opens each company's key page, and tests each key. In English and Arabic.
- **Run setup again** in the main window, and **Open setup** in the question box when a key is missing or rejected.
- A pasted key is tested before it is saved. If the company rejects it, the key saved before is kept.
- Setup's last step tests both keys again and says it's ready only when both models answer.
- Checks on a pasted key before it is saved: empty, spaces inside, too short, or a key from another company pasted in the wrong box.
- Pointing test on Paint, Calculator, Windows Settings and LibreOffice Writer: 24 new screens and 351 questions per language. Right 97.2% in English and 95.4% in Arabic, wrong 0.6% and 1.1%. Method and caveats: [bench/pointing/CHANGES.md](bench/pointing/CHANGES.md).
- The test bench can grey out personal text (account name, email) in screenshots before they are saved.
- Uninstalling with **Delete the application data** also removes the API keys from Windows Credential Manager.
- Code signing policy for signing Windows releases through SignPath Foundation (applied for; releases stay unsigned until accepted).
- This changelog.

### Changed

- Cheaper questions: requests to the models now put what stays the same for a screen (instructions, screenshot, list of boxes) before the question, and mark it for Claude's prompt cache. Asking again about the same screen reads most of the prompt from the cache at a fraction of the price. Only the order of the prompt parts changed, not their wording; on 17 questions asked again, the Picker chose the same control 16 times.
- The test bench asks one screen at a time so its questions share the cache, and records cached tokens. Its last run cost about half as much on the Anthropic side.
- Clearer key and model errors. Each one names the company and says what to do: copy the key again, add credit, check the internet connection or the model name.
- The question box no longer opens at start; the main window and setup do. Press Ctrl+Shift+Space to ask.

### Fixed

- iSensei no longer points when only one model checked the answer (the Checker failed, has no key or is out of credit). It says it isn't sure and offers setup instead.
- iSensei no longer points at a text box that the app reports on top of another one (seen in LibreOffice's Arabic Page dialog), where the pointer could land on the wrong box.
- A wrong Google Gemini key now says the key wasn't accepted, instead of asking to check the model name.
- The pointer hides as soon as the window it points into is minimised or closed, or another app comes in front of it.
- Typing right after iSensei starts no longer goes into the hidden question box.
- Opening iSensei while it is already running brings its window back, instead of starting a second copy.
- Closing the question box (for example with Alt+F4) now only hides it, so Ctrl+Shift+Space still opens it. Before, the shortcut stopped working until iSensei was restarted.
- The "API keys are saved" note now needs both the Picker's and the Checker's keys.

## [0.1.0] - 2026-12-11

First release, for Windows 10 and 11.

### Added

- Cursor overlay: ask a typed question in any app (Ctrl+Shift+Space) and a second cursor points at the control and explains it. It never clicks or types for you.
- English and Arabic, including right-to-left layout.
- Two models from different companies must agree before it points; otherwise it says it isn't sure.
- Privacy: reads one app window, hides password fields, and flags risky steps (delete, send, pay).
- Settings for API keys (kept in Windows Credential Manager), models and local-only mode.
- Per-user installer (no administrator rights), in English and Arabic.
- Accuracy on the LibreOffice Calc test set (213 questions per language): English 96.7% right and 0% wrong, Arabic 93.9% right and 0.5% wrong.

[Unreleased]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.6...HEAD
[0.1.6]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.0...v0.1.2
[0.1.0]: https://github.com/HaithamAlMaamari/iSensei/releases/tag/v0.1.0
