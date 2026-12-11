//! Placeholder for OSes without a backend yet (macOS, Linux). It compiles, so
//! the app still builds there, but every capability reports "not supported".
//! Add `mac.rs` or `linux.rs` beside `win.rs` to support a new OS.

use super::WindowReader;

pub struct Backend;

impl WindowReader for Backend {
    fn platform(&self) -> &'static str {
        "unsupported"
    }
}
