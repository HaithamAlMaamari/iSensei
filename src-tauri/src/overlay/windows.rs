//! Create and place the overlay windows (one per monitor) and the question box.
//! Uses Tauri's cross-platform builder; OS flags are read back through `platform`.
//!
//! Window setup pattern after ClickyX `window_manager.rs` (unn-Known1/clickyX, MIT,
//! Copyright (c) 2026 ClickyX Contributors). See THIRD_PARTY_NOTICES.md.

use super::geometry::MonitorRect;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const QUESTION_LABEL: &str = "question";
/// Question box size in logical pixels. It starts at the smallest height and grows
/// to fit a long answer, so a button at the end of it (Open setup) stays in view.
const QUESTION_WIDTH: f64 = 560.0;
const QUESTION_MIN_HEIGHT: f64 = 220.0;
const QUESTION_MAX_HEIGHT: f64 = 440.0;
const OVERLAY_PREFIX: &str = "overlay-";

pub fn overlay_label(monitor_index: usize) -> String {
    format!("{OVERLAY_PREFIX}{monitor_index}")
}

pub fn is_overlay_label(label: &str) -> bool {
    label.starts_with(OVERLAY_PREFIX)
}

/// The monitors as the OS reports them now, in physical pixels.
pub fn read_monitors(app: &AppHandle) -> tauri::Result<Vec<MonitorRect>> {
    let primary = app.primary_monitor()?.map(|m| *m.position());
    Ok(app
        .available_monitors()?
        .iter()
        .enumerate()
        .map(|(index, m)| MonitorRect {
            index,
            name: m.name().cloned().unwrap_or_default(),
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
            primary: primary == Some(*m.position()),
        })
        .collect())
}

/// Make sure there is exactly one overlay window per monitor. A window covers its
/// monitor only once its page has loaded and said so (`ready`); until then it is one
/// pixel. If the page fails to load (an error page, a dead dev server), nothing
/// opaque can ever cover the user's screen.
pub fn sync_overlays(
    app: &AppHandle,
    monitors: &[MonitorRect],
    ready: &dyn Fn(&str) -> bool,
) -> tauri::Result<()> {
    for m in monitors {
        let label = overlay_label(m.index);
        let window = match app.get_webview_window(&label) {
            Some(w) => w,
            None => build_overlay(app, &label)?,
        };
        if ready(&label) {
            place(&window, m)?;
        } else {
            window.set_position(PhysicalPosition::new(m.x, m.y))?;
            window.set_size(PhysicalSize::new(1, 1))?;
        }
    }
    // Close windows for monitors that went away.
    for (label, window) in app.webview_windows() {
        if is_overlay_label(&label) && !monitors.iter().any(|m| overlay_label(m.index) == label) {
            window.close()?;
        }
    }
    Ok(())
}

fn build_overlay(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("overlay.html".into()))
        .title("iSensei pointer")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        // One pixel until the page reports it loaded (see `sync_overlays`).
        .inner_size(1.0, 1.0)
        // Never take focus: not on creation, not when clicked (WS_EX_NOACTIVATE on Windows).
        .focusable(false)
        .focused(false)
        .visible(true)
        .build()?;
    // Clicks and the mouse wheel pass straight through to the app underneath.
    window.set_ignore_cursor_events(true)?;
    Ok(window)
}

/// Cover `m` exactly. Position first, then size: moving onto a monitor with a different
/// scale makes Windows resize the window, and the second call puts the size right.
fn place(window: &WebviewWindow, m: &MonitorRect) -> tauri::Result<()> {
    window.set_position(PhysicalPosition::new(m.x, m.y))?;
    window.set_size(PhysicalSize::new(m.width, m.height))?;
    Ok(())
}

/// The small, focusable window where the user types a question. Starts hidden.
pub fn build_question_box(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, QUESTION_LABEL, WebviewUrl::App("question.html".into()))
        .title("iSensei")
        .inner_size(QUESTION_WIDTH, QUESTION_MIN_HEIGHT)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        // No F5 or Ctrl+R: a reload loses the question and its answer. Editing keys such
        // as Ctrl+C and Ctrl+V are not among these.
        .browser_accelerator_keys(false)
        // Hidden until the hotkey shows and focuses it. Without this the
        // webview takes keyboard focus as soon as it is built, so typing
        // right after launch goes into the invisible box.
        .focused(false)
        .build()
}

/// Show the question box near the top of the monitor the user's mouse is on, and focus it.
pub fn show_question_box(app: &AppHandle, on: Option<&MonitorRect>) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(QUESTION_LABEL) else {
        return Ok(());
    };
    if let Some(m) = on {
        window.set_position(question_box_spot(m))?;
    }
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// Centred near the top of `m`. The box takes that monitor's scale once it is there, so
/// its width now, on another monitor, doesn't count.
fn question_box_spot(m: &MonitorRect) -> PhysicalPosition<i32> {
    let x = f64::from(m.x) + (f64::from(m.width) - QUESTION_WIDTH * m.scale) / 2.0;
    let y = f64::from(m.y) + f64::from(m.height) * 0.12;
    // Rounding to whole pixels is intended.
    PhysicalPosition::new(x.round() as i32, y.round() as i32)
}

/// The height the question box takes when its page needs `wanted` logical pixels.
fn question_box_height(wanted: f64) -> f64 {
    if wanted.is_finite() {
        wanted.clamp(QUESTION_MIN_HEIGHT, QUESTION_MAX_HEIGHT)
    } else {
        QUESTION_MIN_HEIGHT
    }
}

/// Resize the question box to the height its page asked for, within bounds. It
/// grows downwards: the top edge, where the question is typed, stays put.
pub fn fit_question_box(app: &AppHandle, wanted: f64) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(QUESTION_LABEL) {
        let size = LogicalSize::new(QUESTION_WIDTH, question_box_height(wanted));
        window.set_size(size)?;
    }
    Ok(())
}

pub fn hide_question_box(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(QUESTION_LABEL) {
        if window.is_focused().unwrap_or(false) {
            // WP5: focus goes back to the user's app, not to iSensei's main window.
            crate::ask::give_back_focus(app);
        }
        window.hide()?;
    }
    Ok(())
}

/// The question box is shown and has keyboard focus.
pub fn question_box_focused(app: &AppHandle) -> bool {
    app.get_webview_window(QUESTION_LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

pub fn question_box_visible(app: &AppHandle) -> bool {
    app.get_webview_window(QUESTION_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_box_is_centred_at_the_scale_of_its_monitor() {
        let monitor = |x, width, height, scale| MonitorRect {
            index: 0,
            name: String::new(),
            x,
            y: 0,
            width,
            height,
            scale,
            primary: false,
        };
        let spot = |m| question_box_spot(&m);
        assert_eq!(
            spot(monitor(0, 1920, 1080, 1.0)),
            PhysicalPosition::new(680, 130)
        );
        // 840 pixels wide there, with 1360 on each side of it.
        assert_eq!(
            spot(monitor(-3560, 3560, 2000, 1.5)),
            PhysicalPosition::new(-2200, 240)
        );
    }

    #[test]
    fn question_box_grows_within_bounds() {
        assert_eq!(question_box_height(150.0), QUESTION_MIN_HEIGHT);
        assert_eq!(question_box_height(305.5), 305.5);
        assert_eq!(question_box_height(900.0), QUESTION_MAX_HEIGHT);
        assert_eq!(question_box_height(f64::NAN), QUESTION_MIN_HEIGHT);
        assert_eq!(question_box_height(f64::INFINITY), QUESTION_MIN_HEIGHT);
    }
}
