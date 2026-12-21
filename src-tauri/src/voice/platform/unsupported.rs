//! Placeholder for OSes without a voice backend yet (macOS, Linux). It compiles,
//! so the app still builds there; answers are shown but not spoken.

use super::{Audio, SystemVoice, VoiceError, VoicePlatform};

#[derive(Default)]
pub struct Backend;

impl Backend {
    pub fn new() -> Self {
        Backend
    }
}

impl VoicePlatform for Backend {
    fn platform(&self) -> &'static str {
        "unsupported"
    }

    fn system_voices(&self) -> Vec<SystemVoice> {
        Vec::new()
    }

    fn play(&self, _audio: Audio) -> Result<(), VoiceError> {
        Err(VoiceError::NotSupported)
    }

    fn say(&self, _text: &str, _language: &str, _voice: &str) -> Result<(), VoiceError> {
        Err(VoiceError::NotSupported)
    }

    fn stop(&self) {}
}
