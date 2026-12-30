//! Tauri commands for the overlay and question box. Registered in `lib.rs`.
//!
//! Commands that may create windows are `async`: building a window inside a
//! synchronous command deadlocks on Windows.

use super::geometry::{self, MonitorRect, Point};
use super::platform::{self, OverlayPlatform, WindowFlags};
use super::{OverlayState, PageReport, QuestionShortcut, windows};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Fly the pointer to a point in global physical pixels, optionally with a label.
#[tauri::command]
pub async fn point_at(
    app: AppHandle,
    x: f64,
    y: f64,
    label: Option<String>,
    show_target: Option<bool>,
) -> Result<(), String> {
    super::point_at(&app, Point::new(x, y), label, show_target.unwrap_or(false)).map_err(err)
}

/// Test helper: fly to wherever the user's mouse is now. The pointer tip must land on the
/// mouse tip, which checks the geometry against the OS, not against our own maths.
#[tauri::command]
pub async fn point_at_mouse(app: AppHandle) -> Result<Point, String> {
    let p = app.cursor_position().map_err(err)?;
    let to = Point::new(p.x, p.y);
    super::point_at(&app, to, None, true).map_err(err)?;
    Ok(to)
}

#[tauri::command]
pub async fn hide_pointer(app: AppHandle) -> Result<(), String> {
    super::hide_pointer(&app).map_err(err)
}

/// Test helper: centre and inset corners of every monitor, for the pointing tour.
#[tauri::command]
pub async fn overlay_test_points(app: AppHandle) -> Result<Vec<Point>, String> {
    let monitors = super::refresh_monitors(&app).map_err(err)?;
    Ok(geometry::test_points(&monitors, 40.0))
}

#[tauri::command]
pub async fn hide_question_box(app: AppHandle) -> Result<(), String> {
    windows::hide_question_box(&app).map_err(err)
}

/// The hotkey that opens the question box. A window can ask before startup has
/// registered it, so this waits for that.
#[tauri::command]
pub async fn question_shortcut(app: AppHandle) -> QuestionShortcut {
    app.state::<OverlayState>().shortcut.wait().clone()
}

/// The question box page asks for the height its content needs (logical pixels).
#[tauri::command]
pub async fn fit_question_box(app: AppHandle, height: f64) -> Result<(), String> {
    windows::fit_question_box(&app, height).map_err(err)
}

/// Called by each overlay page on load and resize. The first report is what lets the
/// window grow to cover its monitor (WP5 safety: a page that never loads stays one pixel).
#[tauri::command]
pub async fn overlay_page_report(
    app: AppHandle,
    window: WebviewWindow,
    report: PageReport,
) -> Result<(), String> {
    let first = super::page_report(&app, window.label()).is_none();
    super::record_page(&app, window.label(), report);
    if first {
        super::refresh_monitors(&app).map_err(err)?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayWindowInfo {
    label: String,
    monitor: Option<MonitorRect>,
    /// Where the OS actually put the window, physical pixels.
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    covers_monitor: bool,
    flags: Option<WindowFlags>,
    page: Option<PageReport>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    platform: &'static str,
    dpi_awareness: &'static str,
    monitors: Vec<MonitorRect>,
    overlays: Vec<OverlayWindowInfo>,
    question_box_flags: Option<WindowFlags>,
}

/// Everything the on-PC check needs to confirm: DPI mode, monitors, and for each overlay
/// window its real rectangle and OS flags.
#[tauri::command]
pub async fn overlay_diagnostics(app: AppHandle) -> Result<Diagnostics, String> {
    let backend = platform::backend();
    let monitors = super::refresh_monitors(&app).map_err(err)?;
    let overlays = monitors
        .iter()
        .map(|m| {
            let label = windows::overlay_label(m.index);
            let w = app.get_webview_window(&label);
            let position = w
                .as_ref()
                .and_then(|w| w.outer_position().ok())
                .map(|p| (p.x, p.y));
            let size = w
                .as_ref()
                .and_then(|w| w.outer_size().ok())
                .map(|s| (s.width, s.height));
            OverlayWindowInfo {
                covers_monitor: position == Some((m.x, m.y)) && size == Some((m.width, m.height)),
                flags: w.as_ref().and_then(|w| backend.window_flags(w)),
                page: super::page_report(&app, &label),
                label,
                monitor: Some(m.clone()),
                position,
                size,
            }
        })
        .collect();
    let question_box_flags = app
        .get_webview_window(windows::QUESTION_LABEL)
        .and_then(|w| backend.window_flags(&w));
    Ok(Diagnostics {
        platform: backend.platform(),
        dpi_awareness: backend.dpi_awareness(),
        monitors,
        overlays,
        question_box_flags,
    })
}
