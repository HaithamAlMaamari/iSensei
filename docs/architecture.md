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
4. Sidecar asks the model to answer and pick one box number, or "none".
5. Overlay points and explains, or says it is not sure and does not point. Risky steps get a warning.

Locator order: UI Automation, then on-screen text, then vision. Answer order: recorded lesson, then docs, then model knowledge labelled as a best guess.

## Ownership, to keep parallel work from colliding

Each work package edits its own folders. Shared files take one-line additions only.

| Owner       | Owns                                                                      | May add a line to                                                                          |
| ----------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| WP1 overlay | `src/windows/overlay/`, `src/windows/question/`, `src-tauri/src/overlay/` | `vite.config.ts` inputs, `tauri.conf.json` windows, `capabilities/`, `lib.rs` command list |
| WP2 see     | `src-tauri/src/see/`                                                      | `Cargo.toml` (`cfg(windows)` deps), `lib.rs` command list                                  |
| WP3 sidecar | `sidecar/`, `src-tauri/src/sidecar/`                                      | `Cargo.toml`, `lib.rs` command list, `tauri.conf.json` `bundle.externalBin`                |
| WP6 i18n    | `src/i18n/`                                                               | window components (string lookups)                                                         |
| WP8 bench   | `bench/`                                                                  | CI workflow (new job)                                                                      |

Shared: `src/lib/`, `src-tauri/src/lib.rs`, `package.json`, `.github/`. Keep changes there small and rebase often.

## Process model

- The Tauri core is per-monitor-v2 DPI aware; all rectangles are physical pixels.
- The sidecar is a child process with stdin/stdout pipes. No local network port is ever opened.
- API keys live in Windows Credential Manager, never in files or logs.
