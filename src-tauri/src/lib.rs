//! iSensei core: the Tauri app that owns windows, screen geometry and the sidecar.
//!
//! Each work package owns one module, so parallel work does not collide:
//! - [`overlay`]: cursor overlay and question box windows (WP1)
//! - [`see`]: capture one app window, read its UI Automation tree, run OCR (WP2)
//! - [`privacy`]: hide secrets before anything leaves the machine (WP7)
//! - [`sidecar`]: start the Python sidecar and talk to it over stdio JSON-RPC (WP3)
//! - [`ask`]: the question-to-pointer loop that ties them together (WP5)
//!
//! Rule for every module: iSensei points and explains. It never clicks or types for the user.

pub mod ask;
pub mod overlay;
pub mod privacy;
pub mod see;
pub mod sidecar;

use serde::Serialize;

/// Basic facts about this build, for the about box and bug reports.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "iSensei",
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    app_info()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            overlay::setup(app)?;
            see::setup(app)?;
            sidecar::setup(app)?;
            ask::setup(app)?;
            Ok(())
        })
        // Register module commands here (e.g. `see::commands::dump_candidates`).
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            overlay::commands::point_at,
            overlay::commands::point_at_mouse,
            overlay::commands::hide_pointer,
            overlay::commands::overlay_test_points,
            overlay::commands::hide_question_box,
            overlay::commands::overlay_page_report,
            overlay::commands::overlay_diagnostics,
            sidecar::commands::sidecar_ping,
            see::see_snapshot,
            ask::commands::ask_question,
            ask::commands::cancel_question,
        ])
        .run(tauri::generate_context!())
        .expect("error while running iSensei");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_matches_package() {
        let info = app_info();
        assert_eq!(info.name, "iSensei");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }
}
