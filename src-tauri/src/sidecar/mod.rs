//! Python sidecar process. Owned by WP3 (Rust side).
//!
//! Starts `sidecar/` as a child process and talks to it with JSON-RPC over stdio.
//! No network port is opened. API keys never pass through logs.

use tauri::App;

/// Called once at startup from [`crate::run`].
pub fn setup(_app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}
