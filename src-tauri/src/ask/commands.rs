//! Tauri commands for asking a question. Registered in `lib.rs`.

use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::flow::{self, Brain, Eyes, Kind, Outcome, Phase, Question};
use super::on_top::{OnTop, on_top};
use super::{
    AskState, PROGRESS_EVENT, ProgressEvent, READ_TIMEOUT, element_at_within, other_app_in_front,
};
use crate::overlay::{self, PointNote, geometry::Point, windows::QUESTION_LABEL};
use crate::see::platform::{PointedElement, SeeError, Target, WindowReader, backend};
use crate::see::types::{Snapshot, WindowInfo};
use crate::see::{ReadOptions, read_window_blocking};
use crate::sidecar::{ASK_TIMEOUT, SidecarError, SidecarState};

struct OsEyes;

impl Eyes for OsEyes {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        read_window_blocking(target, opts.clone(), READ_TIMEOUT)
    }

    fn foreground(&self) -> Option<u64> {
        other_app_in_front(Duration::from_secs(2))
    }

    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        element_at_within(x, y, Duration::from_secs(2))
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
    let target = state.target();
    let prefetch = state.take_prefetch(target);
    overlay::hide_pointer(&app).ok();
    crate::voice::stop(&app);

    let worker = app.clone();
    let mut outcome = tauri::async_runtime::spawn_blocking(move || {
        // The window read started when the hotkey opened the box; wait for it here.
        let waited = std::time::Instant::now();
        let prefetched = prefetch
            .and_then(|rx| rx.recv_timeout(READ_TIMEOUT).ok())
            .and_then(Result::ok);
        let q = Question {
            text,
            target,
            prefetched,
        };
        let sidecar = worker.state::<SidecarState>();
        let mut progress = |phase: Phase| {
            if worker.state::<AskState>().is_current(id) {
                let _ = worker.emit_to(QUESTION_LABEL, PROGRESS_EVENT, ProgressEvent { id, phase });
            }
        };
        let wait = u64::try_from(waited.elapsed().as_millis()).unwrap_or(0);
        let mut out = flow::run(&OsEyes, &SidecarBrain(&sidecar), &q, &mut progress);
        if matches!(out.kind, Kind::Point | Kind::Answer)
            && let Some(lang) = out.language.as_deref()
        {
            out.voice_missing = crate::voice::warn_missing_voice(&worker, lang);
        }
        out.timings.read += wait;
        out.timings.total += wait;
        let t = &out.timings;
        // Timings only: never the question, the answer or any pixels.
        eprintln!(
            "[ask] {:?} in {} ms: read {} ms{}, brain {} ms (models {} ms, {} round(s)), recheck {} ms",
            out.kind,
            t.total,
            t.read,
            if t.prefetched { " (read while typing)" } else { "" },
            t.brain,
            t.models,
            t.rounds,
            t.recheck,
        );
        out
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
        let mut p = p;
        if let Some((chosen, place)) = outcome.look_again.take() {
            // The box was over the control; now that it is hidden, look again.
            let found = tauri::async_runtime::spawn_blocking(move || {
                std::thread::sleep(BOX_GONE);
                on_top(&chosen, &place, std::process::id(), |x, y| {
                    OsEyes.element_at(x, y)
                })
            })
            .await
            .unwrap_or(OnTop::Covered);
            if !state.is_current(id) {
                return Ok(Outcome::new(Kind::Cancelled, "cancelled"));
            }
            match found {
                OnTop::Clear(at) => p = at,
                OnTop::Covered | OnTop::BehindUs(_) => {
                    outcome.cover();
                    overlay::windows::show_question_box(&app, None).map_err(|e| e.to_string())?;
                    return Ok(outcome);
                }
            }
        }
        let note = PointNote {
            language: outcome.language.clone().unwrap_or_default(),
            explanation: outcome.explanation.clone(),
            risk: outcome.risk.clone(),
            best_guess: outcome.best_guess,
            less_sure: outcome.less_sure,
            one_model_only: outcome.one_model_only,
            disabled: outcome.target.as_ref().is_some_and(|t| !t.enabled),
            voice_missing: outcome.voice_missing,
            lesson: outcome.lesson.clone(),
            doc: outcome.doc.clone(),
        };
        overlay::point_at_with_note(&app, Point::new(p.x, p.y), note).map_err(|e| e.to_string())?;
        if let Target::Handle(window) = target {
            watch_pointed_window(app.clone(), window);
        }
    }
    Ok(outcome)
}

/// Time for a hidden question box to leave the screen.
const BOX_GONE: Duration = Duration::from_millis(80);

/// How often, and for how long, the pointed-at window is watched. Matches the
/// overlay's own 60 s before it hides a landed answer.
const WATCH_EVERY: Duration = Duration::from_millis(500);
const WATCH_FOR: Duration = Duration::from_secs(65);

/// Hide the pointer as soon as the window it points into is minimised or closed,
/// or another app comes to the front over it, instead of leaving it over whatever
/// is now on top. Menus and dialogs of the same app keep it. Stops when the
/// pointer moves on (a new flight) or is hidden.
fn watch_pointed_window(app: AppHandle, window: u64) {
    let Some(flight) = overlay::current_flight(&app) else {
        return;
    };
    std::thread::spawn(move || {
        let reader = backend();
        let own = Target::Foreground {
            skip_process: std::process::id(),
        };
        let started = std::time::Instant::now();
        while started.elapsed() < WATCH_FOR {
            std::thread::sleep(WATCH_EVERY);
            if overlay::current_flight(&app) != Some(flight) {
                return;
            }
            let pointed = reader.find_window(Target::Handle(window));
            let front = reader.find_window(own).ok().flatten();
            if pointer_should_hide(&pointed, front.as_ref()) {
                overlay::hide_pointer(&app).ok();
                crate::voice::stop(&app);
                return;
            }
        }
    });
}

/// `pointed` is what the OS says about the window the pointer is in; `front` is
/// the app window in front, iSensei's own windows passed over.
fn pointer_should_hide(
    pointed: &Result<Option<WindowInfo>, SeeError>,
    front: Option<&WindowInfo>,
) -> bool {
    match pointed {
        Ok(Some(w)) => w.minimized || front.is_some_and(|f| f.process_id != w.process_id),
        Ok(None) | Err(SeeError::WindowGone) => true,
        Err(_) => false, // can't tell: leave it to the overlay's own timer
    }
}

/// Esc while working, or the box closed: drop whatever answer comes back.
#[tauri::command]
pub fn cancel_question(app: AppHandle) {
    app.state::<AskState>().cancel();
    crate::voice::stop(&app);
}

#[cfg(test)]
mod watch_tests {
    use super::*;

    fn window(process_id: u32, minimized: bool) -> WindowInfo {
        WindowInfo {
            handle: 1,
            process_id,
            process_name: String::new(),
            title: String::new(),
            class_name: String::new(),
            owner_title: String::new(),
            rect: Default::default(),
            scale: 1.0,
            rtl_layout: false,
            minimized,
            elevated_above_us: None,
        }
    }

    #[test]
    fn pointer_stays_while_its_app_is_in_front() {
        let app = window(10, false);
        assert!(!pointer_should_hide(&Ok(Some(app.clone())), Some(&app)));
        // A menu or dialog of the same app.
        assert!(!pointer_should_hide(
            &Ok(Some(app)),
            Some(&window(10, false))
        ));
    }

    #[test]
    fn pointer_hides_when_another_app_covers_it() {
        assert!(pointer_should_hide(
            &Ok(Some(window(10, false))),
            Some(&window(20, false))
        ));
    }

    #[test]
    fn pointer_hides_when_its_window_is_minimised_or_gone() {
        assert!(pointer_should_hide(&Ok(Some(window(10, true))), None));
        assert!(pointer_should_hide(&Ok(None), None));
        assert!(pointer_should_hide(&Err(SeeError::WindowGone), None));
    }

    #[test]
    fn pointer_stays_when_it_cant_tell() {
        assert!(!pointer_should_hide(&Ok(Some(window(10, false))), None));
    }
}
