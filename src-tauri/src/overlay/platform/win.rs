//! Windows backend: WS_EX_TRANSPARENT / WS_EX_NOACTIVATE / WS_EX_LAYERED, per-monitor-v2 DPI.

use super::OverlayPlatform;

pub struct Backend;

impl OverlayPlatform for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }
}
