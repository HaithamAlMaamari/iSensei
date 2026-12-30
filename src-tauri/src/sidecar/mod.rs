//! Python sidecar process. Owned by WP3 (Rust side).
//!
//! Starts `sidecar/` as a child process and talks to it with JSON-RPC over stdio
//! (method list: `sidecar/src/isensei_sidecar/methods.py`). No network port is
//! opened. API keys never pass through logs.

pub mod process;
pub mod rpc;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{App, AppHandle, Manager};

pub use rpc::SidecarError;

use process::{Sidecar, resolve_launch};

/// Long enough for two models to answer with a screenshot; the sidecar enforces
/// its own per-provider timeouts below this.
pub const ASK_TIMEOUT: Duration = Duration::from_secs(150);
pub const QUICK_TIMEOUT: Duration = Duration::from_secs(20);

/// The app's one sidecar, started on first use and restarted if it died.
#[derive(Default)]
pub struct SidecarState {
    inner: Mutex<Option<Arc<Sidecar>>>,
}

impl SidecarState {
    fn running(&self) -> Result<Arc<Sidecar>, SidecarError> {
        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(sidecar) = guard.as_ref().filter(|s| s.is_running()) {
            return Ok(sidecar.clone());
        }
        *guard = None; // let a dead one go first
        let sidecar = Arc::new(Sidecar::spawn(&resolve_launch()?)?);
        *guard = Some(sidecar.clone());
        Ok(sidecar)
    }

    /// Call a sidecar method, starting the sidecar if needed. Calls from many
    /// threads run concurrently; the lock is held only to start the process.
    pub fn call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, SidecarError> {
        self.running()?.client.call(method, params, timeout)
    }
}

/// Called once at startup from [`crate::run`], which already manages
/// [`SidecarState`]. Starts the sidecar in the
/// background so the first question does not wait for Python to load.
pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        let state = handle.state::<SidecarState>();
        if let Err(err) = state.call("system.ping", json!({}), QUICK_TIMEOUT) {
            eprintln!("[sidecar] not available yet: {err}");
        }
    });
    Ok(())
}

/// A question is likely soon: connect to the models' providers in the background, so that
/// it doesn't wait for that. Sends nothing about the question or the screen.
pub fn connect_ahead(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<SidecarState>();
        // The question itself reports what is wrong.
        let _ = state.call("models.connect", json!({}), QUICK_TIMEOUT);
    });
}

pub mod commands {
    use super::{QUICK_TIMEOUT, SidecarError, SidecarState};
    use serde_json::{Value, json};
    use tauri::State;

    /// Is the sidecar up? Returns its version. For the main window and bug reports.
    #[tauri::command]
    pub async fn sidecar_ping(state: State<'_, SidecarState>) -> Result<Value, SidecarError> {
        state.call("system.ping", json!({}), QUICK_TIMEOUT)
    }
}
