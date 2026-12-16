# Changelog

All notable changes to iSensei. Versions follow [Semantic Versioning](https://semver.org/). Each release is on the [releases page](https://github.com/HaithamAlMaamari/iSensei/releases) with its installer.

## [0.1.2] - 2026-12-16

Accuracy measured on more apps.

### Added

- Pointing test on Paint, Calculator, Windows Settings and LibreOffice Writer: 24 new screens and 351 questions per language. Right 97.2% in English and 95.4% in Arabic, wrong 0.6% and 1.1%. Method and caveats: [bench/pointing/CHANGES.md](bench/pointing/CHANGES.md).
- The test bench can grey out personal text (account name, email) in screenshots before they are saved.

### Changed

- Cheaper questions: requests to the models now put what stays the same for a screen (instructions, screenshot, list of boxes) before the question, and mark it for Claude's prompt cache. Asking again about the same screen reads most of the prompt from the cache at a fraction of the price. Only the order of the prompt parts changed, not their wording; on 17 questions asked again, the Picker chose the same control 16 times.
- The test bench asks one screen at a time so its questions share the cache, and records cached tokens. Its last run cost about half as much on the Anthropic side.

### Fixed

- If the Checker (Gemini) fails, for example because it is out of credit, iSensei now says it isn't sure and points to setup, instead of pointing on one model's answer.
- iSensei no longer points at a text box that the app reports on top of another one (seen in LibreOffice's Arabic Page dialog), where the pointer could land on the wrong box.

## [0.1.1] - 2026-12-16

Easier to set up.

### Added

- First-run setup in the main window. It walks through the two API keys iSensei needs (Anthropic for the Picker, Google Gemini for the Checker), opens each company's key page, and tests each key. In English and Arabic.
- **Run setup again** in the main window, and **Open setup** in the question box when a key is missing or rejected.
- A pasted key is tested before it is saved. If the company rejects it, the key saved before is kept.
- Setup's last step tests both keys again and says it's ready only when both models answer.
- Checks on a pasted key before it is saved: empty, spaces inside, too short, or a key from another company pasted in the wrong box.
- This changelog.
- Code signing policy for signing Windows releases through SignPath Foundation (applied for; releases stay unsigned until accepted).
- Uninstalling with **Delete the application data** also removes the API keys from Windows Credential Manager.

### Changed

- The question box no longer opens at start; the main window and setup do. Press Ctrl+Shift+Space to ask.
- Clearer key and model errors. Each one names the company and says what to do: copy the key again, add credit, check the internet connection or the model name.

### Fixed

- iSensei no longer points when only one model checked the answer (the Checker failed, has no key or is out of credit). It says it isn't sure and offers setup instead.
- A wrong Google Gemini key now says the key wasn't accepted, instead of asking to check the model name.
- The pointer hides as soon as the window it points into is minimised or closed.
- Opening iSensei while it is already running brings its window back, instead of starting a second copy.
- The "API keys are saved" note now needs both the Picker's and the Checker's keys.

## [0.1.0] - 2026-12-12

First release, for Windows 10 and 11.

### Added

- Cursor overlay: ask a typed question in any app (Ctrl+Shift+Space) and a second cursor points at the control and explains it. It never clicks or types for you.
- English and Arabic, including right-to-left layout.
- Two models from different companies must agree before it points; otherwise it says it isn't sure.
- Privacy: reads one app window, hides password fields, and flags risky steps (delete, send, pay).
- Settings for API keys (kept in Windows Credential Manager), models and local-only mode.
- Per-user installer (no administrator rights), in English and Arabic.
- Accuracy on the LibreOffice Calc test set (213 questions per language): English 96.7% right and 0% wrong, Arabic 93.9% right and 0.5% wrong.

[0.1.1]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/HaithamAlMaamari/iSensei/releases/tag/v0.1.0
