//! Platform boundary for `voice`: play audio and speak with the system's own voice.
//!
//! One file per OS behind [`VoicePlatform`], like `see` and `overlay`. Windows uses
//! WinRT (`Windows.Media.SpeechSynthesis` for the built-in voice and
//! `Windows.Media.Playback` to play). Other OSes report "not supported" for now.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use self::win::Backend;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::Backend;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    Mp3,
    Wav,
}

impl AudioFormat {
    pub fn mime(self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "audio/mpeg",
            AudioFormat::Wav => "audio/wav",
        }
    }
}

/// Encoded audio in memory. Never written to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audio {
    pub bytes: Vec<u8>,
    pub format: AudioFormat,
}

/// A voice installed on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemVoice {
    /// Display name, e.g. "Microsoft Naayf".
    pub name: String,
    /// BCP-47 tag, e.g. "ar-SA".
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceError {
    /// No backend for this OS yet.
    NotSupported,
    /// No installed voice speaks this language (e.g. Arabic speech not added).
    NoVoice(String),
    /// The OS refused (message only, never the text being spoken).
    Os(String),
}

impl VoiceError {
    pub fn code(&self) -> &'static str {
        match self {
            VoiceError::NotSupported => "not_supported",
            VoiceError::NoVoice(_) => "no_voice",
            VoiceError::Os(_) => "failed",
        }
    }
}

impl std::fmt::Display for VoiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VoiceError::NotSupported => write!(f, "speaking isn't supported on this OS yet"),
            VoiceError::NoVoice(lang) => write!(f, "no installed voice speaks '{lang}'"),
            VoiceError::Os(m) => write!(f, "{m}"),
        }
    }
}

pub trait VoicePlatform: Send + Sync {
    /// Short name of the backend, for logs and bug reports.
    fn platform(&self) -> &'static str;

    /// The system's own voices.
    fn system_voices(&self) -> Vec<SystemVoice>;

    /// Play audio, replacing anything still playing. Returns once it has started.
    fn play(&self, audio: Audio) -> Result<(), VoiceError>;

    /// Read `text` with the system voice named `voice`, or, when that is empty or
    /// not installed, the first system voice for `language` (`ar` or `en`).
    fn say(&self, text: &str, language: &str, voice: &str) -> Result<(), VoiceError>;

    /// Stop playing. Does nothing when silent.
    fn stop(&self);
}

/// The backend for the OS this build targets.
pub fn backend() -> Backend {
    Backend::new()
}

/// The voice to use: `wanted` by name if installed, else the first whose
/// language matches `language` (`ar` matches `ar-SA`, `ar-EG`, ...).
pub fn pick_voice<'a>(
    voices: &'a [SystemVoice],
    language: &str,
    wanted: &str,
) -> Option<&'a SystemVoice> {
    let lang = language.to_ascii_lowercase();
    let speaks = |v: &SystemVoice| {
        let tag = v.language.to_ascii_lowercase();
        tag == lang || tag.starts_with(&format!("{lang}-"))
    };
    let wanted = wanted.trim();
    voices
        .iter()
        .find(|v| !wanted.is_empty() && v.name == wanted && speaks(v))
        .or_else(|| voices.iter().find(|v| speaks(v)))
}
