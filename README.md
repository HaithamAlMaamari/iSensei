<img src="src-tauri/icons/icon.svg" alt="" width="72">

# Hi, this is iSensei.

An AI teacher for Windows that points at the button you need and tells you what it does, in English or Arabic. It never clicks for you, so you actually learn.

![iSensei pointing at controls in LibreOffice Calc, Paint and Calculator](docs/media/demo.gif)

**[Download for Windows](https://github.com/HaithamAlMaamari/iSensei/releases/latest)** · free and open source (Apache-2.0)

## Test results

<!-- RELEASE TEST: replace the table and note below with the 0.1.3 release test results (live pointing re-run) once it is done. -->

Two models from different companies must agree on the control before iSensei points. If they don't, it says "not sure". The bar, per language: at least 90% right and under 2% wrong. "Not sure" never counts as wrong.

| Apps                                                            | Questions per language | English right | Arabic right | Wrong (EN / AR) |
| --------------------------------------------------------------- | ---------------------: | ------------: | -----------: | --------------: |
| LibreOffice Calc                                                |                    213 |         96.2% |        93.0% |           0 / 1 |
| Paint, Windows Calculator, Windows Settings, LibreOffice Writer |                    351 |         97.2% |        95.4% |           2 / 4 |

564 questions on 5 apps, each asked in English and in Arabic: 7 wrong points. One PC and screen size; answers come from earlier runs replayed through the current rules, with changed questions asked again. Part of the four-app answer key was fixed after its first run, and Arabic questions on the Windows apps ran with Windows in English. Every result and wrong point: [bench/pointing/CHANGES.md](bench/pointing/CHANGES.md).

## Get started

1. Download `iSensei_<version>_x64-setup.exe` from [Releases](https://github.com/HaithamAlMaamari/iSensei/releases/latest) and run it. No administrator rights needed. The build is not signed yet, so if Windows says "Windows protected your PC", choose **More info**, then **Run anyway**.
2. Follow the short setup in the window that opens: paste an Anthropic API key and a Google Gemini API key, and iSensei tests each one.
3. Open any app, press **Ctrl+Shift+Space** and type your question.

Full guide: [docs/installing.md](docs/installing.md).

## What makes it different

- **Windows native.**
- **English and Arabic**, with a full right-to-left interface.
- **Says "I'm not sure" instead of guessing** (see [Test results](#test-results)). Test bench details: [bench/](bench/README.md).
- **Reads answers aloud** in English and Arabic, with the computer's own voice or an Azure or ElevenLabs voice and your own key. Details: [docs/voice.md](docs/voice.md).
- **Answers from your team's own how-to pages** before falling back to the models' own knowledge, which it labels as a best guess. Details: [docs/company-docs.md](docs/company-docs.md).
- **Private.** It sees only the window you ask about, hides passwords and card numbers before anything leaves your PC, and uses your own keys. Details: [docs/privacy.md](docs/privacy.md).

## Limits

iSensei is Windows 10 and 11 only, takes typed questions only (it can read its answers aloud), and can't see apps running as administrator. A question costs about 4 US cents with the default models.

Recorded lessons are a preview: in our lesson test they pointed wrong 0 times in 275 cases, but pointed when they should only 89.8% of the time in English and 85.1% in Arabic (measured before a later fix to how a lesson is picked), and a lesson recorded with the app in one language often says "not sure" on the other. Details: [docs/lessons.md](docs/lessons.md).

Company docs answers are new. In our docs test (98 questions, 5 apps) they gave 0 wrong answers and were right 36 of 39 times in English and 24 of 26 in Arabic on questions that have a page. Those figures combine a full run with a re-ask of 5 questions after the last fix, not one run of the released code. When a page's next control isn't on screen yet, iSensei answers as a best guess instead of from the page. Details: [docs/company-docs.md](docs/company-docs.md).

## Roadmap

macOS, spoken questions, better recorded lessons, and an API so other tools can build iSensei in.

## Build from source

Needs Windows with Git, Visual Studio Build Tools (C++), Rust, Node.js LTS and uv. Then:

```powershell
git clone https://github.com/HaithamAlMaamari/iSensei.git
cd iSensei
npm install
npm run tauri dev
```

Setup commands, checks and the installer build: [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/packaging.md](docs/packaging.md).

## Code signing policy

Windows releases are not code-signed for now. Each one is built by the Release workflow in this repository and lists the installer's SHA-256 checksum. How releases are built and how to check a download: [docs/code-signing-policy.md](docs/code-signing-policy.md).

## Credits

Inspired by [Clicky](https://github.com/farzaa/clicky). Borrowed MIT code is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Licensed under Apache-2.0.
