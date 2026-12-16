//! Tauri commands for spoken explanations. Registered in `lib.rs`.

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Spoken, VOICE_TIMEOUT, VoiceFailure, VoiceState, play_reply};
use crate::sidecar::{QUICK_TIMEOUT, SidecarState};

fn failure(e: crate::sidecar::SidecarError) -> VoiceFailure {
    VoiceFailure::new(&crate::ask::flow::error_code(&e), e.to_string())
}

async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, VoiceFailure> + Send + 'static,
) -> Result<T, VoiceFailure> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .unwrap_or_else(|e| Err(VoiceFailure::new("failed", e.to_string())))
}

/// Say the answer the question box shows, in its language. Replaces anything
/// still being said.
#[tauri::command]
pub async fn voice_say(
    app: AppHandle,
    text: String,
    language: Option<String>,
) -> Result<Spoken, VoiceFailure> {
    blocking(move || super::say(&app, &text, language.as_deref())).await
}

/// Stop speaking.
#[tauri::command]
pub fn voice_stop(app: AppHandle) {
    super::stop(&app);
}

/// Voice settings, which cloud keys are stored, and the system's own voices.
#[tauri::command]
pub async fn voice_settings(app: AppHandle) -> Result<Value, VoiceFailure> {
    blocking(move || {
        let mut config = app
            .state::<SidecarState>()
            .call("voice.config", json!({}), QUICK_TIMEOUT)
            .map_err(failure)?;
        let state = app.state::<VoiceState>();
        config["system"] = json!({
            "platform": state.backend().platform(),
            "voices": state.backend().system_voices(),
        });
        Ok(config)
    })
    .await
}

/// Save voice settings (on/off, engine, region, voice names). Keys go through
/// `settings_set_key` like the model keys.
#[tauri::command]
pub async fn voice_save(app: AppHandle, changes: Value) -> Result<Value, VoiceFailure> {
    blocking(move || {
        app.state::<SidecarState>()
            .call("voice.save", json!({"changes": changes}), QUICK_TIMEOUT)
            .map_err(failure)
    })
    .await
}

/// Say a sample sentence with one engine, using unsaved settings and, optionally,
/// a pasted key that is not saved. Errors are returned, not hidden by a fallback.
#[tauri::command]
pub async fn voice_test(
    app: AppHandle,
    engine: String,
    text: String,
    language: String,
    changes: Option<Value>,
    value: Option<String>,
) -> Result<Spoken, VoiceFailure> {
    blocking(move || {
        let state = app.state::<VoiceState>();
        let id = state.begin();
        let params = json!({
            "engine": engine,
            "text": text,
            "language": language,
            "changes": changes,
            "value": value,
        });
        let reply = app
            .state::<SidecarState>()
            .call("voice.test", params, VOICE_TIMEOUT)
            .map_err(failure)?;
        if !state.is_current(id) {
            return Ok(Spoken {
                engine: "off".into(),
                fallback: None,
            });
        }
        play_reply(state.backend(), &reply)
    })
    .await
}
