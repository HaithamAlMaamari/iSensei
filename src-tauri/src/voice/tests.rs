use std::sync::Mutex;

use serde_json::json;

use super::platform::{Audio, AudioFormat, SystemVoice, VoiceError, VoicePlatform, pick_voice};
use super::*;

/// Records what it was asked to do instead of making a sound.
#[derive(Default)]
struct FakeVoice {
    log: Mutex<Vec<String>>,
    no_arabic: bool,
}

impl FakeVoice {
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

impl VoicePlatform for FakeVoice {
    fn platform(&self) -> &'static str {
        "fake"
    }
    fn system_voices(&self) -> Vec<SystemVoice> {
        Vec::new()
    }
    fn play(&self, audio: Audio) -> Result<(), VoiceError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("play {} {:?}", audio.bytes.len(), audio.format));
        Ok(())
    }
    fn say(&self, text: &str, language: &str, voice: &str) -> Result<(), VoiceError> {
        if self.no_arabic && language == "ar" {
            return Err(VoiceError::NoVoice(language.into()));
        }
        self.log
            .lock()
            .unwrap()
            .push(format!("say [{language}] [{voice}] {text}"));
        Ok(())
    }
    fn stop(&self) {
        self.log.lock().unwrap().push("stop".into());
    }
}

#[test]
fn plays_cloud_audio() {
    let fake = FakeVoice::default();
    let reply = json!({"engine": "azure", "format": "mp3", "audio": "SUQzBA==", "voice": "x"});
    let spoken = play_reply(&fake, &reply).unwrap();
    assert_eq!(spoken.engine, "azure");
    assert_eq!(spoken.fallback, None);
    assert_eq!(fake.log(), vec![format!("play 4 {:?}", AudioFormat::Mp3)]);
}

#[test]
fn builtin_voice_reads_the_text_and_reports_the_fallback() {
    let fake = FakeVoice::default();
    let reply = json!({
        "engine": "builtin", "language": "ar", "voice": "", "text": "اضغط على زر الخط العريض.",
        "fallback": {"code": "no_credit", "message": "out of credit"},
    });
    let spoken = play_reply(&fake, &reply).unwrap();
    assert_eq!(spoken.engine, "builtin");
    assert_eq!(spoken.fallback.unwrap()["code"], "no_credit");
    assert_eq!(fake.log(), vec!["say [ar] [] اضغط على زر الخط العريض."]);
}

#[test]
fn off_says_nothing() {
    let fake = FakeVoice::default();
    assert_eq!(
        play_reply(&fake, &json!({"engine": "off"})).unwrap().engine,
        "off"
    );
    assert!(fake.log().is_empty());
}

#[test]
fn missing_arabic_voice_is_its_own_error() {
    let fake = FakeVoice {
        no_arabic: true,
        ..Default::default()
    };
    let reply = json!({"engine": "builtin", "language": "ar", "voice": "", "text": "مرحبا"});
    let err = play_reply(&fake, &reply).unwrap_err();
    assert_eq!(err.code, "no_voice");
}

#[test]
fn bad_replies_are_refused() {
    let fake = FakeVoice::default();
    for reply in [
        json!({"engine": "azure", "format": "ogg", "audio": ""}),
        json!({"engine": "azure", "format": "mp3", "audio": "not base64!"}),
        json!({"engine": "shout"}),
    ] {
        assert_eq!(play_reply(&fake, &reply).unwrap_err().code, "bad_response");
    }
    assert!(fake.log().is_empty());
}

#[test]
fn a_new_answer_stops_the_old_one() {
    let state = VoiceState::with_backend(Box::new(FakeVoice::default()));
    let first = state.begin();
    let second = state.begin();
    assert!(!state.is_current(first));
    assert!(state.is_current(second));
    state.stop();
    assert!(!state.is_current(second));
}

#[test]
fn picks_the_named_voice_or_one_for_the_language() {
    let voices = vec![
        SystemVoice {
            name: "Microsoft David".into(),
            language: "en-US".into(),
        },
        SystemVoice {
            name: "Microsoft Hoda".into(),
            language: "ar-EG".into(),
        },
        SystemVoice {
            name: "Microsoft Naayf".into(),
            language: "ar-SA".into(),
        },
    ];
    assert_eq!(
        pick_voice(&voices, "ar", "").unwrap().name,
        "Microsoft Hoda"
    );
    assert_eq!(
        pick_voice(&voices, "ar", "Microsoft Naayf").unwrap().name,
        "Microsoft Naayf"
    );
    // A named voice in the wrong language is not used for this one.
    assert_eq!(
        pick_voice(&voices, "en", "Microsoft Naayf").unwrap().name,
        "Microsoft David"
    );
    // "arn" (Mapudungun) is not Arabic.
    let only = vec![SystemVoice {
        name: "Other".into(),
        language: "arn-CL".into(),
    }];
    assert!(pick_voice(&only, "ar", "").is_none());
}

#[test]
fn warns_only_when_the_computer_voice_cant_speak_the_language() {
    let english = vec![SystemVoice {
        name: "Microsoft Zira".into(),
        language: "en-US".into(),
    }];
    let builtin = |lang: &str| json!({"engine": "builtin", "language": lang, "voice": ""});
    assert!(voice_is_missing(&builtin("ar"), "windows", &english));
    assert!(!voice_is_missing(&builtin("en"), "windows", &english));
    // A cloud voice or voice off: nothing to warn about.
    assert!(!voice_is_missing(
        &json!({"engine": "azure"}),
        "windows",
        &[]
    ));
    assert!(!voice_is_missing(&json!({"engine": "off"}), "windows", &[]));
    // No voice backend on this OS yet.
    assert!(!voice_is_missing(&builtin("ar"), "unsupported", &[]));
}

#[test]
fn warns_once_per_language() {
    let state = VoiceState::with_backend(Box::new(FakeVoice::default()));
    assert!(state.first_warning("ar"));
    assert!(!state.first_warning("ar"));
    assert!(state.first_warning("en"));
}

#[test]
fn stopped_answers_never_play() {
    let state = VoiceState::with_backend(Box::new(FakeVoice::default()));
    let reply = json!({"engine": "azure", "format": "mp3", "audio": "SUQzBA=="});
    let id = state.begin();
    state.stop();
    assert_eq!(state.play_if_current(id, &reply).unwrap().engine, "off");
    let id = state.begin();
    assert_eq!(state.play_if_current(id, &reply).unwrap().engine, "azure");
}
