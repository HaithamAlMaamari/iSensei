# Architecture (v0.1)

```
Question box (React) ──► Tauri core (Rust) ──► Python sidecar (stdio JSON-RPC)
                           │  see: capture one window,      │  brain: model adapter
                           │  UI Automation, Windows OCR    │  (OpenAI-compatible, Anthropic,
                           │  overlay: windows, DPI         │   Gemini, Ollama, LM Studio)
                           ▼
                   Overlay (React): cursor flies to the chosen control and explains
```

How a question becomes a pointer:

1. Hotkey opens the question box; the user types in Arabic or English.
2. Core captures only the foreground app window, reads its UI Automation tree, runs OCR.
3. Core builds numbered candidate boxes ("set of marks"); password fields are masked.
4. Privacy gate (WP7, `docs/privacy.md`): private apps are not read; secrets are hidden in text and painted over in the image.
5. Sidecar scrubs the text once more (and refuses cloud models in local-only mode), then asks the model to answer and pick one box number, or "none".
6. Overlay points and explains, or says it is not sure and does not point. Risky steps get a warning.

Locator order: UI Automation, then on-screen text, then vision. Answer order: recorded lesson, then docs, then model knowledge labelled as a best guess.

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
| `src-tauri/src/voice/`                          | Read answers aloud: playback and the computer's voice             | v0.1.3       |
| `src-tauri/src/record/`                         | Lesson recorder: watches clicks and shortcuts (listen only)       | Lessons      |
| `src-tauri/src/docs/`                           | Company docs: lists the how-to pages for the main window          | Docs         |
| `scripts/`, `src-tauri/windows/`                | Installer build, installer test, NSIS hooks                       | WP9          |
| `sidecar/`                                      | Python sidecar: model adapter, lessons, docs search               | WP3, WP4     |
| `bench/`                                        | Pointing test set and test bot (only place automation is allowed) | WP8          |
| `docs/`                                         | Architecture and contributor notes                                | shared       |

## Ownership, to keep parallel work from colliding

Each work package edits its own folders. Shared files take one-line additions only.

| Owner        | Owns                                                                                                                                                                                                       | May add a line to                                                                                                                       |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| WP1 overlay  | `src/windows/overlay/`, `src/windows/question/`, `src-tauri/src/overlay/` (OS code in `platform/`)                                                                                                         | `vite.config.ts` inputs, `tauri.conf.json` windows, `capabilities/`, `lib.rs` command list                                              |
| WP2 see      | `src-tauri/src/see/`                                                                                                                                                                                       | `Cargo.toml` (`cfg(windows)` deps), `lib.rs` command list                                                                               |
| WP3 sidecar  | `sidecar/`, `src-tauri/src/sidecar/`                                                                                                                                                                       | `Cargo.toml`, `lib.rs` command list, `tauri.conf.json` `bundle.externalBin`                                                             |
| WP4 point    | `sidecar/src/isensei_sidecar/point/`                                                                                                                                                                       | `sidecar/.../methods.py` method list                                                                                                    |
| WP5 ask      | `src-tauri/src/ask/`, `src/windows/question/outcome.ts`, `src/windows/overlay/note.ts`                                                                                                                     | `lib.rs` command list, hotkey handler, overlay `FlightEvent.note`                                                                       |
| WP6 i18n     | `src/i18n/`                                                                                                                                                                                                | window components (string lookups)                                                                                                      |
| WP7 privacy  | `src-tauri/src/privacy/`, `sidecar/src/isensei_sidecar/privacy.py`, `docs/privacy.md`                                                                                                                      | one hook each in `see::read_window` and `Brain.ask`                                                                                     |
| WP8 bench    | `bench/`                                                                                                                                                                                                   | CI workflow (new job)                                                                                                                   |
| Lessons      | `src-tauri/src/record/` (OS code in `platform/`), `sidecar/src/isensei_sidecar/lessons/`, `src/windows/main/lessons.tsx`, `src/windows/main/recording.ts`, `docs/lessons.md`, `bench/pointing/lessons/`    | `lib.rs` command list, `methods.py` method list, `see` `element_at`, `Decision.source`/`lesson`                                         |
| v0.1.3 voice | `src-tauri/src/voice/` (OS code in `platform/`), `sidecar/src/isensei_sidecar/voice/`, `src/windows/question/speech.ts`, `src/windows/main/voice.ts`, `src/windows/main/voicesection.tsx`, `docs/voice.md` | `lib.rs` command list, `Cargo.toml` (`cfg(windows)` features), sidecar `methods.py`, main window section, question box `voice_say` call |
| Docs         | `src-tauri/src/docs/`, `sidecar/src/isensei_sidecar/docs/`, `src/windows/main/docs.tsx`, `docs/company-docs.md`, `bench/pointing/docs/`                                                                    | `lib.rs` command list, `methods.py` method list, `PointRequest.context`, `Decision.source`/`doc`                                        |
| WP9 package  | `src/windows/main/`, `src-tauri/src/settings/` (OS code in `platform.rs`), `scripts/`, `src-tauri/windows/`, `sidecar/packaging/`, `tauri.installer.conf.json`                                             | `tauri.conf.json` bundle, CI workflow (new job), sidecar `models.save`                                                                  |

Shared: `src/lib/`, `src-tauri/src/lib.rs`, `package.json`, `.github/`. Keep changes there small and rebase often.

## Platform boundary (macOS and Linux later)

v0.1 ships on Windows only, but the code is laid out so other OSes are an addition, not a rebuild.

- **OS-specific code lives only in `platform/` folders** (and `src-tauri/src/settings/platform.rs`, which opens the OS language settings): `src-tauri/src/see/platform/`, `src-tauri/src/overlay/platform/`, `src-tauri/src/record/platform/` and `src-tauri/src/voice/platform/`. Each has one file per OS (`win.rs` now; `mac.rs`, `linux.rs` later) behind a trait (`WindowReader`, `OverlayPlatform`, `InputWatcher`, `VoicePlatform`). `unsupported.rs` keeps other OSes compiling.
- **Above the boundary, use plain types only**: candidates (name, control type, nearby text, rectangle in physical pixels), monitors, images. No `windows` crate types, HWNDs or UIA objects leak out of `platform/`.
- **Windows-only crates** go under `[target.'cfg(windows)'.dependencies]` in `Cargo.toml`.
- **Cross-platform by default**: the React UI, the Python sidecar, the brain, the lesson format and the test set must not assume Windows. For API keys use the OS keychain through a cross-platform library (Credential Manager on Windows, Keychain on macOS, Secret Service on Linux).
- **CI guards it**: a Linux job builds the Rust core and runs its tests (macOS joins when the macOS port starts), so a Windows-only call outside `platform/` fails the build.

Rough mapping for later: UI Automation ↔ macOS Accessibility (AXUIElement) ↔ Linux AT-SPI; Windows.Graphics.Capture ↔ ScreenCaptureKit ↔ PipeWire portal; Windows.Media.Ocr ↔ Apple Vision ↔ RapidOCR.

## Process model

- The Tauri core is per-monitor-v2 DPI aware; all rectangles are physical pixels.
- The sidecar is a child process with stdin/stdout pipes. No local network port is ever opened.
- API keys live in the OS keychain (Windows Credential Manager in v0.1), never in files or logs.
