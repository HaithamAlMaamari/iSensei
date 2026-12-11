//! Placeholder for OSes without a backend yet (macOS, Linux). It compiles, so
//! the app still builds there, but every capability reports "not supported".
//! Add `mac.rs` or `linux.rs` beside `win.rs` to support a new OS.

use super::{Captured, SeeError, Target, WalkLimits, WindowReader};
use crate::see::ocr::RawLine;
use crate::see::types::{Image, UiNode, WindowInfo};

pub struct Backend;

impl WindowReader for Backend {
    fn platform(&self) -> &'static str {
        "unsupported"
    }

    fn find_window(&self, _target: Target) -> Result<Option<WindowInfo>, SeeError> {
        Err(SeeError::NotSupported)
    }

    fn capture(&self, _window: &WindowInfo) -> Result<Captured, SeeError> {
        Err(SeeError::NotSupported)
    }

    fn accessibility_tree(
        &self,
        _window: &WindowInfo,
        _limits: &WalkLimits,
    ) -> Result<Vec<UiNode>, SeeError> {
        Err(SeeError::NotSupported)
    }

    fn ocr_languages(&self) -> Vec<String> {
        Vec::new()
    }

    fn ocr_max_dimension(&self) -> u32 {
        0
    }

    fn ocr(&self, _image: &Image, _language: &str) -> Result<Vec<RawLine>, SeeError> {
        Err(SeeError::NotSupported)
    }
}
