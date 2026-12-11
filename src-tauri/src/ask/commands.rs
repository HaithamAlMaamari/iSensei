//! Tauri commands for asking a question. Registered in `lib.rs`.

use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::flow::{self, Brain, Eyes, Kind, Outcome, Phase, Question};
use super::{AskState, PROGRESS_EVENT, ProgressEvent, other_app_in_front};
use crate::overlay::{self, PointNote, geometry::Point, windows::QUESTION_LABEL};
use crate::see::platform::{SeeError, Target};
use crate::see::types::Snapshot;
use crate::see::{ReadOptions, read_window_blocking};
use crate::sidecar::{ASK_TIMEOUT, SidecarError, SidecarState};

/// Longest a window read may take before we say we can't see it.
const READ_TIMEOUT: Duration = Duration::from_secs(15);

struct OsEyes;

impl Eyes for OsEyes {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        read_window_blocking(target, opts.clone(), READ_TIMEOUT)
    }

    fn foreground(&self) -> Option<u64> {
        other_app_in_front(Duration::from_secs(2))
    }
}

struct SidecarBrain<'a>(&'a SidecarState);

impl Brain for SidecarBrain<'_> {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
        self.0.call("point.ask", params, ASK_TIMEOUT)
    }
}

/// Ask a typed question about the app window that was in front when the box opened.
///
/// Progress goes to the question box as [`PROGRESS_EVENT`]. On `point`, the box hides
/// (focus goes back to the app) and the pointer flies there with the explanation.
/// Every other outcome is returned for the box to show; the overlay is untouched.
#[tauri::command]
pub async fn ask_question(app: AppHandle, text: String) -> Result<Outcome, String> {
    let state = app.state::<AskState>();
    let id = state.begin();
    let q = Question {
        text,
        target: state.target(),
    };
    overlay::hide_pointer(&app).ok();

    let worker = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let sidecar = worker.state::<SidecarState>();
        let mut progress = |phase: Phase| {
            if worker.state::<AskState>().is_current(id) {
                let _ = worker.emit_to(QUESTION_LABEL, PROGRESS_EVENT, ProgressEvent { id, phase });
            }
        };
        flow::run(&OsEyes, &SidecarBrain(&sidecar), &q, &mut progress)
    })
    .await
    .unwrap_or_else(|_| Outcome::new(Kind::Error, "failed"));

    if !state.is_current(id) {
        return Ok(Outcome::new(Kind::Cancelled, "cancelled"));
    }
    if outcome.kind == Kind::Point
        && let Some(p) = outcome.point
    {
        overlay::windows::hide_question_box(&app).map_err(|e| e.to_string())?;
        let note = PointNote {
            language: outcome.language.clone().unwrap_or_default(),
            explanation: outcome.explanation.clone(),
            risk: outcome.risk.clone(),
            best_guess: outcome.best_guess,
            less_sure: outcome.less_sure,
            one_model_only: outcome.one_model_only,
            disabled: outcome.target.as_ref().is_some_and(|t| !t.enabled),
        };
        overlay::point_at_with_note(&app, Point::new(p.x, p.y), note).map_err(|e| e.to_string())?;
    }
    Ok(outcome)
}

/// Esc while working, or the box closed: drop whatever answer comes back.
#[tauri::command]
pub fn cancel_question(app: AppHandle) {
    app.state::<AskState>().cancel();
}
