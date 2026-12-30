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

/// Try a pasted key on the roles that use it, without saving it, so a bad paste
/// never replaces a good saved key. Returns `{ok: true}` or the first failure as
/// `{ok: false, error: {code, message}}`. The value is never echoed or logged.
#[tauri::command]
pub async fn settings_test_key(
    app: AppHandle,
    name: String,
    value: String,
    roles: Vec<String>,
) -> Result<Value, SettingsError> {
    let params = json!({
        "name": name,
        "value": value,
        "roles": roles.clone(),
        "request": check_request(),
    });
    let reply = sidecar(&app, "keys.test", params, ASK_TIMEOUT).await?;
    Ok(first_failure(&reply, &roles))
}

/// `{ok: true}` when every role answered, else the first role's error. Never the
/// model's text.
fn first_failure(reply: &Value, roles: &[String]) -> Value {
    for role in roles {
        let outcome = &reply["results"][role];
        if outcome.get("ok").and_then(Value::as_bool) != Some(true) {
            return json!({"ok": false, "error": outcome.get("error").cloned().unwrap_or(Value::Null)});
        }
    }
    json!({"ok": true})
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
    Ok(first_failure(&reply, &[role]))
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

/// Open the folder for company docs (`docs`) or recorded lessons (`lessons`), made
/// first if it isn't there yet. The sidecar says where it is, never the window.
#[tauri::command]
pub async fn open_folder(app: AppHandle, which: String) -> Result<(), SettingsError> {
    let failed = |message: String| SettingsError {
        code: "failed".into(),
        message,
    };
    let method = super::folder_method(&which).ok_or_else(|| failed("no such folder".into()))?;
    let reply = sidecar(&app, method, json!({}), QUICK_TIMEOUT).await?;
    let folder = super::ready_folder(&reply).map_err(failed)?;
    platform::open_folder(&folder).map_err(failed)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_failure_never_passes_model_text() {
        let reply = json!({"results": {
            "picker": {"ok": true, "result": {"text": "OK"}},
            "checker": {"ok": false, "error": {"code": "auth", "message": "x"}},
        }});
        let roles = vec!["picker".to_string(), "checker".to_string()];
        assert_eq!(
            first_failure(&reply, &roles),
            json!({"ok": false, "error": {"code": "auth", "message": "x"}})
        );
        assert_eq!(first_failure(&reply, &roles[..1]), json!({"ok": true}));
        assert_eq!(first_failure(&json!({}), &roles)["ok"], json!(false));
    }
}
