//! Tauri commands for the settings screen. Registered in `lib.rs`.

use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::{MAIN_LABEL, OPEN_SETTINGS_EVENT, SystemCheck, check_request, platform};
use crate::ask::flow::error_code;
use crate::overlay::windows::hide_question_box;
use crate::see::platform::{WindowReader, backend};
use crate::sidecar::{ASK_TIMEOUT, QUICK_TIMEOUT, SidecarState};

/// Why a settings call failed: a machine code for the wording, and the detail.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsError {
    pub code: String,
    pub message: String,
}

/// Call the sidecar off the async runtime (calls block until the reply).
async fn sidecar(
    app: &AppHandle,
    method: &'static str,
    params: Value,
    timeout: Duration,
) -> Result<Value, SettingsError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<SidecarState>()
            .call(method, params, timeout)
            .map_err(|e| SettingsError {
                code: error_code(&e),
                message: e.to_string(),
            })
    })
    .await
    .unwrap_or_else(|e| {
        Err(SettingsError {
            code: "failed".into(),
            message: e.to_string(),
        })
    })
}

/// Providers, roles and where the models file is. Key names only, never values.
#[tauri::command]
pub async fn settings_models(app: AppHandle) -> Result<Value, SettingsError> {
    sidecar(&app, "models.config", json!({}), QUICK_TIMEOUT).await
}

/// `{key_name: stored}` for every key a configured provider uses.
#[tauri::command]
pub async fn settings_keys(app: AppHandle) -> Result<Value, SettingsError> {
    sidecar(&app, "keys.status", json!({}), QUICK_TIMEOUT).await
}

/// Store an API key in the OS keychain. The value is never echoed or logged.
#[tauri::command]
pub async fn settings_set_key(
    app: AppHandle,
    name: String,
    value: String,
) -> Result<(), SettingsError> {
    let params = json!({"name": name, "value": value});
    sidecar(&app, "keys.set", params, QUICK_TIMEOUT)
        .await
        .map(|_| ())
}

#[tauri::command]
pub async fn settings_delete_key(app: AppHandle, name: String) -> Result<(), SettingsError> {
    sidecar(&app, "keys.delete", json!({"name": name}), QUICK_TIMEOUT)
        .await
        .map(|_| ())
}

/// Change which model plays each role, and local-only mode. Saved to the models file.
#[tauri::command]
pub async fn settings_save_models(
    app: AppHandle,
    roles: Value,
    local_only: Option<bool>,
) -> Result<Value, SettingsError> {
    let params = json!({"roles": roles, "local_only": local_only});
    sidecar(&app, "models.save", params, QUICK_TIMEOUT).await
}

/// Ask one role a tiny question to check its key, credit and model name.
/// Returns `{ok: true}` or `{ok: false, error: {code, message}}`.
#[tauri::command]
pub async fn settings_check_role(app: AppHandle, role: String) -> Result<Value, SettingsError> {
    let params = json!({"roles": [role.clone()], "request": check_request()});
    let reply = sidecar(&app, "models.ask", params, ASK_TIMEOUT).await?;
    let outcome = reply["results"][&role].clone();
    // Never pass the model's text back; the check only needs ok or the error.
    Ok(match outcome.get("ok").and_then(Value::as_bool) {
        Some(true) => json!({"ok": true}),
        _ => json!({"ok": false, "error": outcome.get("error").cloned().unwrap_or(Value::Null)}),
    })
}

/// First-run check: OCR languages, Arabic above all.
#[tauri::command]
pub async fn system_check() -> SystemCheck {
    tauri::async_runtime::spawn_blocking(|| {
        let reader = backend();
        super::system_check_from(reader.platform(), reader.ocr_languages())
    })
    .await
    .unwrap_or_else(|_| super::system_check_from("unknown", Vec::new()))
}

/// Open the OS page where the user adds Arabic (and its OCR pack).
#[tauri::command]
pub fn open_language_settings() -> Result<(), String> {
    platform::open_language_settings()
}

/// Open a provider's API key page in the browser. Only known providers.
#[tauri::command]
pub fn open_key_page(provider: String) -> Result<(), String> {
    let url = super::key_page_url(&provider).ok_or("no key page for this provider")?;
    platform::open_url(url)
}

/// Show the main window at a part of the settings (`setup`, `keys`, `models` or `ocr`).
/// Called from the question box when a key is missing or a model refused.
#[tauri::command]
pub async fn open_settings(app: AppHandle, section: Option<String>) -> Result<(), String> {
    let window = app
        .get_webview_window(MAIN_LABEL)
        .ok_or("the main window is not open")?;
    hide_question_box(&app).ok();
    window.show().map_err(|e| e.to_string())?;
    window.unminimize().ok();
    window.set_focus().ok();
    app.emit_to(
        MAIN_LABEL,
        OPEN_SETTINGS_EVENT,
        section.unwrap_or_else(|| "keys".into()),
    )
    .map_err(|e| e.to_string())
}

/// Quit iSensei. Closing the main window only hides it, so this is the way out.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
