<p align="right"><a href="README.ar.md">العربية</a></p>

# Hi, this is iSensei.

An AI teacher for Windows that points at the button you need and tells you what it does, in English or Arabic. It never clicks for you, so you actually learn.

<!-- DEMO PLACEHOLDER: replace docs/media/demo.gif with the real recording before launch. -->

![iSensei pointing at a control in LibreOffice Calc](docs/media/demo.gif)

**[Download for Windows](https://github.com/HaithamAlMaamari/iSensei/releases/latest)** · free and open source (Apache-2.0)

## Get started

1. Download `iSensei_<version>_x64-setup.exe` from [Releases](https://github.com/HaithamAlMaamari/iSensei/releases/latest) and run it. It installs for your account only, no administrator rights needed. The build is not signed yet, so Windows may show "Windows protected your PC": choose **More info**, then **Run anyway**.
2. In the window that opens, paste an Anthropic API key and a Google Gemini API key and choose **Save**. Keys stay in Windows Credential Manager.
3. Open any app, press **Ctrl+Shift+Space** and type your question, for example "how do I freeze the top row?"

The full guide, including Arabic text reading and uninstalling, is in [docs/installing.md](docs/installing.md).

## What's different

- **Native on Windows.** Made for Windows 10 and 11 from day one.
- **Arabic and English.** Ask in either language. The Arabic interface is fully right to left and reads like natural Arabic, not a translation.
- **It says "I'm not sure".** Two models from different companies must agree on the same control before it points. If they don't, it tells you so instead of guessing.
- **Private by design.** It looks at the one window you are using, hides passwords, card numbers and keys before anything leaves your PC, and warns you before steps that delete, send or pay.

## How it works

1. You press the hotkey and type a question.
2. iSensei captures only the app window in front and reads its controls through Windows UI Automation and on-screen text.
3. It numbers the controls on that screenshot. Claude Opus 5.5 and Gemini 3.6 Flash each pick a number on their own. If they pick different controls, both look again, close up, at just those controls.
4. If they agree, a second cursor flies to the control and explains it. If not, it says it isn't sure and does not point.

More detail: [docs/architecture.md](docs/architecture.md).

## Accuracy

Measured on our test set of 209 questions per language, asked on recorded screens of LibreOffice Calc (English questions on English Calc, Arabic questions on Arabic Calc), with the default models, in December 2026:

| Questions | Right | Wrong point | Said "not sure" |
| --------- | ----- | ----------- | --------------- |
| English   | 96.7% | 0%          | 3.3%            |
| Arabic    | 94.3% | 0.5% (1)    | 5.3%            |

"Right" includes the questions with no answer on screen, where the right move is not to point. These numbers are for Calc only; other apps have not been measured yet. With about 200 questions per language, one wrong point is too few to prove the wrong rate stays under 2% everywhere. The test set, scorer and how to rerun it are in [bench/](bench/README.md).

## Privacy

- It captures one app window, only when you ask, and keeps it in memory. Nothing is saved to disk.
- Password managers, Windows sign-in prompts and private browser windows are never read.
- Passwords, card numbers, IBANs, API keys and similar values are hidden from both the text and the image before a model sees them.
- Your questions and the window go only to the model providers you chose, with your own keys. There is no iSensei server.
- Turn on **Local models only** to keep everything on your PC with Ollama or LM Studio.

Details and known gaps: [docs/privacy.md](docs/privacy.md).

## Limits (v0.1)

- Windows 10 (1803+) and 11, 64-bit only.
- Typed questions only. Answers are text, not voice.
- It cannot see windows running as administrator, or apps inside remote desktop.
- Answers come from the models' general knowledge and are labelled as a best guess. Recorded lessons and company docs are not in yet.
- Uses your own API keys. With the default models a question cost about 4 US cents in our test runs.
- Local models work, but their accuracy has not been measured yet.
- The installer is not code-signed, so PCs with Smart App Control turned on will block it.

## Roadmap

- **macOS**, then Linux. OS-specific code already sits behind a platform boundary.
- **Voice**: ask out loud and hear the answer, in Arabic and English.
- **Recorded lessons**: do a task once and iSensei teaches it step by step to others.
- **Company docs**: answers from your own manuals and procedures.
- **An API** so other apps and tools can build iSensei in. Not available yet.

Ideas and votes are welcome in [Issues](https://github.com/HaithamAlMaamari/iSensei/issues).

## Build from source

You need Windows 10 or 11. One-time setup, in an administrator PowerShell:

```powershell
winget install --id Git.Git -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --wait"
winget install --id Rustlang.Rustup -e
rustup default stable-msvc
winget install --id OpenJS.NodeJS.LTS -e
winget install --id astral-sh.uv -e
```

Then, in a normal terminal:

```powershell
git clone https://github.com/HaithamAlMaamari/iSensei.git
cd iSensei
npm install
npm run tauri dev          # first run compiles Rust, a few minutes
```

Checks, the same ones CI runs:

```powershell
npm run lint; npm test; npm run build                     # frontend
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
cd sidecar; uv sync; uv run ruff check .; uv run mypy; uv run pytest; cd ..
cd bench; uv sync; uv run isensei-bench validate; uv run ruff check .; uv run mypy; uv run pytest; cd ..
```

Build the installer with `powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1`. See [docs/packaging.md](docs/packaging.md).

Where things live: [docs/architecture.md](docs/architecture.md).

## Contributing

Bug reports, Arabic wording fixes and test questions for new apps are all welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. The one rule that never bends: the product points and explains, it never clicks or types for you.

## Credits

Inspired by [Clicky](https://github.com/farzaa/clicky). Parts of the overlay and window reading are adapted from MIT-licensed code in [OpenClicky](https://github.com/prasanthsasikumar/openclicky) and [ClickyX](https://github.com/unn-Known1/clickyX). Every borrowed file is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
