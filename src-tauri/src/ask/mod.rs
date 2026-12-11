//! The question-to-pointer loop. Owned by WP5.
//!
//! Hotkey → remember the app window in front → typed question → read that window
//! (`see`, with the privacy gate) → `point.ask` in the sidecar (two models must agree)
//! → re-check the control is still there → fly the pointer with the explanation,
//! or say plainly why not. iSensei only points; it never clicks or types.
//!
//! [`flow`] is plain Rust over two traits and is tested with a fake window and
//! recorded brain replies. [`commands`] wires it to Tauri, the sidecar and the overlay.

pub mod commands;
pub mod flow;
pub mod recheck;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{App, AppHandle, Manager};

use crate::see::platform::{Target, WindowReader};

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
}

impl AskState {
    pub fn begin(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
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

/// Called by the hotkey just before the question box opens: remember which app
/// the user is asking about, before our box takes focus.
pub fn remember_foreground(app: &AppHandle) {
    let handle = foreground_handle(Duration::from_millis(400));
    if let Some(state) = app.try_state::<AskState>() {
        state.set_remembered(handle);
    }
}

#[cfg(test)]
mod tests;
