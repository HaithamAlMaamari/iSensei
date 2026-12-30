//! iSensei core: the Tauri app that owns windows, screen geometry and the sidecar.
//!
//! Each work package owns one module, so parallel work does not collide:
//! - [`overlay`]: cursor overlay and question box windows (WP1)
//! - [`see`]: capture one app window, read its UI Automation tree, run OCR (WP2)
//! - [`privacy`]: hide secrets before anything leaves the machine (WP7)
//! - [`sidecar`]: start the Python sidecar and talk to it over stdio JSON-RPC (WP3)
//! - [`ask`]: the question-to-pointer loop that ties them together (WP5)
//! - [`settings`]: API keys, model roles and the first-run checks (WP9)
//! - [`voice`]: say the shown answer aloud (v0.1.3)
//! - [`record`]: watch the teacher do a task once and save it as a lesson (v0.1.4)
//!
//! Rule for every module: iSensei points and explains. It never clicks or types for the user.

pub mod ask;
pub mod docs;
pub mod overlay;
pub mod privacy;
pub mod record;
pub mod see;
pub mod settings;
pub mod sidecar;
pub mod voice;

use serde::Serialize;
use tauri::Manager;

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
        // First, so a second launch exits before it builds any window or starts a
        // sidecar. Closing the main window only hides it, so launching iSensei
        // again is how people bring it back: show the running copy's window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            settings::show_main_window(app);
        }))
        // Managed before any window loads: a window can call a settings command
        // before the setup hook below has run.
        .manage(sidecar::SidecarState::default())
        .manage(overlay::OverlayState::default())
        .setup(|app| {
            overlay::setup(app)?;
            see::setup(app)?;
            sidecar::setup(app)?;
            ask::setup(app)?;
            voice::setup(app)?;
            record::setup(app)?;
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
            overlay::commands::fit_question_box,
            overlay::commands::question_shortcut,
            overlay::commands::overlay_page_report,
            overlay::commands::overlay_diagnostics,
            sidecar::commands::sidecar_ping,
            see::see_snapshot,
            ask::commands::ask_question,
            ask::commands::cancel_question,
            record::commands::record_start,
            record::commands::record_status,
            record::commands::record_stop,
            record::commands::lessons_list,
            docs::commands::docs_list,
            settings::commands::settings_models,
            settings::commands::settings_keys,
            settings::commands::settings_set_key,
            settings::commands::settings_test_key,
            settings::commands::settings_delete_key,
            settings::commands::settings_save_models,
            settings::commands::settings_check_role,
            settings::commands::system_check,
            settings::commands::open_language_settings,
            settings::commands::open_key_page,
            settings::commands::open_folder,
            settings::commands::open_settings,
            settings::commands::quit_app,
            voice::commands::voice_say,
            voice::commands::voice_stop,
            voice::commands::voice_settings,
            voice::commands::voice_save,
            voice::commands::voice_test,
        ])
        // Closing the main window or the question box (for example with
        // Alt+F4) hides it instead, so the hotkey can show it again. "Quit"
        // in the main window ends the app.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && hides_on_close(window.label())
            {
                api.prevent_close();
                if window.label() == overlay::windows::QUESTION_LABEL {
                    overlay::close_question_box(window.app_handle()).ok();
                } else {
                    window.hide().ok();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running iSensei");
}

/// Windows that are hidden rather than destroyed when the user closes them.
/// The app has no way to rebuild them later, so closing one for real would
/// leave the hotkey or the main window doing nothing until a restart.
fn hides_on_close(label: &str) -> bool {
    label == settings::MAIN_LABEL || label == overlay::windows::QUESTION_LABEL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_main_or_question_box_hides_it() {
        assert!(hides_on_close(settings::MAIN_LABEL));
        assert!(hides_on_close(overlay::windows::QUESTION_LABEL));
        assert!(!hides_on_close("overlay-0"));
    }

    #[test]
    fn app_info_matches_package() {
        let info = app_info();
        assert_eq!(info.name, "iSensei");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }
}
