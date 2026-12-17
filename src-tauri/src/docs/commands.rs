//! Tauri commands for company docs. Registered in `lib.rs`.

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::ask::flow::error_code;
use crate::sidecar::{QUICK_TIMEOUT, SidecarState};

/// The how-to pages iSensei can answer from, pages it could not read, and the folder
/// to put new pages in.
#[tauri::command]
pub async fn docs_list(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<SidecarState>()
            .call("docs.list", json!({}), QUICK_TIMEOUT)
            .map_err(|e| error_code(&e))
    })
    .await
    .unwrap_or_else(|_| Err("failed".into()))
}
