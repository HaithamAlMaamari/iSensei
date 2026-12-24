//! Platform boundary for watching a person's own clicks and keys: both while they record
//! a lesson, mouse presses only while iSensei guides them step by step.
//!
//! Watching only. Nothing here can send a click or a key. A recording ignores input that
//! another program injected, so a lesson is always what a person did. A guide takes
//! injected presses: over remote desktop the person's own presses arrive like that.
//! Typed characters are never reported, only that something was typed.
//!
//! Mapping for later: low-level hooks on Windows ↔ CGEventTap (listen-only) on macOS
//! ↔ AT-SPI device events on Linux.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use self::win::Backend;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::Backend;

use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// One thing the teacher did. Positions are global physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A mouse button went down (before the app acts on it).
    Click {
        x: i32,
        y: i32,
        button: Button,
        /// Milliseconds on the OS clock, to tell a double click.
        time_ms: u32,
    },
    /// A shortcut or a named key, e.g. `Ctrl+S`, `Enter`, `F5`.
    Key { chord: String },
    /// A character was typed. Which one is never known here.
    Typed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchError {
    NotSupported,
    Os(String),
}

impl std::fmt::Display for WatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WatchError::NotSupported => write!(f, "recording is not supported on this OS yet"),
            WatchError::Os(m) => write!(f, "OS call failed: {m}"),
        }
    }
}

/// Stops watching when dropped or when [`Watching::stop`] is called.
pub struct Watching {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl Watching {
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }

    pub fn stop(mut self) {
        if let Some(f) = self.stop.take() {
            f();
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(f) = self.stop.take() {
            f();
        }
    }
}

/// Told where a mouse button went down. Must return at once.
pub type OnPress = Box<dyn Fn(i32, i32) + Send>;

/// What `record` and a step-by-step guide may ask of the OS. One watcher at a time.
pub trait InputWatcher {
    fn platform(&self) -> &'static str;

    /// Start reporting the person's clicks and keys to `tx` until the returned
    /// handle is stopped.
    fn watch(&self, tx: Sender<Input>) -> Result<Watching, WatchError>;

    /// Report only where the person presses a mouse button, for a step-by-step guide.
    /// The keyboard is not watched at all.
    fn watch_presses(&self, on_press: OnPress) -> Result<Watching, WatchError>;
}

pub fn backend() -> Backend {
    Backend
}
