//! Windows backend: UI Automation, Windows.Graphics.Capture, Windows.Media.Ocr.

use super::WindowReader;

pub struct Backend;

impl WindowReader for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }
}
