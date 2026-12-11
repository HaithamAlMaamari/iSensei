//! Cursor overlay and question box windows. Owned by WP1.
//!
//! One transparent, click-through, non-activating window per monitor, plus a
//! small focusable question box. The overlay only draws; it never sends input.

pub mod platform;

use tauri::App;

/// Called once at startup from [`crate::run`].
pub fn setup(_app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}
