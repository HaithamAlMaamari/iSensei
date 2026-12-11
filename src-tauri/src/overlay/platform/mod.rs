//! Platform boundary for `overlay`.
//!
//! Everything OS-specific lives below this line, one file per OS. The rest of
//! the app (brain, sidecar, UI) only sees the [`OverlayPlatform`] trait, so a macOS or
//! Linux backend is a new file here, not a rewrite. v0.1 ships Windows only.
//!
//! Window creation itself uses Tauri's cross-platform builder (see `overlay::windows`).
//! This layer only reads back what the OS actually applied, so the on-PC check can
//! confirm click-through and no-focus instead of trusting the builder.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use self::win::Backend;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::Backend;

use serde::Serialize;

/// Window flags as the OS reports them, for diagnostics. Plain booleans only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowFlags {
    /// Clicking the window never makes it the active window (keeps focus in the user's app).
    pub no_activate: bool,
    /// Mouse input passes through to the window underneath.
    pub click_through: bool,
    /// Drawn above normal windows.
    pub topmost: bool,
    /// Left out of screen captures (we keep this off so demos can be recorded).
    pub hidden_from_capture: bool,
}

/// What the rest of the app may ask of the OS: it sets up overlay windows (click-through, no focus, per-monitor DPI).
/// Work packages add methods here, with plain cross-platform types.
pub trait OverlayPlatform {
    /// Short name of the backend, for logs and bug reports.
    fn platform(&self) -> &'static str;

    /// The flags the OS applied to `window`, or `None` where the backend cannot tell.
    fn window_flags(&self, window: &tauri::WebviewWindow) -> Option<WindowFlags>;

    /// This process's DPI awareness, e.g. "per-monitor-v2". All geometry assumes per-monitor-v2.
    fn dpi_awareness(&self) -> &'static str;

    /// Give keyboard focus back to the user's app window (an opaque handle from `see`)
    /// while iSensei still has focus. Moves focus only; never sends input. `false` if
    /// the OS refused or the window is gone.
    fn activate_window(&self, handle: u64) -> bool;

    /// Put `window` back at the top of the always-on-top windows, without focusing it.
    /// Some apps (Paint on Windows 11) can end up above an always-on-top overlay, so the
    /// overlay re-raises itself before each flight. `false` where the OS refused.
    fn raise_window(&self, window: &tauri::WebviewWindow) -> bool;
}

/// The backend for the OS this build targets.
pub fn backend() -> Backend {
    Backend
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_names_its_platform() {
        assert!(!backend().platform().is_empty());
        assert!(!backend().dpi_awareness().is_empty());
    }
}
