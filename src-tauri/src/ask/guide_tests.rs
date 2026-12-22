//! The step-by-step guide with a fake window, a fake clock and recorded replies.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

use serde_json::{Value, json};

use super::flow::{self, Brain, Eyes, Kind, Outcome, Question};
use super::guide::{self, Event, IDLE, MAX_STEPS, Shown, Stage, State};
use super::tests::{FakeOs, node, nodes, window};
use crate::see::platform::{PointedElement, SeeError, Target};
use crate::see::types::{Rect, Snapshot, UiNode, WindowInfo};
use crate::see::{ReadOptions, read_window};
use crate::sidecar::SidecarError;

const BOLD: (i32, i32) = (132, 112);
const SUM: (i32, i32) = (112, 112);

/// Something that happens at a moment of the fake clock.
enum Act {
    Do(Event),
    /// The window in front becomes this one.
    Screen(WindowInfo, Vec<UiNode>),
    Stop,
}

struct Fake {
    now: Cell<Duration>,
    acts: RefCell<VecDeque<(Duration, Act)>>,
    window: RefCell<WindowInfo>,
    nodes: RefCell<Vec<UiNode>>,
    running: Cell<bool>,
    shown: RefCell<Vec<Shown>>,
}

impl Fake {
    fn new(acts: Vec<(f64, Act)>) -> Self {
        Self {
            now: Cell::default(),
            acts: RefCell::new(
                acts.into_iter()
                    .map(|(s, a)| (Duration::from_secs_f64(s), a))
                    .collect(),
            ),
            window: RefCell::new(window()),
            nodes: RefCell::new(nodes()),
            running: Cell::new(true),
            shown: RefCell::default(),
        }
    }

    fn states(&self) -> Vec<State> {
        self.shown.borrow().iter().map(|s| s.state).collect()
    }

    fn last(&self) -> Shown {
        self.shown.borrow().last().cloned().expect("nothing shown")
    }
}

impl Eyes for Fake {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        let w = self.window.borrow().clone();
        if target != Target::Handle(w.handle) {
            return Err(SeeError::WindowGone);
        }
        let os = FakeOs {
            window: Some(w),
            nodes: self.nodes.borrow().clone(),
        };
        read_window(&os, target, opts)
    }
    fn foreground(&self) -> Option<u64> {
        Some(self.window.borrow().handle)
    }
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        let w = self.window.borrow();
        let hit = self.nodes.borrow().iter().rev().find_map(|n| {
            let r = &n.rect;
            (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then(|| n.clone())
        });
        Ok(hit.map(|node| PointedElement {
            node,
            containers: vec![],
            window: w.handle,
            process_id: w.process_id,
        }))
    }
}

impl Stage for Fake {
    fn front(&self) -> Option<WindowInfo> {
        Some(self.window.borrow().clone())
    }
    fn wait(&self, most: Duration) -> Option<Event> {
        let until = self.now.get() + most;
        loop {
            let due = self
                .acts
                .borrow()
                .front()
                .is_some_and(|(at, _)| *at <= until);
            if !due {
                break;
            }
            let (at, act) = self.acts.borrow_mut().pop_front().unwrap();
            self.now.set(self.now.get().max(at));
            match act {
                Act::Do(e) => return Some(e),
                Act::Screen(w, n) => {
                    self.window.replace(w);
                    self.nodes.replace(n);
                }
                Act::Stop => {
                    self.running.set(false);
                    return None;
                }
            }
        }
        self.now.set(until);
        None
    }
    fn clock(&self) -> Duration {
        self.now.get()
    }
    fn running(&self) -> bool {
        self.running.get()
    }
    fn show(&self, shown: Shown) {
        self.shown.borrow_mut().push(shown);
    }
}

struct Replies {
    replies: RefCell<VecDeque<Value>>,
    asked: RefCell<Vec<Value>>,
}

impl Replies {
    fn new(replies: Vec<Value>) -> Self {
        Self {
            replies: RefCell::new(replies.into()),
            asked: RefCell::default(),
        }
    }
    fn guide(&self, n: usize) -> Value {
        self.asked.borrow()[n]["guide"].clone()
    }
    fn count(&self) -> usize {
        self.asked.borrow().len()
    }
}

impl Brain for Replies {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
        self.asked.borrow_mut().push(params);
        let next = self.replies.borrow_mut().pop_front();
        Ok(next.expect("asked more often than expected"))
    }
}

fn point(id: u32, name: &str, control_type: &str, rect: Rect) -> Value {
    json!({"action": "point", "language": "en", "explanation": format!("Click {name}."),
           "target": {"id": id, "name": name, "control_type": control_type, "rect": rect}})
}
fn sum() -> Value {
    point(1, "Sum", "Button", Rect::from_xywh(104, 104, 16, 16))
}
fn bold() -> Value {
    point(2, "Bold", "Button", Rect::from_xywh(124, 104, 16, 16))
}
fn done() -> Value {
    json!({"action": "none", "language": "en", "explanation": "It is bold.", "done": true})
}
fn press(at: (i32, i32)) -> Act {
    Act::Do(Event::Press { x: at.0, y: at.1 })
}
fn next() -> Act {
    Act::Do(Event::Next)
}

/// Asks the first question as the question box does, then guides.
fn guide(fake: &Fake, mut replies: Vec<Value>) -> Replies {
    let first = Replies::new(vec![replies.remove(0)]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
    };
    let out: Outcome = flow::run(fake, &first, &q, &mut |_| {});
    assert!(matches!(out.kind, Kind::Point | Kind::Answer), "{out:?}");
    assert!(first.asked.borrow()[0].get("guide").is_none());
    let brain = Replies::new(replies);
    let pointed = out.kind == Kind::Point;
    guide::run(fake, &brain, "make it bold", &window(), out, pointed);
    brain
}

#[test]
fn a_press_on_the_control_leads_to_the_next_step_and_then_done() {
    let fake = Fake::new(vec![(3.0, press(SUM)), (12.0, press(BOLD))]);
    let brain = guide(&fake, vec![sum(), bold(), done()]);
    assert_eq!(
        fake.states(),
        [State::Looking, State::Step, State::Looking, State::Done]
    );
    let sum = json!({"name": "Sum", "control_type": "Button", "typed": false});
    let bold = json!({"name": "Bold", "control_type": "Button", "typed": false});
    assert_eq!(brain.guide(0), json!({"steps": [sum]}));
    assert_eq!(brain.guide(1), json!({"steps": [sum, bold]}));
    assert_eq!(fake.last().language, "en");
}

#[test]
fn a_press_somewhere_else_asks_nothing() {
    let fake = Fake::new(vec![(3.0, press((160, 140))), (20.0, Act::Stop)]);
    let brain = guide(&fake, vec![sum()]);
    assert_eq!(brain.count(), 0);
    assert!(fake.states().is_empty()); // stopped by the person: nothing more to say
}

#[test]
fn a_dialog_that_opens_is_followed() {
    let dialog = WindowInfo {
        handle: 8,
        ..window()
    };
    let fake = Fake::new(vec![
        (3.0, press(SUM)),
        (3.5, Act::Screen(dialog, nodes())),
        (9.0, press(BOLD)),
    ]);
    let brain = guide(&fake, vec![sum(), bold(), done()]);
    assert_eq!(brain.count(), 2);
    assert_eq!(fake.last().state, State::Done);
}

#[test]
fn another_app_in_front_stops_the_guide() {
    let other = WindowInfo {
        handle: 9,
        process_id: 99,
        process_name: "other.exe".into(),
        ..window()
    };
    let fake = Fake::new(vec![(3.0, Act::Screen(other, nodes()))]);
    let brain = guide(&fake, vec![sum()]);
    assert_eq!(brain.count(), 0);
    let last = fake.last();
    assert_eq!((last.state, last.reason), (State::Stopped, "other_app"));
}

#[test]
fn it_stops_after_five_quiet_minutes() {
    let fake = Fake::new(vec![]);
    guide(&fake, vec![sum()]);
    let last = fake.last();
    assert_eq!((last.state, last.reason), (State::Stopped, "idle"));
    assert!(fake.clock() >= IDLE && fake.clock() < IDLE + Duration::from_secs(5));
}

#[test]
fn it_stops_after_fifteen_questions() {
    let acts = (1..100)
        .map(|i| (f64::from(i) * 5.0, press(SUM)))
        .collect::<Vec<_>>();
    let fake = Fake::new(acts);
    let brain = guide(&fake, vec![sum(); MAX_STEPS as usize]);
    assert_eq!(brain.count() + 1, MAX_STEPS as usize);
    let last = fake.last();
    assert_eq!((last.state, last.reason), (State::Stopped, "steps"));
}

#[test]
fn a_control_that_goes_away_unpressed_is_asked_about_again_but_not_counted() {
    let without_sum: Vec<UiNode> = nodes().into_iter().filter(|n| n.name != "Sum").collect();
    let fake = Fake::new(vec![
        (3.0, press((160, 140))),
        (3.1, Act::Screen(window(), without_sum)),
        (15.0, Act::Stop),
    ]);
    let bold = point(1, "Bold", "Button", Rect::from_xywh(124, 104, 16, 16));
    let brain = guide(&fake, vec![sum(), bold]);
    assert_eq!(brain.count(), 1);
    assert!(brain.guide(0).is_null()); // no step is done yet
    assert_eq!(fake.states(), [State::Looking, State::Step]);
}

#[test]
fn a_window_that_moves_takes_the_pointer_along_for_free() {
    let mut moved = window();
    moved.rect = Rect::from_xywh(200, 100, 96, 48);
    let shifted = nodes()
        .into_iter()
        .map(|mut n| {
            n.rect.left += 100;
            n.rect.right += 100;
            n
        })
        .collect();
    let fake = Fake::new(vec![
        (3.0, press((160, 101))),
        (3.1, Act::Screen(moved, shifted)),
        (9.0, press((SUM.0 + 100, SUM.1))),
    ]);
    let brain = guide(&fake, vec![sum(), done()]);
    assert_eq!(fake.states(), [State::Moved, State::Looking, State::Done]);
    assert_eq!(brain.count(), 1);
    let at = fake.shown.borrow()[0].outcome.as_ref().unwrap().point;
    assert_eq!(at.map(|p| p.x), Some(212.0));
}

fn with_field(text: Option<&str>) -> Vec<UiNode> {
    let mut all = nodes();
    let mut edit = node("Edit", "Name", Rect::from_xywh(104, 124, 60, 16), 1);
    edit.value = text.map(str::to_owned);
    all.push(edit);
    all
}
fn field() -> Value {
    point(4, "Name", "Edit", Rect::from_xywh(104, 124, 60, 16))
}

#[test]
fn a_typing_step_ends_when_the_field_rests() {
    let typing = |at: f64, text| (at, Act::Screen(window(), with_field(Some(text))));
    let fake = Fake::new(vec![
        (2.0, press((120, 130))), // the press alone is not the step
        typing(8.0, "H"),
        typing(9.0, "Ha"),
        typing(10.0, "Hall"),
    ]);
    fake.nodes.replace(with_field(None)); // Windows reports no value for an empty field
    let brain = guide(&fake, vec![field(), done()]);
    let step = json!({"name": "Name", "control_type": "Edit", "typed": true});
    assert_eq!(brain.guide(0), json!({"steps": [step]}));
    assert!(fake.clock() >= Duration::from_secs(12));
    // What was typed is not among the steps.
    assert!(!brain.guide(0).to_string().contains("Hall"));
}

#[test]
fn a_password_needs_the_next_shortcut() {
    let fake = Fake::new(vec![(2.0, press((120, 130))), (30.0, next())]);
    let mut secret = with_field(None);
    secret.last_mut().unwrap().is_password = true;
    fake.nodes.replace(secret);
    let brain = guide(&fake, vec![field(), done()]);
    assert_eq!(brain.count(), 1);
    assert!(fake.clock() >= Duration::from_secs(30));
}

#[test]
fn a_step_in_words_waits_for_next_and_is_remembered() {
    let words = json!({"action": "none", "language": "en", "explanation": "Press Ctrl+S.",
                       "step_in_words": true,
                       "source": "lesson", "best_guess": false,
                       "lesson": {"id": "save", "title": "Save", "step": 1, "steps": 2}});
    let fake = Fake::new(vec![(4.0, press(SUM)), (8.0, next())]);
    let brain = guide(&fake, vec![words, done()]);
    assert_eq!(fake.states(), [State::Words, State::Looking, State::Done]);
    assert_eq!(
        brain.guide(0),
        json!({"steps": [{"name": "Press Ctrl+S.", "control_type": "", "typed": false}],
               "lesson": {"id": "save", "step": 1}})
    );
}

#[test]
fn not_sure_does_not_point_and_next_looks_again() {
    let unsure = json!({"action": "not_sure", "reason": "done_unsure", "language": "en"});
    let fake = Fake::new(vec![(3.0, press(SUM)), (12.0, next())]);
    let brain = guide(&fake, vec![sum(), unsure, done()]);
    assert_eq!(
        fake.states(),
        [State::Looking, State::Unsure, State::Looking, State::Done]
    );
    assert_eq!(brain.guide(1), brain.guide(0)); // nothing new was done for sure
}

#[test]
fn it_stops_at_a_private_window_without_asking_a_model() {
    let private = WindowInfo {
        process_name: "keepass.exe".into(),
        ..window()
    };
    let fake = Fake::new(vec![(3.0, press(SUM))]);
    // Same app by name, so only the privacy check can stop it.
    let app = private.clone();
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    fake.window.replace(private);
    let brain = Replies::new(vec![]);
    guide::run(&fake, &brain, "make it bold", &app, out, true);
    let last = fake.last();
    assert_eq!(last.state, State::Stopped);
    assert_eq!(last.outcome.unwrap().reason, "window_private");
    assert_eq!(brain.count(), 0);
}

#[test]
fn stopping_while_the_models_think_shows_nothing_more() {
    struct StopsMeanwhile<'a>(&'a Fake);
    impl Brain for StopsMeanwhile<'_> {
        fn point_ask(&self, _: Value) -> Result<Value, SidecarError> {
            self.0.running.set(false);
            Ok(bold())
        }
    }
    let fake = Fake::new(vec![(3.0, press(SUM))]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    guide::run(&fake, &StopsMeanwhile(&fake), "x", &window(), out, true);
    assert_eq!(fake.states(), [State::Looking]);
}

#[test]
fn text_pasted_into_an_empty_field_at_once_is_noticed() {
    let fake = Fake::new(vec![
        (2.0, press((120, 130))),
        (2.4, Act::Screen(window(), with_field(Some("12")))),
    ]);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    assert_eq!(brain.guide(0)["steps"][0]["typed"], true);
    assert!(fake.clock() < Duration::from_secs(10));
}

fn moved_by(dy: i32) -> Vec<UiNode> {
    let mut all = nodes();
    for n in all.iter_mut().skip(1) {
        n.rect.top += dy;
        n.rect.bottom += dy;
    }
    all
}
fn without_sum() -> Vec<UiNode> {
    nodes().into_iter().filter(|n| n.name != "Sum").collect()
}

#[test]
fn scrolling_is_followed_without_a_new_question() {
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), moved_by(20))),
        (10.0, Act::Screen(window(), without_sum())), // out of view
        (20.0, Act::Screen(window(), nodes())),
        (30.0, press(SUM)),
    ]);
    let brain = guide(&fake, vec![sum(), done()]);
    assert_eq!(brain.count(), 1);
    assert_eq!(
        fake.states(),
        [
            State::Moved,
            State::Unsure,
            State::Moved,
            State::Looking,
            State::Done
        ]
    );
    assert_eq!(fake.shown.borrow()[1].reason, "gone");
}

#[test]
fn another_window_of_the_app_waits_for_a_press_or_next() {
    let other = WindowInfo {
        handle: 8,
        title: "Another page".into(),
        ..window()
    };
    let fake = Fake::new(vec![
        (3.0, Act::Screen(other, moved_by(20))),
        (60.0, next()),
    ]);
    let brain = guide(&fake, vec![sum(), done()]);
    assert_eq!(brain.count(), 1);
    assert!(fake.clock() >= Duration::from_secs(60));
    assert!(brain.guide(0).is_null()); // the step was not done
}

#[test]
fn a_same_named_control_on_another_page_is_not_followed() {
    let mut page = window();
    page.title = "Another page".into();
    let fake = Fake::new(vec![
        (3.0, Act::Screen(page, moved_by(20))),
        (20.0, Act::Stop),
    ]);
    guide(&fake, vec![sum()]);
    assert_eq!(fake.states(), [State::Unsure]);
}

#[test]
fn words_that_are_not_a_step_are_never_counted_as_one() {
    let cannot = json!({"action": "none", "reason": "both_none", "language": "en",
                        "explanation": "I can't see the next step here."});
    let fake = Fake::new(vec![(3.0, press(SUM)), (20.0, next())]);
    let brain = guide(&fake, vec![sum(), cannot, done()]);
    assert_eq!(fake.shown.borrow()[1].state, State::Unsure);
    assert_eq!(brain.guide(1), brain.guide(0));
}

/// Changes the screen while the models think about their first question.
struct SlowScreen<'a>(&'a Fake, Replies);
impl Brain for SlowScreen<'_> {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
        if self.1.count() == 0 {
            self.0.nodes.replace(moved_by(4));
        }
        self.1.point_ask(params)
    }
}

#[test]
fn nothing_found_on_a_screen_that_changed_since_is_asked_once_more() {
    let none = json!({"action": "none", "reason": "both_none", "language": "en"});
    let fake = Fake::new(vec![(3.0, press(SUM)), (30.0, Act::Stop)]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    let brain = SlowScreen(&fake, Replies::new(vec![none.clone(), none]));
    guide::run(&fake, &brain, "x", &window(), out, true);
    assert_eq!(brain.1.count(), 2); // and not a third time
    assert_eq!(
        fake.states(),
        [State::Looking, State::Looking, State::Unsure]
    );
}

#[test]
fn stopping_or_a_new_question_ends_the_running_guide() {
    use super::{AskState, RunningGuide, next_shortcuts};
    use crate::record::platform::Watching;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let state = AskState::default();
    let start = |id| {
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        *state.guide.lock().unwrap() = Some(RunningGuide {
            id,
            events: std::sync::mpsc::channel().0,
            next: next_shortcuts()[0].0,
            _watching: Watching::new(move || flag.store(true, Ordering::SeqCst)),
        });
        stopped
    };
    let first = state.begin();
    let watching = start(first);
    assert!(state.is_current(first));
    // The hotkey, a new question and recording a lesson all take it away like this.
    drop(state.take_guide(None).expect("a guide was running"));
    state.cancel();
    assert!(watching.load(Ordering::SeqCst), "still watching the mouse");
    assert!(!state.is_current(first));

    // The first guide's thread ends late: the second one keeps running.
    let second = state.begin();
    let watching = start(second);
    assert!(state.take_guide(Some(first)).is_none());
    assert!(!watching.load(Ordering::SeqCst) && state.is_current(second));
}
