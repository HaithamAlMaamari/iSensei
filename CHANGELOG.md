# Changelog

All notable changes to iSensei. Versions follow [Semantic Versioning](https://semver.org/). Each release is on the [releases page](https://github.com/HaithamAlMaamari/iSensei/releases) with its installer.

## [0.1.2] - Unreleased

Accuracy measured on more apps.

### Added

- Pointing test on Paint, Calculator, Windows Settings and LibreOffice Writer: 24 new screens and about 300 questions per language. Right 97.7% in English and 95.5% in Arabic, 3 wrong points in 599. Arabic on the Windows apps was asked with Windows in English. 17 Arabic Writer answers that only one model checked are left out.
- The test bench can grey out personal text (account name, email) in screenshots before they are saved.

## [0.1.1] - Unreleased

Easier to set up.

### Added

- First-run setup in the main window. It walks through the two API keys iSensei needs (Anthropic for the Picker, Google Gemini for the Checker), opens each company's key page, and tests each key as soon as it is saved. In English and Arabic.
- **Run setup again** in the main window, and **Open setup** in the question box when a key is missing or rejected.
- Keys saved under API keys are tested straight away.
- Checks on a pasted key before it is saved: empty, spaces inside, too short, or a key from another company pasted in the wrong box.
- This changelog.
- Code signing policy for signing Windows releases through SignPath Foundation (applied for; releases stay unsigned until accepted).

### Changed

- Clearer key and model errors. Each one names the company and says what to do: copy the key again, add credit, check the internet connection or the model name.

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

[0.1.1]: https://github.com/HaithamAlMaamari/iSensei/compare/v0.1.0...main
[0.1.0]: https://github.com/HaithamAlMaamari/iSensei/releases/tag/v0.1.0
