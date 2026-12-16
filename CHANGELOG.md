# Changelog

All notable changes to iSensei. Versions follow [Semantic Versioning](https://semver.org/). Each release is on the [releases page](https://github.com/HaithamAlMaamari/iSensei/releases) with its installer.

## [Unreleased]

### Added

- Spoken explanations: when iSensei points, it reads the answer aloud in the question's language, with the same words the bubble shows (and any delete, send or pay warning, and "less sure"). Plain answers are read too. It only speaks; it still never clicks or types.
- The computer's own voice works with no key and nothing leaves the computer. Azure neural voices are the default cloud voice and ElevenLabs is optional, both with your own key, kept in Windows Credential Manager. If a cloud voice fails (wrong key, no credit, offline), the answer is read with the computer's voice instead.
- **Voice** settings in the main window: turn reading aloud on or off, choose the voice for each language, add or test a cloud key, and test English and Arabic. Setup mentions the voice and that a key is optional.
- Local models only also keeps answers away from cloud voices.
- If an answer can't be read aloud (for example Arabic with no Arabic voice on the computer and no cloud key), iSensei says so once, with how to fix it.

## [0.1.2] - 2026-12-16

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

[0.1.2]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.0...v0.1.2
[0.1.0]: https://github.com/HaithamAlMaamari/iSensei/releases/tag/v0.1.0
