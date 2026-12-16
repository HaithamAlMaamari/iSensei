//! Spoken explanations (v0.1.3): say the answer that is already on screen.
//!
//! The question box sends the words it shows; the sidecar picks the voice and
//! fetches cloud audio (Azure by default, ElevenLabs optional, the user's own key),
//! or says to use the system's built-in voice (no key, local-only mode, or the
//! cloud voice failed). Playback and the built-in voice are OS code, behind
//! [`platform::VoicePlatform`]. It only speaks; it never clicks or types.

pub mod commands;
pub mod platform;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{App, AppHandle, Manager};

use crate::sidecar::SidecarState;
use platform::{Audio, AudioFormat, VoiceError, VoicePlatform};

/// A cloud voice answers in well under this; the sidecar's own timeout is 20 s.
pub const VOICE_TIMEOUT: Duration = Duration::from_secs(25);

/// Why nothing was said: a machine code for the wording, and the detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoiceFailure {
    pub code: String,
    pub message: String,
}

impl VoiceFailure {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<VoiceError> for VoiceFailure {
    fn from(e: VoiceError) -> Self {
        Self::new(e.code(), e.to_string())
    }
}

/// What was said, for the settings screen: which engine, and why a cloud voice
/// was skipped (`fallback`, with the same error codes as the models).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spoken {
    pub engine: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Value>,
}

pub struct VoiceState {
    /// Bumped by each new answer and by stop; audio for an older one is dropped.
    generation: AtomicU64,
    backend: Box<dyn VoicePlatform>,
}

impl Default for VoiceState {
    fn default() -> Self {
        Self::with_backend(Box::new(platform::backend()))
    }
}

impl VoiceState {
    pub fn with_backend(backend: Box<dyn VoicePlatform>) -> Self {
        Self {
            generation: AtomicU64::new(0),
            backend,
        }
    }

    /// Stop whatever is playing and start a new answer.
    pub fn begin(&self) -> u64 {
        self.backend.stop();
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn is_current(&self, id: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == id
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.backend.stop();
    }

    pub fn backend(&self) -> &dyn VoicePlatform {
        self.backend.as_ref()
    }
}

/// Called once at startup from [`crate::run`].
pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(VoiceState::default());
    Ok(())
}

/// Stop speaking (a new question, Esc, or the pointer went away).
pub fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<VoiceState>() {
        state.stop();
    }
}

/// Play the sidecar's `voice.speak` / `voice.test` reply: cloud audio, or the
/// built-in voice reading the cleaned text.
pub fn play_reply(backend: &dyn VoicePlatform, reply: &Value) -> Result<Spoken, VoiceFailure> {
    let engine = reply["engine"].as_str().unwrap_or_default().to_string();
    let fallback = reply.get("fallback").cloned();
    match engine.as_str() {
        "off" => {}
        "builtin" => {
            let text = reply["text"].as_str().unwrap_or_default();
            let language = reply["language"].as_str().unwrap_or("en");
            let voice = reply["voice"].as_str().unwrap_or_default();
            backend.say(text, language, voice)?;
        }
        "azure" | "elevenlabs" => {
            let format = match reply["format"].as_str() {
                Some("mp3") => AudioFormat::Mp3,
                Some("wav") => AudioFormat::Wav,
                _ => return Err(VoiceFailure::new("bad_response", "unknown audio format")),
            };
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(reply["audio"].as_str().unwrap_or_default())
                .map_err(|_| VoiceFailure::new("bad_response", "audio is not base64"))?;
            backend.play(Audio { bytes, format })?;
        }
        _ => return Err(VoiceFailure::new("bad_response", "unknown voice engine")),
    }
    Ok(Spoken { engine, fallback })
}

/// Say `text` (the answer as shown) in `language`. Blocks until playback starts.
pub fn say(app: &AppHandle, text: &str, language: Option<&str>) -> Result<Spoken, VoiceFailure> {
    let state = app.state::<VoiceState>();
    let id = state.begin();
    let reply = app
        .state::<SidecarState>()
        .call(
            "voice.speak",
            json!({"text": text, "language": language}),
            VOICE_TIMEOUT,
        )
        .map_err(|e| VoiceFailure::new(&crate::ask::flow::error_code(&e), e.to_string()))?;
    if !state.is_current(id) {
        // A newer answer, or stop, came in while the audio was fetched.
        return Ok(Spoken {
            engine: "off".into(),
            fallback: None,
        });
    }
    play_reply(state.backend(), &reply)
}

#[cfg(test)]
mod tests;
