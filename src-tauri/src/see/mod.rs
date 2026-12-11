//! See one app window. Owned by WP2.
//!
//! Capture only the foreground app window (never the overlay, never the whole
//! screen), read its UI Automation tree, and run Windows OCR. Results describe
//! targets by name, type and nearby text; rectangles are for this moment only and
//! are never stored in lessons.

pub mod platform;

use tauri::App;

/// Called once at startup from [`crate::run`].
pub fn setup(_app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}
