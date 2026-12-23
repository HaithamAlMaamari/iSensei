//! Cursor overlay and question box windows. Owned by WP1.
//!
//! One transparent, click-through, non-activating window per monitor, plus a
//! small focusable question box. The overlay only draws; it never sends input.
//!
//! Flow: something asks to point at a screen point (physical pixels) → [`geometry`]
//! plans one leg per monitor crossed → each overlay window gets its legs as an event
//! and animates the pointer (bezier, 60 fps) in `src/windows/overlay/`.

pub mod commands;
pub mod geometry;
pub mod platform;
pub mod windows;

use geometry::{MonitorRect, Point};
use platform::OverlayPlatform;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{App, AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Event sent to each overlay window with the legs it must draw.
pub const FLIGHT_EVENT: &str = "isensei://flight";
/// Event sent to every overlay window to hide the pointer.
pub const HIDE_EVENT: &str = "isensei://hide";

/// Placeholder hotkey for the question box: Ctrl+Shift+Space. WP5 owns the final choice.
pub fn question_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
}

/// What one overlay window's web page reports about itself, to check DPI and size on a real PC.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PageReport {
    pub inner_width: f64,
    pub inner_height: f64,
    pub device_pixel_ratio: f64,
}

#[derive(Default)]
pub struct OverlayState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    monitors: Vec<MonitorRect>,
    /// Where the pointer is now, or `None` when hidden.
    pointer: Option<Point>,
    flight_id: u64,
    pages: std::collections::HashMap<String, PageReport>,
}

/// Payload of [`FLIGHT_EVENT`] for one overlay window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightEvent {
    pub id: u64,
    /// The monitor this window covers, so the page can turn physical pixels into CSS pixels.
    pub monitor: MonitorRect,
    /// Legs on this monitor only; empty means the pointer is elsewhere, so hide it.
    pub legs: Vec<geometry::FlightLeg>,
    /// Short text shown beside the pointer when it lands.
    pub label: Option<String>,
    /// Test helper: also draw a crosshair at this point.
    pub target: Option<Point>,
    /// The answer to show beside the pointer when it lands (WP5).
    pub note: Option<PointNote>,
}

/// What the bubble says when the pointer lands on an answer. The overlay words the
/// fixed parts (best guess, warnings) in `language`, so they match the explanation.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PointNote {
    /// Language of the question: `ar` or `en`.
    pub language: String,
    /// The model's words; empty means use the overlay's own wording.
    pub explanation: String,
    /// `delete`, `send`, `pay`.
    pub risk: Vec<String>,
    pub best_guess: bool,
    pub less_sure: bool,
    pub one_model_only: bool,
    /// The control is greyed out right now.
    pub disabled: bool,
    /// What the bubble must not cover: the control's box when the pointer is on one square
    /// of it, or the open menu or the app's small window that the control is in.
    pub beside: Option<crate::see::types::Rect>,
    /// Pressing the control opens a list or a menu next to it.
    pub opens: bool,
    /// This answer can't be read aloud: no voice for its language.
    pub voice_missing: bool,
    /// The recorded lesson the answer came from, and which step.
    pub lesson: Option<crate::ask::flow::LessonView>,
    /// The team's how-to page the answer came from.
    pub doc: Option<crate::ask::flow::DocView>,
    /// Set in a step-by-step guide, where the bubble stays until the step is done.
    pub guide: Option<GuideNote>,
}

/// The extra lines of a bubble in a step-by-step guide.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GuideNote {
    /// The step is typing into a field: the guide goes on when the typing stops.
    pub typing: bool,
    /// Name of the "next step" shortcut.
    pub next: String,
    /// The person asked for a guide but presses can't be watched, so this is one answer.
    pub unavailable: bool,
}

/// Event sent to one overlay window to show a guide's card, with no pointer.
pub const CARD_EVENT: &str = "isensei://guide-card";

#[derive(Debug, Clone, Serialize)]
struct CardEvent<'a> {
    monitor: &'a MonitorRect,
    card: &'a crate::ask::guide::Shown,
    /// Keep the last step's words where they are, and say this under them.
    beside: bool,
}

/// Show a guide's message (looking, done, not sure) without the pointer, on the monitor
/// the person's app is on.
pub fn show_card(
    app: &AppHandle,
    near: Option<Point>,
    card: &crate::ask::guide::Shown,
) -> tauri::Result<()> {
    let looking = matches!(card.state, crate::ask::guide::State::Looking);
    if looking && current_flight(app).is_some() {
        // The person may still be reading the step, or listening to it. Only the window
        // that shows the bubble draws this.
        for monitor in &refresh_monitors(app)? {
            let event = CardEvent {
                monitor,
                card,
                beside: true,
            };
            app.emit_to(windows::overlay_label(monitor.index), CARD_EVENT, event)?;
        }
        return Ok(());
    }
    hide_pointer(app)?;
    let monitors = refresh_monitors(app)?;
    let on = near
        .and_then(|p| geometry::monitor_for(p, &monitors))
        .or_else(|| monitors.iter().find(|m| m.primary));
    let Some(monitor) = on else {
        return Ok(());
    };
    let label = windows::overlay_label(monitor.index);
    if let Some(window) = app.get_webview_window(&label) {
        platform::backend().raise_window(&window);
    }
    let event = CardEvent {
        monitor,
        card,
        beside: false,
    };
    app.emit_to(label, CARD_EVENT, event)
}

/// Called once at startup from [`crate::run`].
pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(OverlayState::default());
    let handle = app.handle().clone();
    refresh_monitors(&handle)?;
    windows::build_question_box(&handle)?;

    handle.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state() == ShortcutState::Pressed && crate::ask::is_next_shortcut(shortcut)
                {
                    crate::ask::guide_next(app);
                }
                if event.state() == ShortcutState::Pressed && *shortcut == question_shortcut() {
                    // Opening or closing the box ends the last spoken answer.
                    crate::voice::stop(app);
                    // It also ends a step-by-step guide.
                    crate::ask::stop_guide(app);
                    // WP5: remember the app the user is asking about before our box takes focus.
                    if !windows::question_box_focused(app) {
                        crate::ask::remember_foreground(app);
                        hide_pointer(app).ok();
                    }
                    toggle_question_box(app);
                }
            })
            .build(),
    )?;
    if let Err(e) = handle.global_shortcut().register(question_shortcut()) {
        // Another app may own the hotkey. Open the box at startup instead, so
        // iSensei can still be asked something. Otherwise the main window (and its
        // first-run setup) is the only thing shown at start.
        eprintln!("iSensei: could not register Ctrl+Shift+Space: {e}");
        let monitors = monitors(&handle);
        windows::show_question_box(&handle, monitors.iter().find(|m| m.primary))?;
    }
    Ok(())
}

/// Hotkey: hide the box only when it has focus. A box that is open but behind the
/// user's app (e.g. the one shown at startup) comes to the front instead, so the
/// typed question never lands in the app underneath.
fn toggle_question_box(app: &AppHandle) {
    let result = if windows::question_box_focused(app) {
        windows::hide_question_box(app)
    } else {
        let monitors = monitors(app);
        let mouse = app.cursor_position().ok().map(|p| Point::new(p.x, p.y));
        let on = mouse.and_then(|p| geometry::monitor_for(p, &monitors));
        windows::show_question_box(app, on)
    };
    if let Err(e) = result {
        eprintln!("iSensei: question box: {e}");
    }
}

/// Re-read the monitors and make the overlay windows match them.
pub fn refresh_monitors(app: &AppHandle) -> tauri::Result<Vec<MonitorRect>> {
    let monitors = windows::read_monitors(app)?;
    let state = app.state::<OverlayState>();
    let ready: Vec<String> = {
        let inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.pages.keys().cloned().collect()
    };
    windows::sync_overlays(app, &monitors, &|label| ready.iter().any(|l| l == label))?;
    let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.monitors.clone_from(&monitors);
    // A window for a monitor that went away was closed; its replacement must load again.
    inner.pages.retain(|label, _| {
        monitors
            .iter()
            .any(|m| windows::overlay_label(m.index) == *label)
    });
    Ok(monitors)
}

fn monitors(app: &AppHandle) -> Vec<MonitorRect> {
    let state = app.state::<OverlayState>();
    let inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.monitors.clone()
}

/// Fly the pointer to `to` (global physical pixels). Starts from where the pointer is,
/// or from the user's mouse when the pointer is hidden.
pub fn point_at(
    app: &AppHandle,
    to: Point,
    label: Option<String>,
    show_target: bool,
) -> tauri::Result<()> {
    fly(app, to, label, None, show_target)
}

/// Fly the pointer to `to` and show an answer beside it when it lands (WP5).
pub fn point_at_with_note(app: &AppHandle, to: Point, note: PointNote) -> tauri::Result<()> {
    fly(app, to, None, Some(note), false)
}

fn fly(
    app: &AppHandle,
    to: Point,
    label: Option<String>,
    note: Option<PointNote>,
    show_target: bool,
) -> tauri::Result<()> {
    let monitors = refresh_monitors(app)?;
    let mouse = app.cursor_position().ok().map(|p| Point::new(p.x, p.y));

    let state = app.state::<OverlayState>();
    let (id, legs) = {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let from = inner.pointer.or(mouse).unwrap_or(to);
        let legs = geometry::plan_flight(from, to, &monitors);
        inner.pointer = legs.last().map(|l| l.to);
        inner.flight_id += 1;
        (inner.flight_id, legs)
    };

    let os = platform::backend();
    for m in &monitors {
        if let Some(window) = app.get_webview_window(&windows::overlay_label(m.index)) {
            os.raise_window(&window);
        }
        let event = FlightEvent {
            id,
            monitor: m.clone(),
            legs: legs
                .iter()
                .filter(|l| l.monitor == m.index)
                .cloned()
                .collect(),
            label: label.clone(),
            target: show_target.then_some(to),
            note: note.clone(),
        };
        app.emit_to(windows::overlay_label(m.index), FLIGHT_EVENT, event)?;
    }
    Ok(())
}

/// The flight the pointer shows now, or `None` when it is hidden.
pub fn current_flight(app: &AppHandle) -> Option<u64> {
    let state = app.state::<OverlayState>();
    let inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.pointer.map(|_| inner.flight_id)
}

pub fn hide_pointer(app: &AppHandle) -> tauri::Result<()> {
    crate::voice::stop(app);
    let state = app.state::<OverlayState>();
    state
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pointer = None;
    for label in app
        .webview_windows()
        .into_keys()
        .filter(|l| windows::is_overlay_label(l))
    {
        app.emit_to(label, HIDE_EVENT, ())?;
    }
    Ok(())
}

fn record_page(app: &AppHandle, label: &str, report: PageReport) {
    let state = app.state::<OverlayState>();
    let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.pages.insert(label.to_owned(), report);
}

fn page_report(app: &AppHandle, label: &str) -> Option<PageReport> {
    let state = app.state::<OverlayState>();
    let inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.pages.get(label).cloned()
}
