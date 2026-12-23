<img src="src-tauri/icons/icon.svg" alt="" width="72">

# Hi, this is iSensei.

An AI teacher for Windows that points at the button you need and tells you what it does, in English or Arabic. It never clicks for you, so you actually learn.

![iSensei pointing at controls in LibreOffice Calc, Paint and Calculator](docs/media/demo.gif)

**[Download for Windows](https://github.com/HaithamAlMaamari/iSensei/releases/latest)** · free and open source (Apache-2.0)

## Test results

Two models from different companies must agree on the control before iSensei points. If they don't, it says "not sure". The bar, per language: at least 90% right and under 2% wrong. "Not sure" never counts as wrong.

Asked live on version 0.1.3 (21 December 2026):

| App              | Questions (EN / AR) | English right | Arabic right | Wrong (EN / AR) |
| ---------------- | ------------------: | ------------: | -----------: | --------------: |
| LibreOffice Calc |         213 / 426\* |         96.2% |        96.2% |           0 / 1 |
| Paint\*\*        |             82 / 82 |         98.8% |        97.6% |           1 / 2 |

\* The 213 Arabic questions were asked twice: with Calc in English and with Calc in Arabic. \*\* Arabic questions on Paint were asked on Paint in English, as in the 0.1.2 test.

Calc passes the bar in both languages. Paint is part of a four-app set (Paint, Calculator, Windows Settings, LibreOffice Writer) whose bar is counted over all four apps together; only Paint was asked again for 0.1.3, so that set is not re-proven for this version.

Calculator, Windows Settings and LibreOffice Writer were not re-tested for 0.1.3. Their latest result is from the 0.1.2 test, counted together with Paint: 351 questions per language, 97.2% right in English and 95.4% in Arabic, 2 and 4 wrong points. That run replayed earlier answers through the current rules, part of its answer key was fixed after the first run, and Arabic questions on the Windows apps ran with Windows in English: [bench/pointing/CHANGES.md](bench/pointing/CHANGES.md).

For 0.1.4, 100 questions on screens it now reads differently were asked again: 95 right, 1 wrong, 4 "not sure". The full test was not repeated.

For 0.1.5, which checks a first answer in a quicker way, 100 saved questions were asked fresh: 93 right, none wrong, 7 "not sure" (English 23 of 25, Arabic 70 of 75), nearly all of them in Chrome and Writer. The full test was not repeated: [0.1.5 release notes](docs/releases/v0.1.5.md#test-results).

One PC and screen size. The 0.1.3 wrong points are listed in the [0.1.3 release notes](docs/releases/v0.1.3.md#test-results).

## Get started

1. Download `iSensei_<version>_x64-setup.exe` from [Releases](https://github.com/HaithamAlMaamari/iSensei/releases/latest) and run it. No administrator rights needed. The build is not signed yet, so if Windows says "Windows protected your PC", choose **More info**, then **Run anyway**.
2. Follow the short setup in the window that opens: paste an Anthropic API key and a Google Gemini API key, and iSensei tests each one.
3. Open any app, press **Ctrl+Shift+Space** and type your question. Tick **Guide me step by step** (preview) to be led through the whole task.

Full guide: [docs/installing.md](docs/installing.md).

## What makes it different

- **Windows native.**
- **English and Arabic**, with a full right-to-left interface.
- **Says "I'm not sure" instead of guessing** (see [Test results](#test-results)). Test bench details: [bench/](bench/README.md).
- **Reads answers aloud** in English and Arabic, with the computer's own voice or an Azure or ElevenLabs voice and your own key. Details: [docs/voice.md](docs/voice.md).
- **Answers from your team's own how-to pages** (preview) before falling back to the models' own knowledge, which it labels as a best guess. Details: [docs/company-docs.md](docs/company-docs.md).
- **Guides you through a whole task** (preview): tick **Guide me step by step** and it points at each next control after you've pressed the last one, in desktop apps and in Chrome. You still do all the clicking. See [Limits](#limits).
- **Private.** It sees only the window you ask about, hides passwords and card numbers before anything leaves your PC, and uses your own keys. Details: [docs/privacy.md](docs/privacy.md).

## Limits

iSensei is Windows 10 and 11 only, takes typed questions only (it can read its answers aloud), and can't see apps running as administrator. A question costs about 4 US cents with the default models.

Recorded lessons are a preview: in our lesson test they pointed wrong 0 times in 275 cases, but pointed when they should only 89.8% of the time in English and 85.1% in Arabic (measured before a later fix to how a lesson is picked), and a lesson recorded with the app in one language often says "not sure" on the other. Details: [docs/lessons.md](docs/lessons.md).

Company docs answers are a preview. In the 0.1.3 docs test (98 questions, 5 apps, asked live on the release code) they were right 35 of 39 times in English and 24 of 26 in Arabic on questions that have a page, with 1 wrong answer in Arabic and none in English; all 33 questions that should get no docs answer got none. When a page's next control isn't on screen yet, iSensei answers as a best guess instead of from the page. Details: [docs/company-docs.md](docs/company-docs.md).

Step-by-step guides are a preview. In the main test, 512 questions on saved screens, English was right 247 of 256 times with 2 wrong, and Arabic 246 of 256 with 3 wrong. All 5 wrong answers were on a last screen: it kept pointing when it should have said the task was done. Guides work best when you name the menu or the button: on 76 new Calc and Writer questions that don't, English was right 34 of 38 times with 2 wrong, and Arabic 33 of 38 with 3 wrong, below our bar. On 56 more, English was right 28 of 28 times and Arabic 27 of 28, with none wrong. On 0.1.4, 11 live guides in Writer and on a made-up website all finished, with 36 of 36 steps right. A test script made the presses, and 11 guides are too few to show that under 2% are wrong. All figures: [0.1.4 release notes](docs/releases/v0.1.4.md#test-results).

## Roadmap

macOS, better recorded lessons, and an API so other tools can build iSensei in.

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
