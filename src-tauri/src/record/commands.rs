//! Tauri commands for recording a lesson and listing lessons. Registered in `lib.rs`.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::platform::{InputWatcher, WatchError, backend};
use super::session::{Eyes, Session, Sink};
use super::{RecordState, Running, STATUS_EVENT};
use crate::ask::READ_TIMEOUT;
use crate::ask::flow::error_code;
use crate::see::platform::{PointedElement, SeeError, Target, WindowReader};
use crate::see::types::Snapshot;
use crate::see::{ReadOptions, read_window_blocking};
use crate::settings::MAIN_LABEL;
use crate::sidecar::{ASK_TIMEOUT, QUICK_TIMEOUT, SidecarError, SidecarState};

struct OsEyes;

impl Eyes for OsEyes {
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        crate::see::element_at(&crate::see::platform::backend(), x, y)
    }

    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        read_window_blocking(target, opts.clone(), READ_TIMEOUT)
    }
}

struct SidecarSink(AppHandle);

impl Sink for SidecarSink {
    fn call(&self, method: &str, params: Value) -> Result<Value, SidecarError> {
        self.0
            .state::<SidecarState>()
            .call(method, params, QUICK_TIMEOUT)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Start recording. The next click in another app picks the app; each click,
/// shortcut and bout of typing in it after that is a step.
#[tauri::command]
pub async fn record_start(app: AppHandle, title: String, language: String) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("no_title".into());
    }
    let language = if language == "ar" { "ar" } else { "en" }.to_owned();
    let state = app.state::<RecordState>();
    let mut running = lock(&state.running);
    if running.is_some() {
        return Err("already_recording".into());
    }
    // Throw away anything a crashed recording left in the sidecar.
    let _ = app
        .state::<SidecarState>()
        .call("lessons.record.cancel", json!({}), QUICK_TIMEOUT);

    // Only one of them can watch the mouse, and the person is now the teacher.
    crate::ask::stop_guide(&app);
    let (tx, rx) = mpsc::channel();
    let watching = backend().watch(tx).map_err(|e| match e {
        WatchError::NotSupported => "not_supported".to_owned(),
        WatchError::Os(_) => "failed".to_owned(),
    })?;
    let mut session = Session::new(&title, &language, std::process::id(), None);
    let status = Arc::new(Mutex::new(session.status()));
    let error = Arc::new(Mutex::new(None));
    let (status_w, error_w, app_w) = (status.clone(), error.clone(), app.clone());
    let worker = std::thread::Builder::new()
        .name("isensei-record".into())
        .spawn(move || {
            let sink = SidecarSink(app_w.clone());
            // Ends when watching stops and the channel closes.
            for input in rx {
                if let Err(e) = session.handle(input, &OsEyes, &sink) {
                    *lock(&error_w) = Some(error_code(&e));
                }
                let now = session.status();
                *lock(&status_w) = now.clone();
                let _ = app_w.emit_to(MAIN_LABEL, STATUS_EVENT, now);
            }
        })
        .map_err(|_| "failed".to_owned())?;
    *running = Some(Running {
        watching,
        worker,
        status,
        error,
    });
    Ok(())
}

/// Where the recording is.
#[tauri::command]
pub fn record_status(app: AppHandle) -> Option<Value> {
    let state = app.state::<RecordState>();
    let running = lock(&state.running);
    running.as_ref().map(|r| {
        let mut v = json!(*lock(&r.status));
        v["error"] = json!(*lock(&r.error));
        v
    })
}

/// Stop recording. With `save`, the sidecar drafts the wording and writes the
/// lesson; otherwise everything recorded is thrown away.
#[tauri::command]
pub async fn record_stop(app: AppHandle, save: bool) -> Result<Value, String> {
    let taken = {
        let state = app.state::<RecordState>();
        lock(&state.running).take()
    };
    let Some(r) = taken else {
        return Err("not_recording".into());
    };
    let worker_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        r.watching.stop();
        let _ = r.worker.join(); // every step already seen is sent before saving
        let recorded = lock(&r.status).steps > 0;
        let sidecar = worker_app.state::<SidecarState>();
        if !save || !recorded {
            let _ = sidecar.call("lessons.record.cancel", json!({}), QUICK_TIMEOUT);
            return Ok(json!({"saved": false}));
        }
        let mut out = sidecar
            .call("lessons.record.finish", json!({"draft": true}), ASK_TIMEOUT)
            .map_err(|e| error_code(&e))?;
        out["saved"] = json!(true);
        Ok(out)
    })
    .await
    .unwrap_or_else(|_| Err("failed".into()))
}

/// The lessons iSensei can answer from, and any lesson files it could not load.
#[tauri::command]
pub async fn lessons_list(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<SidecarState>()
            .call("lessons.list", json!({}), QUICK_TIMEOUT)
            .map_err(|e| error_code(&e))
    })
    .await
    .unwrap_or_else(|_| Err("failed".into()))
}
