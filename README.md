# iSensei

An open-source on-screen teacher. A second cursor and a short explanation walk you through any Windows app, one step at a time. iSensei points and explains. **You do the clicking.**

Arabic and English are first-class from day one, including right-to-left UI. Bring your own API keys, or run fully local models.

> Status: v0.1 in development. The full loop works on Windows (ask, read the window, two models agree, point); accuracy is being measured on the test bench.
>
> Windows first. OS-specific code sits behind a platform boundary so macOS and Linux can be added later without a rewrite (see [docs/architecture.md](docs/architecture.md)).

## v0.1 goal

Press a hotkey, type a question in Arabic or English, and iSensei points at the right control in the app you are using, with a short explanation. If it is not sure, it says so and does not point. First demo app: LibreOffice Calc.

## Install (Windows 10 or 11)

Download `iSensei_<version>_x64-setup.exe` and run it. It installs for your account only, without administrator rights. On first start, add your API keys in the main window and follow its check for Arabic text reading. Details, including the warning Windows shows for unsigned apps: [docs/installing.md](docs/installing.md).

## Build and run on Windows

One-time setup (administrator PowerShell):

```powershell
winget install --id Git.Git -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --wait"
winget install --id Rustlang.Rustup -e
rustup default stable-msvc
winget install --id OpenJS.NodeJS.LTS -e
winget install --id astral-sh.uv -e
```

WebView2 is already part of Windows 10 (1803+) and 11.

Then, in a normal terminal:

```powershell
git clone https://github.com/HaithamAlMaamari/iSensei.git
cd iSensei
npm install
npm run tauri dev          # opens the iSensei window (first run compiles Rust, a few minutes)
```

Checks, the same ones CI runs:

```powershell
npm run lint; npm test; npm run build                     # frontend
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
cd sidecar; uv sync; uv run ruff check .; uv run mypy; uv run pytest; cd ..
cd bench; uv sync; uv run isensei-bench validate; uv run ruff check .; uv run mypy; uv run pytest; cd ..
```

Installer build (unsigned until binaries are published): `powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1`, then `scripts\test-installer.ps1` to install, reinstall and uninstall it silently. See [docs/packaging.md](docs/packaging.md).

## Repo layout

| Path                                            | What                                                              | Work package |
| ----------------------------------------------- | ----------------------------------------------------------------- | ------------ |
| `src/windows/main/`                             | Main window: setup checks, API keys, models                       | WP9          |
| `src/windows/overlay/`, `src/windows/question/` | Cursor overlay and question box                                   | WP1          |
| `src/i18n/`                                     | Arabic/English strings, RTL                                       | WP6          |
| `src/lib/`                                      | Shared TypeScript helpers                                         | shared       |
| `src-tauri/src/overlay/`                        | Overlay windows, monitors, DPI                                    | WP1          |
| `src-tauri/src/see/`                            | Window capture, UI Automation, OCR                                | WP2          |
| `src-tauri/src/sidecar/`                        | Start sidecar, stdio JSON-RPC client                              | WP3          |
| `src-tauri/src/settings/`                       | Settings commands, first-run OCR check                            | WP9          |
| `scripts/`, `src-tauri/windows/`                | Installer build, installer test, NSIS hooks                       | WP9          |
| `sidecar/`                                      | Python sidecar: model adapter, later docs search and recorder     | WP3, WP4     |
| `bench/`                                        | Pointing test set and test bot (only place automation is allowed) | WP8          |
| `docs/`                                         | Architecture and contributor notes                                | shared       |

See [docs/architecture.md](docs/architecture.md) for how the pieces fit and who owns which file.

## Principles

- **Teach, never automate.** The product never clicks or types for you.
- **Arabic and English** from the first version.
- **Private by default.** Captures one app window only, masks sensitive fields, flags risky steps (delete, send, pay).
- **Lessons store what a target is**, never screen coordinates. Plain, git-friendly files.
- **Bring your own keys**, or use local models.

## Licence

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
