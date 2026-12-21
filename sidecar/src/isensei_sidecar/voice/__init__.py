"""Spoken explanations (v0.1.3): read the answer that is already shown aloud.

The sidecar picks the voice and fetches audio from a cloud voice (Azure by
default, ElevenLabs optional) with the user's own key. With no cloud key, in
local-only mode, or when the cloud voice fails, it tells the app to use the
system's built-in voice, which the Tauri core speaks without any network.
It only speaks; it never clicks or types.
"""

from isensei_sidecar.voice.config import VoiceConfig, load_voice_config
from isensei_sidecar.voice.speaker import Speaker

__all__ = ["Speaker", "VoiceConfig", "load_voice_config"]
