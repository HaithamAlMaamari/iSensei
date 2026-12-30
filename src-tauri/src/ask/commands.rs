//! Tauri commands for asking a question. Registered in `lib.rs`.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::flow::{self, Brain, Cover, Eyes, Kind, Outcome, Phase, Pointed, Question, ScreenPoint};
use super::guide::{self, Event, Shown, Stage, State};
use super::on_top::{OnTop, on_top};
use super::{
    AskState, PROGRESS_EVENT, ProgressEvent, READ_TIMEOUT, begin_guide, element_at_within,
    other_app_in_front,
};
use crate::overlay::{self, GuideNote, PointNote, geometry::Point, windows::QUESTION_LABEL};
use crate::see::platform::{PointedElement, SeeError, Target, WindowReader, backend};
use crate::see::types::{Snapshot, WindowInfo};
use crate::see::{ReadOptions, Reading, Taken, read_window_blocking, take_window_blocking};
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

    fn window(&self, handle: u64) -> Option<WindowInfo> {
        window_of(Target::Handle(handle))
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
/// With `guide`, iSensei then goes on step by step ([`super::guide`]).
#[tauri::command]
pub async fn ask_question(
    app: AppHandle,
    text: String,
    guide: Option<bool>,
) -> Result<Outcome, String> {
    let state = app.state::<AskState>();
    let id = state.begin();
    super::end_guide(&app, None);
    let goal = text.clone();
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
            guide: None,
            guiding: guide.unwrap_or(false),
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
    let guide = guide.unwrap_or(false);
    // A lesson can start with a step that has nothing to point at (a shortcut key).
    if guide
        && outcome.kind == Kind::Answer
        && outcome.lesson.is_some()
        && let Some(window) = window_of(target)
        && let Ok(guide) = begin_guide(&app, id)
    {
        overlay::windows::hide_question_box(&app).map_err(|e| e.to_string())?;
        outcome.guiding = true;
        spawn_guide(&app, id, guide, goal, window, outcome.clone(), false);
        return Ok(outcome);
    }
    if outcome.hidden.is_some() {
        return covered(&app, id, outcome, guide, goal);
    }
    if outcome.kind == Kind::Point
        && let Some(p) = outcome.point
    {
        overlay::windows::hide_question_box(&app).map_err(|e| e.to_string())?;
        let mut p = p;
        if let Some(at) = outcome.pointed.clone().filter(|p| p.behind_us) {
            // The box was over the control; now that it is hidden, look again.
            let found =
                tauri::async_runtime::spawn_blocking(move || once_box_is_gone(&OsEyes, &at))
                    .await
                    .unwrap_or_else(|_| Err(Cover::default()));
            if !state.is_current(id) {
                return Ok(Outcome::new(Kind::Cancelled, "cancelled"));
            }
            match found {
                Ok(at) => p = at,
                Err(by) => {
                    outcome.cover(by);
                    return covered(&app, id, outcome, guide, goal);
                }
            }
        }
        outcome.point = Some(p);
        let window = outcome.pointed.as_ref().map(|p| p.window.clone());
        let started = match window.filter(|_| guide) {
            Some(w) => match begin_guide(&app, id) {
                Ok(begun) => Some((w, begun)),
                Err(e) => {
                    eprintln!("[guide] can't watch for presses: {e}");
                    None
                }
            },
            None => None,
        };
        outcome.guiding = started.is_some();
        let next = started.as_ref().map_or("", |(_, (_, next))| *next);
        let note = note_for(&outcome, guide, next);
        overlay::point_at_with_note(&app, Point::new(p.x, p.y), note).map_err(|e| e.to_string())?;
        if let Some((window, begun)) = started {
            spawn_guide(&app, id, begun, goal, window, outcome.clone(), true);
        } else if let Target::Handle(window) = target {
            watch_pointed_window(app.clone(), window);
        }
    }
    Ok(outcome)
}

/// The first answer's control has something on top of it. A guide says what, and points
/// once it is gone. Without one the question box says it.
fn covered(
    app: &AppHandle,
    id: u64,
    mut outcome: Outcome,
    guide: bool,
    goal: String,
) -> Result<Outcome, String> {
    let window = outcome.hidden.as_ref().map(|p| p.window.clone());
    if let Some(window) = window.filter(|_| guide)
        && let Ok(begun) = begin_guide(app, id)
    {
        overlay::windows::hide_question_box(app).map_err(|e| e.to_string())?;
        outcome.guiding = true;
        spawn_guide(app, id, begun, goal, window, outcome.clone(), false);
    } else {
        overlay::windows::show_question_box(app, None).map_err(|e| e.to_string())?;
    }
    Ok(outcome)
}

/// Where to point once the question box has left the screen, or what is still on top of
/// the control. The box can take a moment to go, so it is looked at more than once.
fn once_box_is_gone(eyes: &dyn Eyes, p: &Pointed) -> Result<ScreenPoint, Cover> {
    let started = Instant::now();
    loop {
        std::thread::sleep(BOX_GONE);
        let look = |x, y| eyes.element_at(x, y);
        match on_top(&p.chosen, &p.place, std::process::id(), look) {
            OnTop::Clear(at) => return Ok(at),
            OnTop::Covered => return Err(flow::cover_of(eyes, p)),
            OnTop::BehindUs(_) if started.elapsed() < BOX_GONE_BY => {}
            OnTop::BehindUs(_) => {
                return Err(Cover {
                    name: String::new(),
                    ours: true,
                });
            }
        }
    }
}

/// The bubble beside the pointer. `guide`: the person asked to be guided step by step.
fn note_for(outcome: &Outcome, guide: bool, next: &str) -> PointNote {
    let pointed = outcome.pointed.as_ref();
    PointNote {
        language: outcome.language.clone().unwrap_or_default(),
        explanation: outcome.explanation.clone(),
        risk: outcome.risk.clone(),
        best_guess: outcome.best_guess,
        less_sure: outcome.less_sure,
        one_model_only: outcome.one_model_only,
        disabled: outcome.target.as_ref().is_some_and(|t| !t.enabled),
        beside: pointed.and_then(Pointed::keep_clear),
        opens: pointed.is_some_and(|p| opens_a_list(&p.chosen.control_type)),
        voice_missing: outcome.voice_missing,
        lesson: outcome.lesson.clone(),
        doc: outcome.doc.clone(),
        guide: guide.then(|| GuideNote {
            typing: pointed.is_some_and(|p| guide::takes_text(&p.chosen.control_type)),
            next: next.to_owned(),
            unavailable: !outcome.guiding,
        }),
    }
}

/// Controls that open a list or a menu under them, or beside them.
fn opens_a_list(control_type: &str) -> bool {
    matches!(control_type, "SplitButton" | "MenuItem" | "ComboBox")
}

/// Event sent to the question box page for each thing a guide shows after its first
/// answer, to read it aloud and keep or clear the question. Payload: [`Shown`].
const GUIDE_EVENT: &str = "isensei://guide";

/// The real [`Stage`]: this PC, the overlay and the person.
struct GuideStage {
    app: AppHandle,
    id: u64,
    events: Receiver<Event>,
    /// Name of the "next step" shortcut.
    next: &'static str,
    started: Instant,
    /// The app's window, to pick the monitor for the cards.
    near: Mutex<Point>,
}

impl Eyes for GuideStage {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        OsEyes.read(target, opts)
    }

    fn foreground(&self) -> Option<u64> {
        OsEyes.foreground()
    }

    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        OsEyes.element_at(x, y)
    }

    fn window(&self, handle: u64) -> Option<WindowInfo> {
        OsEyes.window(handle)
    }
}

impl Stage for GuideStage {
    fn front(&self) -> Option<WindowInfo> {
        let w = window_of(Target::Foreground {
            skip_process: std::process::id(),
        })?;
        let (x, y) = w.rect.center();
        *self.near.lock().unwrap_or_else(|e| e.into_inner()) = Point::new(x, y);
        Some(w)
    }

    fn wait(&self, most: Duration) -> Option<Event> {
        match self.events.recv_timeout(most) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                // The guide was stopped; `running` says so. Don't spin meanwhile.
                std::thread::sleep(most.min(Duration::from_millis(50)));
                None
            }
        }
    }

    fn clock(&self) -> Duration {
        self.started.elapsed()
    }

    fn running(&self) -> bool {
        self.app.state::<AskState>().is_current(self.id)
    }

    fn take(&self, window: u64) -> Result<(Snapshot, Taken), SeeError> {
        let walk = ReadOptions::default().walk;
        take_window_blocking(
            Target::Handle(window),
            walk,
            flow::watch_options(),
            READ_TIMEOUT,
        )
    }

    fn read_on(&self, taken: Taken) -> Option<Reading> {
        Reading::start(taken, ReadOptions::default()).ok()
    }

    fn finished(&self, reading: Reading) -> Option<Snapshot> {
        reading.done(READ_TIMEOUT).ok()
    }

    fn show(&self, mut shown: Shown) {
        shown.next = self.next;
        if shown.state == State::Looking && shown.opened.is_none() {
            // The next question follows once the window is still.
            crate::sidecar::connect_ahead(&self.app);
        }
        let drawn = match (&shown.state, &shown.outcome) {
            (State::Step | State::Moved, Some(o)) if o.point.is_some() => {
                let mut o = o.clone();
                o.guiding = true;
                let at = o
                    .point
                    .map_or(Point::new(0.0, 0.0), |p| Point::new(p.x, p.y));
                overlay::point_at_with_note(&self.app, at, note_for(&o, true, self.next))
            }
            _ => {
                let near = *self.near.lock().unwrap_or_else(|e| e.into_inner());
                overlay::show_card(&self.app, Some(near), &shown)
            }
        };
        if let Err(e) = drawn {
            eprintln!("[guide] {e}");
        }
        let _ = self.app.emit_to(QUESTION_LABEL, GUIDE_EVENT, shown);
    }
}

fn spawn_guide(
    app: &AppHandle,
    id: u64,
    (events, next): (Receiver<Event>, &'static str),
    goal: String,
    window: WindowInfo,
    first: Outcome,
    first_shown: bool,
) {
    let (x, y) = window.rect.center();
    let stage = GuideStage {
        app: app.clone(),
        id,
        events,
        next,
        started: Instant::now(),
        near: Mutex::new(Point::new(x, y)),
    };
    std::thread::spawn(move || {
        let sidecar = stage.app.state::<SidecarState>();
        guide::run(
            &stage,
            &SidecarBrain(&sidecar),
            &goal,
            &window,
            first,
            first_shown,
        );
        super::end_guide(&stage.app, Some(id));
    });
}

/// The window a target means now. Gives up after 2 s, so a hung app can't hang us.
fn window_of(target: Target) -> Option<WindowInfo> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(backend().find_window(target).ok().flatten());
    });
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

/// Time for a hidden question box to leave the screen.
const BOX_GONE: Duration = Duration::from_millis(80);
/// Longest it is waited for. After that it is another of iSensei's windows.
const BOX_GONE_BY: Duration = Duration::from_secs(1);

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
            owner_rect: None,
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

#[cfg(test)]
mod box_tests {
    use std::cell::Cell;

    use super::*;
    use crate::ask::again::Around;
    use crate::ask::on_top::Place;
    use crate::ask::recheck::Chosen;
    use crate::ask::tests::{node, window};
    use crate::see::types::Rect;

    /// Whose window is on top: iSensei's for the first looks, then `then`.
    struct Top {
        ours_for: Cell<u32>,
        then: (u32, u64),
    }

    impl Eyes for Top {
        fn read(&self, _: Target, _: &ReadOptions) -> Result<Snapshot, SeeError> {
            Err(SeeError::NotSupported)
        }
        fn foreground(&self) -> Option<u64> {
            None
        }
        fn element_at(&self, _: i32, _: i32) -> Result<Option<PointedElement>, SeeError> {
            let left = self.ours_for.get();
            self.ours_for.set(left.saturating_sub(1));
            let (process_id, handle) = if left > 0 {
                (std::process::id(), 50)
            } else {
                self.then
            };
            let (kind, name) = if handle == window().handle {
                ("Button", "Bold")
            } else {
                ("Window", "Another window")
            };
            Ok(Some(PointedElement {
                node: node(kind, name, Rect::from_xywh(124, 104, 16, 16), 1),
                containers: vec![],
                window: handle,
                process_id,
            }))
        }
    }

    fn look(ours_for: u32, then: (u32, u64)) -> Result<ScreenPoint, Cover> {
        let rect = Rect::from_xywh(124, 104, 16, 16);
        let chosen = Chosen {
            name: "Bold".into(),
            control_type: "Button".into(),
            rect,
            source: None,
        };
        let pointed = Pointed {
            around: Around::new(&chosen, &[]),
            chosen,
            place: Place::new(rect, &window(), &[]),
            window: window(),
            menus: vec![],
            seen: 0,
            beside: None,
            behind_us: true,
        };
        let eyes = Top {
            ours_for: Cell::new(ours_for),
            then,
        };
        once_box_is_gone(&eyes, &pointed)
    }

    #[test]
    fn a_box_that_is_slow_to_go_is_waited_for() {
        let app = (window().process_id, window().handle);
        // Five spots a look: gone at the first look, and at the fourth.
        assert!(look(0, app).is_ok());
        assert!(look(15, app).is_ok());
    }

    #[test]
    fn what_is_still_on_top_after_it_is_told_apart() {
        let ours = look(u32::MAX, (0, 0)).expect_err("pointed under iSensei's window");
        assert!(ours.ours);
        let other = look(5, (window().process_id, 99)).expect_err("pointed at a covered one");
        assert!(!other.ours);
    }
}
