# Packaging (WP9)

How the Windows installer is built and tested, and what signing will need.

## What the installer holds

| File in the install folder | From                                                                    |
| -------------------------- | ----------------------------------------------------------------------- |
| the app (`isensei.exe`)    | the Tauri app, release build                                            |
| `isensei-sidecar.exe`      | the Python sidecar, PyInstaller one-folder build (`bundle.externalBin`) |
| `sidecar-runtime\`         | the sidecar's Python runtime and packages (`bundle.resources`)          |
| `uninstall.exe`            | NSIS                                                                    |

The installer is NSIS (`bundle.targets = ["nsis"]`), per user (`installMode = currentUser`, no admin), English and Arabic, and embeds the WebView2 bootstrapper (`webviewInstallMode = embedBootstrapper`), which runs only if WebView2 is missing.

The sidecar is one-folder, not one-file: it starts faster, never unpacks itself into `%TEMP%`, and antivirus tools flag it less. The exe finds `sidecar-runtime\` next to itself (PyInstaller `contents_directory`).

`bundle.externalBin` and `bundle.resources` live in `src-tauri/tauri.installer.conf.json`, merged in only for installer builds. Dev builds and CI's other jobs need no packaged sidecar; in a debug build the app runs the sidecar with `uv` from `sidecar/` instead (`src-tauri/src/sidecar/process.rs`).

`src-tauri/windows/installer-hooks.nsh` stops a running sidecar before install and uninstall, deletes `sidecar-runtime\` before copying the new one so a reinstall or upgrade never mixes old and new files, and, when the user asks to delete app data, removes `%APPDATA%\iSensei` (the models file) and the API keys in Credential Manager (targets `iSensei` and `<name>@iSensei`, as the keyring library writes them). A plain uninstall keeps both.

## Build

On Windows with Node 22+, Rust stable (MSVC) and uv:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

It builds the sidecar, smoke-tests it (no real API calls: every provider points at a closed local port), copies it into `src-tauri\binaries\` (ignored by git) under Tauri's target-triple name, and runs `tauri build` with the installer config. Output: `src-tauri\target\release\bundle\nsis\iSensei_<version>_x64-setup.exe`.

## Test

```powershell
powershell -ExecutionPolicy Bypass -File scripts\test-installer.ps1
```

Installs silently (`/S`), checks the files and the Installed apps entry, smoke-tests the installed sidecar, plants a stray file in `sidecar-runtime\` and reinstalls to prove the folder is replaced whole, then uninstalls silently and checks nothing is left. CI runs both scripts in the `installer` job on every pull request and uploads the installer as a build artifact (kept 14 days).

A clean-install check on a fresh Windows 11 (VM or Windows Sandbox) is still done by hand before a release: see the steps in the WP9 pull request.

## Release

Write the notes in `docs/releases/v<version>.md`, make sure `tauri.conf.json` has that version, then run the **Release** workflow (Actions > Release > Run workflow, version e.g. `0.1.0`). It builds and tests the installer like CI does and creates a draft release `v<version>` with the installer and a `.sha256` file attached. Check the draft, then publish it by hand; publishing creates the tag.

## Signing (deferred)

v0.1 builds are unsigned. Before binaries are published:

- **Get a certificate.** Options: Azure Artifact Signing (formerly Trusted Signing; low monthly cost, identity validation, only open to some countries and entity types, so check eligibility first), an OV code-signing certificate from a CA (the key must live on a hardware token or cloud HSM), or SignPath Foundation's free signing for open-source projects (applied for in December 2026 and not accepted). EV certificates no longer skip SmartScreen's reputation building, so OV or Artifact Signing is enough.
- **Sign every executable**, not just the installer: the app, `isensei-sidecar.exe`, the uninstaller and the installer. Tauri does this with `bundle.windows.signCommand` (or `certificateThumbprint` for a local certificate) and always add a timestamp server so signatures outlive the certificate.
- **Sign the sidecar's own files** in `sidecar-runtime\` (`.pyd` and `.dll` files without a signature) in `build-installer.ps1`, before `tauri build` packs them. Smart App Control on Windows 11 checks DLLs as well as the exe.
- **Keep secrets out of the repo.** Signing runs in CI from repository secrets (or the signing service's own CI), never from a key file in the tree.
- Expect SmartScreen warnings to fade only as signed downloads build reputation.

## App icon

The icons in `src-tauri/icons/` are drawn from two sources: `icon.svg` for 48 px and up, and `icon-small.svg`, a bolder drawing that stays legible at 16 to 32 px. To redraw them:

```sh
npx tauri icon src-tauri/icons/icon.svg -o src-tauri/icons          # all sizes (delete the android/, ios/ and 64x64.png it adds)
npx tauri icon src-tauri/icons/icon-small.svg -o small -p 16,24,32  # small sizes
npx tauri icon src-tauri/icons/icon.svg -o big -p 48,64,256
magick small/16x16.png small/24x24.png small/32x32.png big/48x48.png big/64x64.png big/256x256.png src-tauri/icons/icon.ico
```

Then copy `small/32x32.png` over `src-tauri/icons/32x32.png`, and use `icon-small.svg` for `Square30x30Logo.png` and `Square44x44Logo.png` (run the first command on it into a scratch folder).
