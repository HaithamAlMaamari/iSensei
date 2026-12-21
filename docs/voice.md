# Spoken explanations (v0.1.3)

When iSensei points, it reads the answer aloud in the question's language: the
same words the bubble shows, plus any delete, send or pay warning. Plain answers
in the question box are read too. Nothing extra is said, and iSensei still never
clicks or types.

## Voices

| Voice                 | Key                         | Notes                                                                                                                                                                                  |
| --------------------- | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The computer's own    | none                        | Windows voices (WinRT `SpeechSynthesizer`). Works offline. Arabic needs Arabic added in Language & region with its speech feature.                                                     |
| Azure AI Speech       | `azure-speech` and a region | Default cloud voice. Neural voices; defaults `en-US-AndrewMultilingualNeural` and `ar-AE-HamdanNeural`, picked from a dropdown of other voices. Free tier: 500,000 characters a month. |
| ElevenLabs (optional) | `elevenlabs`                | Model `eleven_multilingual_v2`, one voice ID per language. No Arabic default: until an Arabic voice ID is set, Arabic uses the computer's voice.                                       |

**Automatic** (the default) uses Azure when its key and region are saved, else
ElevenLabs when its key is saved, else the computer's voice. If a cloud voice
fails (wrong key, no credit, offline, or no answer within 5 seconds), that
answer is read with the computer's voice instead, and the settings screen's
test shows why. If nothing on the computer can read the answer's language
(for example Arabic on English Windows with no cloud key), the answer says so
once per run with a way to fix it, and setup's last page says so too. Local-only mode always
uses the computer's voice.

Keys live in the OS keychain like the model keys (Windows Credential Manager,
service `iSensei`). The settings live in `voice.toml` beside `models.toml`
(`%APPDATA%\iSensei\` on Windows): on or off, engine, Azure region and voice
names, never keys. `ISENSEI_VOICE_CONFIG` points at another file.

## Set up Azure

1. In the [Azure portal](https://portal.azure.com/#create/Microsoft.CognitiveServicesSpeechServices), create a **Speech** resource. The free (F0) tier is enough to try it.
2. Open the resource's **Keys and Endpoint** page and copy **Key 1** and the **Location/Region** (for example `uaenorth`). "UAE North" works too; iSensei turns it into `uaenorth`.
3. In iSensei's main window, under **Voice**, enter the region, paste the key and press **Save and test**. The key is tried with a short sentence first and saved only if Azure accepts it.

## Choosing a voice

The voice boxes suggest Azure voices to try (Ava, Andrew, Emma and Brian in
English; Fatima, Hamdan, Zariyah, Hamed, Aysha and others in Arabic), and any
other Azure voice name can be typed. Press **Test English** or **Test Arabic**
to hear one before saving.

## How it works

1. The question box turns the answer into text with the same lines the bubble
   shows: the words, any delete, send or pay warning, and "less sure"
   (`src/windows/question/speech.ts`), and calls `voice_say`.
2. The sidecar's `voice.speak` cleans the text (direction marks, markdown,
   Arabic-Indic digits become Western digits), chooses the voice, and returns
   MP3 audio from the cloud voice or says to use the computer's voice.
3. The Tauri core plays it (`src-tauri/src/voice/`, OS code in `platform/`).
   A new question, Esc, the hotkey, the pointer hiding, or the pointed window
   closing stops it.

Recent cloud audio is kept in memory (32 answers) so asking again costs nothing.
Audio is never written to disk.
