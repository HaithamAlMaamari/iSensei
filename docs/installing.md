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

The main window opens with a short setup that walks you through the two API keys iSensei needs:

1. **Anthropic (Claude)** for the Picker, which chooses the control to point at.
2. **Google (Gemini)** for the Checker, which confirms it. iSensei points only when both agree.

For each key, **Open the key page** takes you to the company's site. Create a key, paste it, and choose **Save and test**. iSensei first sends a one-line test question with the new key (a fraction of a cent), then saves it to Windows Credential Manager (under "iSensei"; never a file or log). If the company rejects the key, it isn't saved and any key saved before is kept. If the test fails, it says why and what to do: a mistyped or deleted key, no credit on the account, no internet, or a key from the wrong company pasted in the wrong box.

The last step tests both keys again and says you're ready only when both models answer.

You can choose **Set up later** or **Use local models instead**. Setup opens again at the next start until it is finished, and whenever a required key goes missing. **Run setup again** in the main window reopens it any time. When both models run on your computer there is no key to add, so setup doesn't open.

The main window has a side menu for its sections:

- **Before you start** (Arabic text reading). iSensei reads Arabic on screen with the Windows OCR language pack. If it is missing, the window says so and offers two ways to add it. Both need administrator rights, so iSensei never does it for you:
  - Settings > Time & language > Language & region > Add a language > Arabic (keep its optional features on), or
  - in PowerShell as administrator: `Add-WindowsCapability -Online -Name "Language.OCR~~~ar-SA~0.0.1.0"`

  Then choose **Check again**, or restart iSensei.

- **API keys.** Change or remove a key. A key is tested as soon as it is saved. The H Company key (Fallback) and OpenAI key are optional.
- **Models.** Change which provider and model plays each role, and turn on **Local models only** if nothing may leave the computer. **Test** checks one role's key, credit and model name.
- **Recorded lessons** (preview). Record a task once so iSensei can teach it step by step: [lessons.md](lessons.md).
- **Company docs** (preview). Point iSensei at your team's how-to pages: [company-docs.md](company-docs.md).
- **Voice.** Turn reading answers aloud on or off and pick a voice for each language: [voice.md](voice.md).

Then press **Ctrl+Shift+Space** in any app and type your question. If another program already uses that shortcut, iSensei uses **Ctrl+Shift+F7** instead; **Before you start** names the one that works. If a key is missing or rejected, the answer says so and offers **Open setup**; if an account is out of credit or a model name is wrong, it offers **Open Settings**.

Closing the main window keeps iSensei running in the background. Use **Quit iSensei** at the bottom of the side menu to stop it.

## Upgrade

Run the newer installer. It closes iSensei if it is running and replaces the app and its helper whole. Your keys and model settings stay.

## Uninstall

Settings > Apps > Installed apps > iSensei > Uninstall. Tick **Delete the application data** to also remove your model settings (`%APPDATA%\iSensei`), the app's own data and your API keys in Windows Credential Manager.

Without that tick, your keys and settings stay, so a reinstall finds them. To remove keys by hand, choose **Remove** next to each key in iSensei, or open Control Panel > Credential Manager > Windows Credentials and remove the entries ending in "iSensei".
