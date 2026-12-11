# Installing iSensei on Windows

iSensei v0.1 runs on Windows 10 (1803 or later) and Windows 11, 64-bit.

## Install

1. Download `iSensei_<version>_x64-setup.exe`.
2. Run it. It installs for your account only, into `%LOCALAPPDATA%\iSensei`, and needs no administrator rights. The installer is in English or Arabic; pick one at the start.
3. If WebView2 is missing (rare on current Windows), the installer adds it. That step needs an internet connection.

### "Windows protected your PC"

v0.1 builds are not code-signed yet, so Windows SmartScreen may stop the installer. Choose **More info**, then **Run anyway**. Your browser may also ask whether to keep the download. Only do this for a file you downloaded from the project's own releases page.

On a PC with **Smart App Control** turned on (Windows 11), unsigned apps are blocked and there is no "Run anyway". v0.1 cannot run there until builds are signed (see [packaging.md](packaging.md)).

## First start

The main window opens with a short setup check:

- **Arabic text reading.** iSensei reads Arabic on screen with the Windows OCR language pack. If it is missing, the window says so and offers two ways to add it. Both need administrator rights, so iSensei never does it for you:
  - Settings > Time & language > Language & region > Add a language > Arabic (keep its optional features on), or
  - in PowerShell as administrator: `Add-WindowsCapability -Online -Name "Language.OCR~~~ar-SA~0.0.1.0"`

  Then choose **Check again**, or restart iSensei.

- **API keys.** Paste a key for each model you use and choose **Save**. Keys go to Windows Credential Manager (under "iSensei"); they are never written to a file or log. The defaults need an Anthropic key (Picker) and a Google Gemini key (Checker). The H Company key (Fallback) and OpenAI key are optional.
- **Models.** Change which provider and model plays each role, and turn on **Local models only** if nothing may leave the computer. **Test** sends a one-line question to check the key, the credit and the model name; it costs a fraction of a cent.

Then press **Ctrl+Shift+Space** in any app and type your question. If a key is missing, rejected or out of credit, the answer says so and offers **Open Settings**.

Closing the main window keeps iSensei running in the background. Use **Quit iSensei** in the main window to stop it.

## Upgrade

Run the newer installer. It closes iSensei if it is running and replaces the app and its helper whole. Your keys and model settings stay.

## Uninstall

Settings > Apps > Installed apps > iSensei > Uninstall. Tick **Delete the application data** to also remove your model settings (`%APPDATA%\iSensei`) and the app's own data.

API keys stay in Windows Credential Manager after uninstalling, so a reinstall finds them. To remove them, either choose **Remove** next to each key in iSensei before uninstalling, or open Control Panel > Credential Manager > Windows Credentials and remove the entries for "iSensei".
