<img src="src-tauri/icons/icon.svg" alt="" width="72">

# Hi, this is iSensei.

An AI teacher for Windows that points at the button you need and tells you what it does, in English or Arabic. It never clicks for you, so you actually learn.

![iSensei guiding someone through adding a table in LibreOffice Writer, then answering a question in Arabic in Paint](docs/media/demo.gif)

**[Download for Windows](https://github.com/HaithamAlMaamari/iSensei/releases/latest)** · free and open source (Apache-2.0)

## Test results

Two models from different companies must agree on the control before iSensei points. If they don't, it says "not sure". The bar, per language: at least 90% right and under 2% wrong. "Not sure" never counts as wrong.

Asked on version 0.1.5 (24 December 2026), on saved screens, each question once:

| App                | Questions (EN / AR) | English right | Arabic right | Wrong (EN / AR) |
| ------------------ | ------------------: | ------------: | -----------: | --------------: |
| LibreOffice Calc   |           213 / 422 |         97.2% |        96.0% |           0 / 1 |
| Paint              |             82 / 82 |         98.8% |        98.8% |           1 / 1 |
| Calculator         |             87 / 87 |         97.7% |        97.7% |           1 / 2 |
| Windows Settings   |             83 / 83 |         96.4% |        90.4% |           0 / 1 |
| LibreOffice Writer |             99 / 99 |         97.0% |        97.0% |           1 / 0 |

The bar is counted for Calc alone, and for the other four apps together: 351 questions per language, 97.4% right in English and 96.0% in Arabic, 3 and 4 wrong points. Both pass. That is about the same as in 0.1.2.

On these saved screens, 0.1.6 asks the models the same questions as 0.1.5. Before the release, 11 questions from the 0.1.5 test were asked again with both models: 10 right, 1 not sure, 0 wrong. That checks that it works, it is not an accuracy figure.

- "Under 2% wrong" is what we measured, not proof: with 3 and 4 wrong of 351, the true rate could be up to 2.5% in English and 2.9% in Arabic.
- The screens were saved on 11 and 16 December, and the questions were used in earlier tests, and part of the answer key was corrected in December, before this test. Later changes in how iSensei reads screens are not in these figures.
- Arabic questions were asked on Calc in English and in Arabic, on Writer in Arabic, and on the three Windows apps in English.
- Four Arabic questions on one Calc window were left out, because its saved screen was faulty.
- On four saved Arabic LibreOffice screens the numbered boxes were drawn 13 to 40 pixels beside their controls. Without them, Arabic is 95.3% right on Calc and 95.6% on the four apps, with the same number of wrong points.
- Writer's table grid was tested apart: 6 of 6 right in each language.

Step-by-step guides, company docs and recorded lessons have their own tests: see [Limits](#limits).

All wrong points are listed in the [0.1.5 release notes](docs/releases/v0.1.5.md#test-results). One PC and screen size.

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

Recorded lessons are a preview: asked on version 0.1.5, they pointed wrong 0 times in 270 cases, and pointed when they should 85 of 88 times in English and 84 of 94 in Arabic. In that test, a lesson recorded with the app in one language often said "not sure" on the other (6 of 14). 0.1.6 finds the step in a new way there. An English lesson in the Arabic app, in the middle of the task: tried on 3 cases with both models, 3 pointed right. Details: [docs/lessons.md](docs/lessons.md).

Company docs answers are a preview. In the 0.1.5 test (98 questions, 5 apps) they were right 36 of 39 times in English and 23 of 26 in Arabic on questions that have a page, with 1 wrong answer in Arabic and none in English; all 33 questions without a fitting page got no docs answer. When a page's next control isn't on screen yet, iSensei answers as a best guess instead of from the page. Details: [docs/company-docs.md](docs/company-docs.md).

Step-by-step guides are a preview. In the 0.1.5 test, 467 questions per language on saved screens, English was right 96.4% of the time with 2 wrong, and Arabic 94.6% with 5 wrong. 95 of 111 guides in English and 90 of 111 in Arabic ran to the end without a stop. Guides work best when you name the menu or the button: Arabic goals that name none had 4 wrong of 147 (2.7%), above our 2% bar on their own. 11 live guides in Writer and on a made-up website all finished, with 36 of 36 points right, but 11 are too few to show that under 2% are wrong. All figures: [0.1.5 release notes](docs/releases/v0.1.5.md#test-results).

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
