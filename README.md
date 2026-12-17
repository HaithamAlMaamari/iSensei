# Hi, this is iSensei.

An AI teacher for Windows that points at the button you need and tells you what it does, in English or Arabic. It never clicks for you, so you actually learn.

![iSensei pointing at controls in LibreOffice Calc, Paint and Calculator](docs/media/demo.gif)

**[Download for Windows](https://github.com/HaithamAlMaamari/iSensei/releases/latest)** · free and open source (Apache-2.0)

## Get started

1. Download `iSensei_<version>_x64-setup.exe` from [Releases](https://github.com/HaithamAlMaamari/iSensei/releases/latest) and run it. No administrator rights needed. The build is not signed yet, so if Windows says "Windows protected your PC", choose **More info**, then **Run anyway**.
2. Follow the short setup in the window that opens: paste an Anthropic API key and a Google Gemini API key, and iSensei tests each one.
3. Open any app, press **Ctrl+Shift+Space** and type your question.

Full guide: [docs/installing.md](docs/installing.md).

## What makes it different

- **Windows native.**
- **English and Arabic**, with a full right-to-left interface.
- **Says "I'm not sure" instead of guessing.** Two models from different companies must agree before it points. On our LibreOffice Calc test (213 questions per language) it was right 96.2% of the time in English and 93.0% in Arabic, and pointed wrong once in 426 questions. On Paint, Calculator, Windows Settings and LibreOffice Writer (351 questions per language) it was right 97.2% in English and 95.4% in Arabic, and pointed wrong 6 times in 702. Part of that answer key was corrected after a first run and checked again independently, and Arabic questions on the Windows apps were asked with Windows in English. Details: [bench/](bench/README.md).
- **Private.** It sees only the window you ask about, hides passwords and card numbers before anything leaves your PC, and uses your own keys. Details: [docs/privacy.md](docs/privacy.md).

## Limits

v0.1 is Windows 10 and 11 only, takes typed questions only, and can't see apps running as administrator. A question costs about 4 US cents with the default models.

Recorded lessons (on `main`, not yet in a release) are a preview: in our lesson test they pointed wrong 0 times in 275 cases, but pointed when they should only 89.8% of the time in English and 85.1% in Arabic, and a lesson recorded with the app in one language often says "not sure" on the other. Details: [docs/lessons.md](docs/lessons.md).

## Roadmap

macOS, voice questions and answers, company docs, better recorded lessons, and an API so other tools can build iSensei in.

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

Windows releases are to be signed through SignPath Foundation: free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). Who builds, reviews and approves signed releases: [docs/code-signing-policy.md](docs/code-signing-policy.md).

## Credits

Inspired by [Clicky](https://github.com/farzaa/clicky). Borrowed MIT code is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Licensed under Apache-2.0.
