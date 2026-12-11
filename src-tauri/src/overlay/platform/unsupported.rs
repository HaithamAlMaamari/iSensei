//! Placeholder for OSes without a backend yet (macOS, Linux). It compiles, so
//! the app still builds there, but every capability reports "not supported".
//! Add `mac.rs` or `linux.rs` beside `win.rs` to support a new OS.

use super::{OverlayPlatform, WindowFlags};

pub struct Backend;

impl OverlayPlatform for Backend {
    fn platform(&self) -> &'static str {
        "unsupported"
    }

    fn window_flags(&self, _window: &tauri::WebviewWindow) -> Option<WindowFlags> {
        None
    }

    fn dpi_awareness(&self) -> &'static str {
        "unknown"
    }

    fn activate_window(&self, _handle: u64) -> bool {
        false
    }

    fn raise_window(&self, _window: &tauri::WebviewWindow) -> bool {
        false
    }
}
