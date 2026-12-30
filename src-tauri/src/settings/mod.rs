//! Settings screen and first-run checks. Owned by WP9.
//!
//! - API keys: stored by the sidecar in the OS keychain (Windows Credential
//!   Manager, service "iSensei"). Key values pass straight through to the
//!   sidecar and are never logged, stored or sent back to the window.
//! - Model roles: which provider and model play picker, checker and grounder,
//!   saved by the sidecar to the user's models file.
//! - First-run check: is the Arabic OCR language pack installed? Installing it
//!   needs administrator rights, so iSensei only explains how; it never does it.
//!
//! OS-specific parts (opening the system language settings) live in
//! [`platform`], behind the same boundary as `see` and `overlay`.

pub mod commands;
mod platform;

use std::path::PathBuf;

use serde::Serialize;

/// The main window: language, setup checks and settings.
pub const MAIN_LABEL: &str = "main";
/// Sent to the main window to open setup (`setup`) or scroll to a part of the settings (`keys`, `models`, `ocr`).
pub const OPEN_SETTINGS_EVENT: &str = "isensei://open-settings";

/// What the first-run check found. Plain data for the main window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCheck {
    /// Backend name, e.g. `windows`.
    pub platform: &'static str,
    /// Installed OCR languages (BCP-47 tags).
    pub ocr_languages: Vec<String>,
    pub arabic_ocr: bool,
    pub english_ocr: bool,
    /// The app can open the OS page where languages are added.
    pub can_open_language_settings: bool,
}

/// Bring the main window back: shown, restored and in front. Used when iSensei is
/// launched again while it is already running.
pub fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        window.show().ok();
        window.unminimize().ok();
        window.set_focus().ok();
    }
}

/// Build the check from the OCR languages the OS reports.
pub fn system_check_from(platform: &'static str, ocr_languages: Vec<String>) -> SystemCheck {
    let has = |prefix: &str| {
        ocr_languages.iter().any(|tag| {
            let tag = tag.to_ascii_lowercase();
            tag == prefix || tag.starts_with(&format!("{prefix}-"))
        })
    };
    SystemCheck {
        platform,
        arabic_ocr: has("ar"),
        english_ocr: has("en"),
        ocr_languages,
        can_open_language_settings: platform::CAN_OPEN_LANGUAGE_SETTINGS,
    }
}

/// Where each provider hands out API keys. First-run setup opens these in the
/// user's browser; the window names a provider, never a link.
pub fn key_page_url(provider: &str) -> Option<&'static str> {
    match provider {
        "anthropic" => Some("https://platform.claude.com/keys/api-keys"),
        "gemini" => Some("https://aistudio.google.com/apikey"),
        "openai" => Some("https://platform.openai.com/api-keys"),
        // Voices (optional): Azure creates a Speech resource with its key and region.
        "azure-speech" => {
            Some("https://portal.azure.com/#create/Microsoft.CognitiveServicesSpeechServices")
        }
        "elevenlabs" => Some("https://elevenlabs.io/app/settings/api-keys"),
        _ => None,
    }
}

/// The sidecar method that says where a folder the user fills is.
pub fn folder_method(which: &str) -> Option<&'static str> {
    match which {
        "docs" => Some("docs.list"),
        "lessons" => Some("lessons.list"),
        _ => None,
    }
}

/// The folder in a `docs.list` or `lessons.list` reply, created if it isn't there.
pub fn ready_folder(reply: &serde_json::Value) -> Result<PathBuf, String> {
    let folder = PathBuf::from(reply["folder"].as_str().ok_or("no folder in the reply")?);
    if !folder.is_absolute() {
        return Err("the folder is not a full path".into());
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("could not create the folder: {e}"))?;
    Ok(folder)
}

/// The question we send to check that a role's model answers (key, credit, model name).
/// Tiny on purpose: it costs a fraction of a cent.
pub fn check_request() -> serde_json::Value {
    serde_json::json!({
        "messages": [{"role": "user", "content": "Reply with the single word OK."}],
        "max_tokens": 256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_arabic_and_english_ocr() {
        let c = system_check_from("windows", vec!["en-US".into(), "ar-SA".into()]);
        assert!(c.arabic_ocr && c.english_ocr);
        let c = system_check_from("windows", vec!["en-GB".into()]);
        assert!(!c.arabic_ocr && c.english_ocr);
    }

    #[test]
    fn does_not_mistake_other_languages_for_arabic() {
        // "arn" (Mapudungun) starts with "ar" but is not Arabic.
        let c = system_check_from("windows", vec!["arn-CL".into(), "AR".into()]);
        assert!(c.arabic_ocr, "bare 'ar' counts, case-insensitive");
        let c = system_check_from("windows", vec!["arn-CL".into()]);
        assert!(!c.arabic_ocr);
    }

    #[test]
    fn key_pages_are_https_and_known_only() {
        for p in [
            "anthropic",
            "gemini",
            "openai",
            "azure-speech",
            "elevenlabs",
        ] {
            assert!(key_page_url(p).unwrap().starts_with("https://"));
        }
        assert!(key_page_url("https://example.com").is_none());
        assert!(key_page_url("hcompany").is_none());
    }

    #[test]
    fn a_folder_to_open_comes_from_the_sidecar_and_is_created() {
        assert_eq!(folder_method("docs"), Some("docs.list"));
        assert_eq!(folder_method("lessons"), Some("lessons.list"));
        assert_eq!(folder_method("C:\\Windows"), None);

        let root = std::env::temp_dir().join(format!("isensei-folder-{}", std::process::id()));
        let folder = root.join("فريق, one").join("docs");
        let reply = serde_json::json!({"pages": [], "folder": folder.to_str().unwrap()});
        assert_eq!(ready_folder(&reply).unwrap(), folder);
        assert!(folder.is_dir());
        assert_eq!(ready_folder(&reply).unwrap(), folder, "already there");
        std::fs::remove_dir_all(&root).unwrap();

        assert!(ready_folder(&serde_json::json!({})).is_err());
        assert!(ready_folder(&serde_json::json!({"folder": "docs"})).is_err());
    }

    #[test]
    fn check_request_is_text_only() {
        let r = check_request();
        assert!(r["messages"][0]["content"].is_string());
    }
}
