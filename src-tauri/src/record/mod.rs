//! Recording a lesson (v0.1.4): the teacher does a task once in one app and iSensei
//! saves it as a lesson the sidecar answers from first.
//!
//! Recording only watches. It notes which control each click landed on (asked of
//! the OS at mouse-down, before the app acts on it) and a picture of the window,
//! and sends each step to the sidecar, which keeps a small masked cut-out and
//! writes nothing until the teacher stops. Typed text is never known here, only
//! that a field was typed into. iSensei never clicks or types for anyone.
//!
//! [`session`] is plain Rust over two traits, tested with a fake screen and a fake
//! sidecar. [`platform`] watches the OS input (Windows only for now). [`commands`]
//! wires them to Tauri.

pub mod commands;
pub mod platform;
pub mod session;

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use tauri::{App, Manager};

use platform::Watching;
use session::Status;

/// Event sent to the main window after each step. Payload: [`Status`].
pub const STATUS_EVENT: &str = "isensei://record";

struct Running {
    watching: Watching,
    worker: JoinHandle<()>,
    status: Arc<Mutex<Status>>,
    /// The last sidecar error, if a step could not be saved.
    error: Arc<Mutex<Option<String>>>,
}

#[derive(Default)]
pub struct RecordState {
    running: Mutex<Option<Running>>,
}

/// Called once at startup from [`crate::run`].
pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(RecordState::default());
    Ok(())
}

#[cfg(test)]
mod tests;
