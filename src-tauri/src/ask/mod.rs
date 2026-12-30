//! The question-to-pointer loop. Owned by WP5.
//!
//! Hotkey → remember the app window in front → typed question → read that window
//! (`see`, with the privacy gate) → `point.ask` in the sidecar (two models must agree)
//! → re-check the control is still there and nothing covers it → fly the pointer with the explanation,
//! or say plainly why not. iSensei only points; it never clicks or types.
//!
//! [`guide`] goes on from there, step by step, when the person asks for it.
//!
//! [`flow`] is plain Rust over two traits and is tested with a fake window and
//! recorded brain replies. [`commands`] wires it to Tauri, the sidecar and the overlay.

mod again;
pub mod commands;
pub mod flow;
pub mod guide;
pub mod on_top;
pub mod recheck;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use tauri::{App, AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

use crate::overlay::platform::OverlayPlatform;
use crate::overlay::{NamedShortcut, register_first};
use crate::record::platform::{InputWatcher, WatchError, Watching};
use crate::see::platform::{PointedElement, SeeError, Target, WindowReader};
use crate::see::types::Snapshot;
use crate::see::{ReadOptions, read_window_blocking};

/// Longest a window read may take before we say we can't see it.
pub const READ_TIMEOUT: Duration = Duration::from_secs(15);
/// A window read while the user typed is used only if it is at most this old.
/// The re-check before pointing still catches anything that moved since.
pub const PREFETCH_MAX_AGE: Duration = Duration::from_secs(45);

/// Event sent to the question box as each phase starts. Payload: [`ProgressEvent`].
pub const PROGRESS_EVENT: &str = "isensei://ask-progress";

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProgressEvent {
    pub id: u64,
    pub phase: flow::Phase,
}

#[derive(Default)]
pub struct AskState {
    /// Bumped by each new question and by cancel; a reply for an older id is dropped.
    generation: AtomicU64,
    /// The app window that was in front when the question box opened.
    remembered: Mutex<Option<u64>>,
    /// That window, read in the background while the user types (in memory only).
    prefetch: Mutex<Option<Prefetch>>,
    /// The step-by-step guide that is running, if any.
    guide: Mutex<Option<RunningGuide>>,
}

/// What a running guide holds. Dropping it stops watching for presses at once, even
/// while the models are still thinking.
struct RunningGuide {
    id: u64,
    events: mpsc::Sender<guide::Event>,
    next: Shortcut,
    _watching: Watching,
}

struct Prefetch {
    handle: u64,
    started: Instant,
    rx: Receiver<Result<Snapshot, SeeError>>,
}

impl AskState {
    pub fn begin(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.drop_prefetch();
    }

    /// Takes the running guide away, which stops watching for presses. With `only`, just
    /// when that guide is still the one running.
    fn take_guide(&self, only: Option<u64>) -> Option<RunningGuide> {
        let mut slot = self.guide.lock().unwrap_or_else(|e| e.into_inner());
        if only.is_some_and(|id| slot.as_ref().is_some_and(|g| g.id != id)) {
            return None;
        }
        slot.take()
    }

    /// Start reading `handle` now, so the answer does not wait for it after Enter.
    fn start_prefetch(&self, handle: u64) {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("isensei-prefetch".into())
            .spawn(move || {
                let read = read_window_blocking(
                    Target::Handle(handle),
                    ReadOptions::default(),
                    READ_TIMEOUT,
                );
                let _ = tx.send(read);
            });
        let mut slot = self.prefetch.lock().unwrap_or_else(|e| e.into_inner());
        *slot = spawned.ok().map(|_| Prefetch {
            handle,
            started: Instant::now(),
            rx,
        });
    }

    /// The background read of `target`, if there is a fresh one. Taken once.
    pub fn take_prefetch(&self, target: Target) -> Option<Receiver<Result<Snapshot, SeeError>>> {
        let p = self
            .prefetch
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()?;
        let fresh = p.started.elapsed() <= PREFETCH_MAX_AGE;
        (fresh && target == Target::Handle(p.handle)).then_some(p.rx)
    }

    /// Forget any background read (the image goes with it).
    pub fn drop_prefetch(&self) {
        self.prefetch
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }

    /// The remembered app window, if any.
    pub fn remembered(&self) -> Option<u64> {
        *self.remembered.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_current(&self, id: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == id
    }

    fn set_remembered(&self, handle: Option<u64>) {
        *self.remembered.lock().unwrap_or_else(|e| e.into_inner()) = handle;
    }

    /// The window to read: the remembered one, else the app window in front now
    /// (iSensei's own windows are skipped either way).
    pub fn target(&self) -> Target {
        match *self.remembered.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(h) => Target::Handle(h),
            None => Target::Foreground {
                skip_process: std::process::id(),
            },
        }
    }
}

/// The "next step" shortcut, registered only while a guide runs: Ctrl+Shift+Enter, or
/// Ctrl+Shift+F9 when another app owns that.
fn next_shortcuts() -> [NamedShortcut; 2] {
    let with = Some(Modifiers::CONTROL | Modifiers::SHIFT);
    [
        (Shortcut::new(with, Code::Enter), "Ctrl+Shift+Enter"),
        (Shortcut::new(with, Code::F9), "Ctrl+Shift+F9"),
    ]
}

pub fn is_next_shortcut(shortcut: &Shortcut) -> bool {
    next_shortcuts().iter().any(|(s, _)| s == shortcut)
}

/// Starts watching for presses for guide `id`. Returns what the person does, and the name
/// of the "next step" shortcut.
fn begin_guide(
    app: &AppHandle,
    id: u64,
) -> Result<(Receiver<guide::Event>, &'static str), WatchError> {
    end_guide(app, None);
    let (tx, rx) = mpsc::channel();
    let presses = tx.clone();
    let watching = crate::record::platform::backend().watch_presses(Box::new(move |x, y| {
        let _ = presses.send(guide::Event::Press { x, y });
    }))?;
    let register = |s| app.global_shortcut().register(s).is_ok();
    let next = register_first(next_shortcuts(), register)
        .ok_or_else(|| WatchError::Os("no free shortcut for the next step".into()))?;
    let state = app.state::<AskState>();
    *state.guide.lock().unwrap_or_else(|e| e.into_inner()) = Some(RunningGuide {
        id,
        events: tx,
        next: next.0,
        _watching: watching,
    });
    Ok((rx, next.1))
}

/// Stops watching for presses. With `only`, just when that guide is still the one
/// running. True when a guide was running.
fn end_guide(app: &AppHandle, only: Option<u64>) -> bool {
    let Some(state) = app.try_state::<AskState>() else {
        return false;
    };
    let Some(ended) = state.take_guide(only) else {
        return false;
    };
    let _ = app.global_shortcut().unregister(ended.next);
    true
}

/// The person put the question away: drop whatever answer comes back, and say nothing more.
pub fn cancel(app: &AppHandle) {
    if let Some(state) = app.try_state::<AskState>() {
        state.cancel();
    }
    crate::voice::stop(app);
}

/// The person stops the guide: the hotkey, or starting to record a lesson.
pub fn stop_guide(app: &AppHandle) {
    if end_guide(app, None) {
        // The guide's thread sees this and shows nothing more.
        app.state::<AskState>().cancel();
        crate::overlay::hide_pointer(app).ok();
    }
}

/// The "next step" shortcut was pressed.
pub fn guide_next(app: &AppHandle) {
    if let Some(state) = app.try_state::<AskState>()
        && let Some(g) = &*state.guide.lock().unwrap_or_else(|e| e.into_inner())
    {
        let _ = g.events.send(guide::Event::Next);
    }
}

/// Called once at startup from [`crate::run`].
pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(AskState::default());
    Ok(())
}

/// The app window in front now, skipping iSensei's own windows. Gives up after
/// `timeout` so a hung app cannot hang the hotkey.
pub fn foreground_handle(timeout: Duration) -> Option<u64> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("isensei-foreground".into())
        .spawn(move || {
            let found = crate::see::platform::backend()
                .find_window(Target::Foreground {
                    skip_process: std::process::id(),
                })
                .ok()
                .flatten()
                .map(|w| w.handle);
            let _ = tx.send(found);
        })
        .ok()?;
    rx.recv_timeout(timeout).ok().flatten()
}

/// The app window in front now, or `None` when iSensei's own question box is in
/// front (or it could not be told). Used by the re-check before pointing: while
/// the box has focus the user has not switched apps, so there is nothing to compare,
/// and guessing the window below the box picks up any always-on-top window.
pub fn other_app_in_front(timeout: Duration) -> Option<u64> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("isensei-in-front".into())
        .spawn(move || {
            let found = crate::see::platform::backend()
                .find_window(Target::Foreground {
                    skip_process: u32::MAX,
                })
                .ok()
                .flatten()
                .filter(|w| w.process_id != std::process::id())
                .map(|w| w.handle);
            let _ = tx.send(found);
        })
        .ok()?;
    rx.recv_timeout(timeout).ok().flatten()
}

/// The control at a screen point. Gives up after `timeout`, so an app that hangs
/// while it is asked cannot hang the answer.
pub fn element_at_within(
    x: i32,
    y: i32,
    timeout: Duration,
) -> Result<Option<PointedElement>, SeeError> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("isensei-on-top".into())
        .spawn(move || {
            let _ = tx.send(crate::see::element_at(
                &crate::see::platform::backend(),
                x,
                y,
            ));
        })
        .map_err(|e| SeeError::Os(e.to_string()))?;
    rx.recv_timeout(timeout)
        .unwrap_or_else(|_| Err(SeeError::Os("timed out".into())))
}

/// Called by the hotkey just before the question box opens: remember which app
/// the user is asking about, before our box takes focus, and start reading it
/// while the user types.
pub fn remember_foreground(app: &AppHandle) {
    let handle = foreground_handle(Duration::from_millis(400));
    if let Some(state) = app.try_state::<AskState>() {
        state.set_remembered(handle);
        match handle {
            Some(h) => {
                state.start_prefetch(h);
                crate::sidecar::connect_ahead(app);
            }
            None => state.drop_prefetch(),
        }
    }
}

/// Hand keyboard focus back to the app the user asked about, before the question
/// box hides. Otherwise Windows activates iSensei's next window (the main window),
/// which then pops up over the user's app. This only moves focus; no input is sent.
pub fn give_back_focus(app: &AppHandle) {
    let Some(handle) = app.try_state::<AskState>().and_then(|s| s.remembered()) else {
        return;
    };
    crate::overlay::platform::backend().activate_window(handle);
}

#[cfg(test)]
mod guide_tests;
#[cfg(test)]
mod tests;
