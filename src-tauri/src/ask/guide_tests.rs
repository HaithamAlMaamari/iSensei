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
    /// Another window comes over a part of it, or goes.
    Over(Option<Rect>),
    /// The app draws here. Nothing it says about its controls changes.
    Draw(Rect),
    Stop,
}

struct Fake {
    now: Cell<Duration>,
    acts: RefCell<VecDeque<(Duration, Act)>>,
    window: RefCell<WindowInfo>,
    nodes: RefCell<Vec<UiNode>>,
    running: Cell<bool>,
    shown: RefCell<Vec<Shown>>,
    /// When each of those was shown.
    shown_at: RefCell<Vec<Duration>>,
    /// The spot does not say what kind of control is there, as in LibreOffice's boxes.
    vague: bool,
    /// Another window lies over it here.
    over: RefCell<Option<Rect>>,
    /// The process of that window; the app's own unless a test says otherwise.
    over_process: u32,
    /// Names of what holds the control at the spot.
    inside: Vec<&'static str>,
    /// How long the read for a question takes, and when each one began.
    read_takes: Duration,
    drawn: RefCell<Vec<Rect>>,
    read_at: RefCell<Vec<Duration>>,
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
            shown_at: RefCell::default(),
            vague: false,
            over: RefCell::default(),
            over_process: window().process_id,
            inside: vec![],
            read_takes: Duration::ZERO,
            drawn: RefCell::default(),
            read_at: RefCell::default(),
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
        let mut read = read_window(&os, target, opts);
        if let Ok(Some(img)) = read.as_mut().map(|s| s.image.as_mut()) {
            crate::see::image::mask(img, (100, 100), &self.drawn.borrow());
        }
        if !opts.skip_ocr {
            self.read_at.borrow_mut().push(self.now.get());
            let until = self.now.get() + self.read_takes;
            // What happens meanwhile shows in the next look; presses wait.
            while let Some((at, act)) = {
                let mut acts = self.acts.borrow_mut();
                let screen = |(at, a): &(Duration, Act)| {
                    *at <= until && matches!(a, Act::Screen(..) | Act::Draw(_))
                };
                if acts.front().is_some_and(screen) {
                    acts.pop_front()
                } else {
                    None
                }
            } {
                self.now.set(self.now.get().max(at));
                match act {
                    Act::Screen(w, n) => {
                        self.window.replace(w);
                        self.nodes.replace(n);
                    }
                    Act::Draw(r) => self.drawn.borrow_mut().push(r),
                    _ => {}
                }
            }
            self.now.set(until);
        }
        read
    }
    fn foreground(&self) -> Option<u64> {
        Some(self.window.borrow().handle)
    }
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        let w = self.window.borrow();
        let mut hit = self.nodes.borrow().iter().rev().find_map(|n| {
            let r = &n.rect;
            (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then(|| n.clone())
        });
        if let Some(n) = hit.as_mut().filter(|n| self.vague && n.depth > 0) {
            n.control_type = "Custom".into();
            n.value = None;
        }
        let over = matches!(*self.over.borrow(), Some(r)
            if x >= r.left && x < r.right && y >= r.top && y < r.bottom);
        if let Some(n) = hit.as_mut().filter(|_| over) {
            *n = node(
                "Window",
                "Find and Replace",
                Rect::from_xywh(90, 90, 80, 60),
                0,
            );
        }
        Ok(hit.map(|node| PointedElement {
            node,
            containers: self.inside.iter().map(|c| (*c).to_owned()).collect(),
            window: if over { 99 } else { w.handle },
            process_id: if over {
                self.over_process
            } else {
                w.process_id
            },
        }))
    }
    fn window(&self, handle: u64) -> Option<WindowInfo> {
        (handle == 99).then(|| WindowInfo {
            handle,
            process_id: self.over_process,
            process_name: "mail.exe".into(),
            title: "Find and Replace".into(),
            rect: self.over.borrow().unwrap_or_default(),
            ..window()
        })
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
                Act::Over(rect) => {
                    self.over.replace(rect);
                }
                Act::Draw(r) => self.drawn.borrow_mut().push(r),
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
        self.shown_at.borrow_mut().push(self.now.get());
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
        guiding: true,
    };
    let out: Outcome = flow::run(fake, &first, &q, &mut |_| {});
    assert!(matches!(out.kind, Kind::Point | Kind::Answer), "{out:?}");
    assert!(first.asked.borrow()[0].get("guide").is_none());
    assert_eq!(first.asked.borrow()[0]["guiding"], json!(true));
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
fn one_square_of_a_grid_is_pointed_at_and_any_press_on_the_grid_counts() {
    let square = point(2, "Bold", "Button", Rect::from_xywh(124, 104, 4, 4));
    let fake = Fake::new(vec![(3.0, press(SUM)), (12.0, press((137, 117)))]);
    let brain = guide(&fake, vec![sum(), square, done()]);
    let step = fake.shown.borrow()[1].outcome.clone().expect("no outcome");
    let at = step.point.expect("no point");
    assert_eq!((at.x, at.y), (126.0, 106.0));
    assert_eq!(brain.guide(1)["steps"][1]["name"], "Bold");
}

#[test]
fn a_press_that_closes_the_grid_at_once_is_the_step() {
    // By the time the press is looked at, the page behind the grid is at the spot.
    let after = |name: &str| {
        let mut all = nodes();
        for n in all.iter_mut().filter(|n| n.name == name) {
            n.name = "Page".into();
            n.control_type = "Document".into();
        }
        all
    };
    let run = |bold: Value| {
        let fake = Fake::new(vec![
            (3.0, press(SUM)),
            (12.0, Act::Screen(window(), after("Bold"))),
            (12.0, press(BOLD)),
        ]);
        let brain = guide(&fake, vec![sum(), bold, done()]);
        brain.guide(1)["steps"].as_array().map(Vec::len)
    };
    let square = point(2, "Bold", "Button", Rect::from_xywh(124, 104, 4, 4));
    assert_eq!(run(square), Some(2));
    // Any other control: not known to be pressed, so it is not told as done.
    assert_eq!(run(bold()), Some(1));
}

#[test]
fn a_goal_known_to_be_a_task_is_told_with_every_later_step() {
    let mut task = sum();
    task["is_task"] = json!(true);
    let fake = Fake::new(vec![
        (3.0, press(BOLD)),
        (12.0, press(SUM)),
        (21.0, press(BOLD)),
    ]);
    let brain = guide(&fake, vec![bold(), task, bold(), done()]);
    assert!(brain.guide(0).get("is_task").is_none());
    assert_eq!(brain.guide(1)["is_task"], json!(true));
    assert_eq!(brain.guide(2)["is_task"], json!(true));
}

#[test]
fn arriving_at_a_field_ends_the_guide_and_names_it() {
    let there = json!({
        "action": "none", "language": "en", "reason": "arrived", "done": true,
        "target": {"id": 2, "name": "Phone", "control_type": "Edit",
                   "rect": Rect::from_xywh(124, 104, 16, 16), "enabled": true},
    });
    let fake = Fake::new(vec![(3.0, press(SUM))]);
    guide(&fake, vec![sum(), there]);
    let out = fake.last().outcome.expect("no outcome");
    assert_eq!(fake.last().state, State::Done);
    assert_eq!((out.reason.as_str(), out.point), ("arrived", None));
    assert_eq!(out.target.expect("no field").name, "Phone");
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
fn after_a_rest_the_app_is_not_waited_for_again() {
    let looked = |acts| {
        let fake = Fake::new(acts);
        fake.nodes.replace(with_field(None));
        let brain = guide(&fake, vec![field(), done()]);
        assert_eq!(brain.count(), 1);
        let shown = fake.shown_at.borrow();
        let states = fake.states();
        let at = |s| shown[states.iter().position(|x| *x == s).unwrap()];
        at(State::Done) - at(State::Looking)
    };
    let typed = || (3.0, Act::Screen(window(), with_field(Some("Hall"))));
    assert!(looked(vec![typed()]) < Duration::from_millis(600));
    // Straight after a press somewhere else, it still gets its second.
    assert!(looked(vec![typed(), (5.0, press(SUM))]) >= Duration::from_secs(1));
}

#[test]
fn a_rested_field_is_still_looked_at_until_the_window_is_still() {
    // The field rests from about 3 s to 6 s, and the results come right after.
    let mut searched = with_field(Some("Hall"));
    let place = Rect::from_xywh(170, 124, 20, 16);
    searched.push(node("Button", "1 result", place, 2));
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), with_field(Some("Hall")))),
        (6.4, Act::Screen(window(), searched)),
    ]);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    assert!(brain.asked.borrow()[0].to_string().contains("1 result"));
}

/// A guide of one typing step on a window that takes 0.4 s to read, and how long it looked.
fn typed_on_a_slow_window(mut acts: Vec<(f64, Act)>) -> (Fake, Replies, Duration) {
    acts.insert(0, (3.0, Act::Screen(window(), with_field(Some("Hall")))));
    let mut fake = Fake::new(acts);
    fake.read_takes = Duration::from_millis(400);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    let shown = fake.shown_at.borrow().clone();
    let last = shown.len() - 1;
    (fake, brain, shown[last] - shown[last - 1])
}

#[test]
fn the_window_is_read_while_the_field_rests() {
    let (fake, brain, looked) = typed_on_a_slow_window(vec![]);
    // Two looks to see that it is still, and no read after them.
    assert!(looked <= Duration::from_millis(410), "{looked:?}");
    assert_eq!(fake.read_at.borrow().len(), 2); // the first question's and this one
    assert!(brain.asked.borrow()[0].to_string().contains("Hall"));
}

#[test]
fn what_was_read_while_the_field_rested_is_dropped_if_the_window_changed() {
    for at in [5.6, 6.2] {
        let mut searched = with_field(Some("Hall"));
        let place = Rect::from_xywh(170, 124, 20, 16);
        searched.push(node("Button", "1 result", place, 2));
        let acts = vec![(at, Act::Screen(window(), searched))];
        let (fake, brain, _) = typed_on_a_slow_window(acts);
        assert_eq!(fake.read_at.borrow().len(), 3, "{at}");
        assert!(brain.asked.borrow()[0].to_string().contains("1 result"));
    }
}

#[test]
fn typing_on_after_the_early_read_starts_the_rest_again() {
    let more = Act::Screen(window(), with_field(Some("Hall 5")));
    let (fake, brain, _) = typed_on_a_slow_window(vec![(5.8, more)]);
    assert!(fake.clock() >= Duration::from_millis(8800));
    assert_eq!(brain.count(), 1);
    assert!(brain.asked.borrow()[0].to_string().contains("Hall 5"));
}

fn menu(entry: &str) -> Act {
    let mut all = nodes();
    all.push(node(
        "MenuItem",
        entry,
        Rect::from_xywh(170, 124, 20, 16),
        2,
    ));
    Act::Screen(window(), all)
}

/// A press at 3 s on a window that takes 0.4 s to read.
fn pressed_on_a_slow_window(mut acts: Vec<(f64, Act)>, replies: Vec<Value>) -> (Fake, Replies) {
    acts.insert(0, (3.0, press(SUM)));
    let mut fake = Fake::new(acts);
    fake.read_takes = Duration::from_millis(400);
    let brain = guide(&fake, replies);
    (fake, brain)
}

#[test]
fn after_a_press_the_window_is_read_between_two_looks() {
    let (fake, brain) = pressed_on_a_slow_window(vec![(3.1, menu("Average"))], vec![sum(), done()]);
    assert!(brain.asked.borrow()[0].to_string().contains("Average"));
    assert_eq!(fake.read_at.borrow().len(), 2);
    let shown = fake.shown_at.borrow();
    let looked = shown[shown.len() - 1] - shown[shown.len() - 2];
    // One look, the read, and the look after it.
    assert!(looked <= Duration::from_millis(610), "{looked:?}");
}

#[test]
fn a_window_that_changes_during_the_read_is_read_again() {
    let acts = vec![(3.1, menu("Average")), (3.5, menu("Median"))];
    let (fake, brain) = pressed_on_a_slow_window(acts, vec![sum(), done()]);
    let asked = brain.asked.borrow()[0].to_string();
    assert!(asked.contains("Median") && !asked.contains("Average"));
    assert_eq!(fake.read_at.borrow().len(), 3);
}

#[test]
fn a_window_drawn_after_it_was_told_is_read_again() {
    // The menu is in the list at 3.1 s and on the screen a moment later.
    let entry = Rect::from_xywh(170, 124, 20, 16);
    let acts = vec![(3.1, menu("Average")), (3.4, Act::Draw(entry))];
    let (fake, brain) = pressed_on_a_slow_window(acts, vec![sum(), done()]);
    let sent = |b: &Replies| b.asked.borrow()[0]["snapshot"]["image"].to_string();
    assert_eq!(fake.read_at.borrow().len(), 3);
    let acts = vec![(3.1, menu("Average")), (3.1, Act::Draw(entry))];
    let (drawn, at_once) = pressed_on_a_slow_window(acts, vec![sum(), done()]);
    assert_eq!(drawn.read_at.borrow().len(), 2);
    assert_eq!(sent(&brain), sent(&at_once));
    // The same after typing, where the window was read during the rest.
    let (fake, _, _) = typed_on_a_slow_window(vec![(6.2, Act::Draw(entry))]);
    assert_eq!(fake.read_at.borrow().len(), 3);
    // A text cursor that blinks is no reason to read again.
    let cursor = Rect::from_xywh(170, 124, 1, 16);
    let (fake, _, _) = typed_on_a_slow_window(vec![(6.2, Act::Draw(cursor))]);
    assert_eq!(fake.read_at.borrow().len(), 2);
}

#[test]
fn a_press_during_the_read_is_not_the_next_step() {
    let acts = vec![(3.1, menu("Average")), (3.4, press(BOLD)), (9.0, Act::Stop)];
    let (_, brain) = pressed_on_a_slow_window(acts, vec![sum(), bold()]);
    assert_eq!(brain.count(), 1);
}

#[test]
fn a_pause_in_the_middle_of_typing_is_waited_for() {
    let typing = |at: f64, text| (at, Act::Screen(window(), with_field(Some(text))));
    let fake = Fake::new(vec![typing(4.0, "Dubai"), typing(6.5, "Dubai Marina")]);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    assert_eq!(brain.count(), 1);
    assert!(fake.clock() >= Duration::from_secs(9));
}

#[test]
fn pressing_somewhere_else_after_typing_goes_on_at_once() {
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), with_field(Some("Hall")))),
        (5.0, press(SUM)),
    ]);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    assert_eq!(brain.guide(0)["steps"][0]["typed"], true);
    assert!(fake.clock() < Duration::from_millis(6800));
}

#[test]
fn after_typing_the_app_gets_time_to_react() {
    for reacts in [5.5, 5.8] {
        let mut searched = with_field(Some("Hall"));
        searched.push(node(
            "Button",
            "1 result",
            Rect::from_xywh(170, 124, 20, 16),
            2,
        ));
        let fake = Fake::new(vec![
            (3.0, Act::Screen(window(), with_field(Some("Hall")))),
            (5.0, press(SUM)),
            (reacts, Act::Screen(window(), searched)),
        ]);
        fake.nodes.replace(with_field(None));
        let brain = guide(&fake, vec![field(), done()]);
        assert_eq!(brain.count(), 1);
        assert!(
            brain.asked.borrow()[0].to_string().contains("1 result"),
            "{reacts}"
        );
    }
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
        guiding: true,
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
        guiding: true,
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
        guiding: true,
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

const RED: (i32, i32) = (110, 116);

/// A list that shows three rows, scrolled so that `rows[0]` is on top.
fn list(rows: [&str; 3]) -> Vec<UiNode> {
    let mut all = vec![
        node("Window", "Calc", Rect::from_xywh(100, 100, 96, 48), 0),
        node("Button", "Close", Rect::from_xywh(180, 100, 16, 10), 1),
    ];
    for (row, name) in (0..).zip(rows) {
        let place = Rect::from_xywh(104, 112 + row * 12, 60, 12);
        all.push(node("ListItem", name, place, 1));
    }
    all
}
fn red() -> Value {
    point(2, "Red", "ListItem", Rect::from_xywh(104, 112, 60, 12))
}

#[test]
fn a_row_that_scrolls_away_is_not_swapped_for_the_one_in_its_place() {
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), list(["Blue", "Green", "Black"]))),
        (10.0, press(RED)), // on Blue
        (12.0, Act::Stop),
    ]);
    fake.nodes.replace(list(["Red", "Blue", "Green"]));
    let brain = guide(&fake, vec![red()]);
    assert_eq!(brain.count(), 0);
    assert_eq!(fake.states(), [State::Unsure]);
    assert_eq!(fake.last().reason, "gone");
}

#[test]
fn a_row_that_scrolls_one_down_is_followed() {
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), list(["White", "Red", "Blue"]))),
        (10.0, press((RED.0, RED.1 + 12))),
    ]);
    fake.nodes.replace(list(["Red", "Blue", "Green"]));
    let brain = guide(&fake, vec![red(), done()]);
    assert_eq!(fake.states(), [State::Moved, State::Looking, State::Done]);
    assert_eq!(brain.guide(0)["steps"][0]["name"], "Red");
    let at = fake.shown.borrow()[0].outcome.as_ref().unwrap().point;
    assert_eq!(at.map(|p| p.y), Some(130.0));
}

#[test]
fn a_press_right_after_a_scroll_is_not_taken_for_the_step() {
    // Both within one look, before the pointer could follow.
    let fake = Fake::new(vec![
        (3.1, Act::Screen(window(), list(["White", "Blue", "Red"]))),
        (3.2, Act::Screen(window(), list(["Blue", "Red", "Green"]))),
        (3.3, press(RED)),
        (12.0, Act::Stop),
    ]);
    fake.nodes.replace(list(["Red", "Blue", "Green"]));
    let brain = guide(&fake, vec![red()]);
    assert_eq!(brain.count(), 0);
    assert_eq!(fake.states(), [State::Moved]);
}

/// Product cards, each with its own "Buy" button.
fn shop(cards: [&str; 2]) -> Vec<UiNode> {
    let mut all = vec![node("Window", "Calc", Rect::from_xywh(100, 100, 96, 48), 0)];
    for (i, name) in (0..).zip(cards) {
        let y = 102 + i * 20;
        all.push(node("Text", name, Rect::from_xywh(104, y, 30, 12), 1));
        all.push(node("Button", "Buy", Rect::from_xywh(140, y, 30, 12), 1));
    }
    all
}

#[test]
fn the_buy_button_of_another_product_is_not_taken_for_this_one() {
    let buy = point(2, "Buy", "Button", Rect::from_xywh(140, 102, 30, 12));
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), shop(["Cup", "Pen"]))),
        (3.2, press((150, 106))), // Buy, of the cup
        (12.0, Act::Stop),
    ]);
    fake.nodes.replace(shop(["Lamp", "Cup"]));
    let brain = guide(&fake, vec![buy.clone()]);
    assert_eq!(brain.count(), 0);
    assert_eq!(fake.shown.borrow()[0].reason, "gone");

    // Further down, the lamp's button is followed.
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), shop(["Pen", "Lamp"]))),
        (12.0, press((150, 126))),
    ]);
    fake.nodes.replace(shop(["Lamp", "Cup"]));
    guide(&fake, vec![buy, done()]);
    assert_eq!(fake.states(), [State::Moved, State::Looking, State::Done]);
}

/// A browser: a tab strip and, under it, the page.
fn page(title: &str, link: &str) -> (WindowInfo, Vec<UiNode>) {
    let w = WindowInfo {
        process_name: "chrome.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: format!("{title} - Google Chrome"),
        ..window()
    };
    let all = vec![
        node("Window", "", w.rect, 0),
        node("TabItem", "Shop", Rect::from_xywh(100, 100, 40, 10), 1),
        node("TabItem", "Mail", Rect::from_xywh(142, 100, 40, 10), 1),
        node("Document", title, Rect::from_xywh(100, 112, 96, 36), 1),
        node("Hyperlink", link, Rect::from_xywh(104, 116, 30, 10), 1),
    ];
    (w, all)
}

fn on_a_page(
    at: (i32, i32),
    over: Option<Rect>,
    stop: Vec<(f64, Act)>,
    replies: Vec<Value>,
) -> (Fake, usize) {
    let (_, mail) = page("Mail", "Inbox");
    let mail = Act::Screen(page("Mail", "Inbox").0, mail);
    let mut acts = vec![(3.0, press(at)), (3.1, mail)];
    acts.extend(stop);
    let fake = Fake::new(acts);
    fake.over.replace(over);
    let (shop, nodes) = page("Shop", "Cart");
    fake.window.replace(shop.clone());
    fake.nodes.replace(nodes);
    let q = Question {
        text: "open the cart".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let cart = point(4, "Cart", "Hyperlink", Rect::from_xywh(104, 116, 30, 10));
    let out = flow::run(&fake, &Replies::new(vec![cart]), &q, &mut |_| {});
    assert_eq!(out.kind, Kind::Point, "{out:?}");
    let brain = Replies::new(replies);
    guide::run(&fake, &brain, "open the cart", &shop, out, true);
    let asked = brain.count();
    (fake, asked)
}

#[test]
fn a_click_on_another_browser_tab_asks_nothing() {
    let (w, nodes) = page("Shop", "Cart");
    let back = vec![(20.0, Act::Screen(w, nodes)), (30.0, Act::Stop)];
    let (fake, asked) = on_a_page((150, 105), None, back, vec![]);
    assert_eq!(asked, 0);
    assert_eq!(fake.states(), [State::Unsure, State::Moved]); // and back again
}

#[test]
fn a_press_on_something_else_in_the_page_goes_on_from_there() {
    let (fake, asked) = on_a_page((170, 140), None, vec![], vec![done()]);
    assert_eq!(asked, 1);
    assert_eq!(fake.last().state, State::Done);
}

#[test]
fn a_hint_that_shows_in_an_empty_field_is_not_typing() {
    let mut hint = with_field(None);
    let place = Rect::from_xywh(104, 124, 60, 16);
    hint.push(node("Text", "Search products", place, 2));
    let mut typed = with_field(Some("pen"));
    typed.push(node("Text", "pen", place, 2));
    let fake = Fake::new(vec![
        (4.0, Act::Screen(window(), hint)),
        (20.0, Act::Screen(window(), typed)),
    ]);
    fake.nodes.replace(with_field(None));
    let brain = guide(&fake, vec![field(), done()]);
    assert_eq!(brain.guide(0)["steps"][0]["typed"], true);
    assert!(fake.clock() >= Duration::from_secs(22));
}

/// The window changes to this while the models think of their answer.
struct Meanwhile<'a>(&'a Fake, Vec<UiNode>, Value);
impl Brain for Meanwhile<'_> {
    fn point_ask(&self, _: Value) -> Result<Value, SidecarError> {
        self.0.nodes.replace(self.1.clone());
        Ok(self.2.clone())
    }
}
fn asked_meanwhile(before: Vec<UiNode>, after: Vec<UiNode>, reply: Value) -> Outcome {
    let fake = Fake::new(vec![]);
    fake.nodes.replace(before);
    let q = Question {
        text: "pick it".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    flow::run(&fake, &Meanwhile(&fake, after, reply), &q, &mut |_| {})
}

/// A list so long that nothing near a row stays in place.
fn only_rows(mut all: Vec<UiNode>) -> Vec<UiNode> {
    all.retain(|n| n.name != "Close");
    all
}

#[test]
fn a_press_right_after_a_full_page_scroll_is_not_the_step() {
    for (beside, id) in [(true, 2), (false, 1)] {
        let rows = |names| {
            if beside {
                list(names)
            } else {
                only_rows(list(names))
            }
        };
        let fake = Fake::new(vec![
            (3.1, Act::Screen(window(), rows(["Pink", "Grey", "Brown"]))),
            (3.2, press(RED)),
            (40.0, Act::Stop),
        ]);
        fake.nodes.replace(rows(["Red", "Blue", "Green"]));
        let mut first = red();
        first["target"]["id"] = json!(id);
        let unsure = json!({"action": "not_sure", "reason": "disagree", "language": "en"});
        let brain = guide(&fake, vec![first, unsure]);
        assert!(brain.guide(0).is_null()); // "Red" was not done
    }
}

#[test]
fn a_list_that_scrolls_while_the_models_think_is_not_pointed_at() {
    let row = |i: i32| Rect::from_xywh(104, 112 + i * 12, 60, 12);
    for after in [["Blue", "Green", "Black"], ["Pink", "Grey", "Brown"]] {
        // With a button beside the list that stays in place, and without.
        for (i, name) in (0..).zip(["Red", "Blue", "Green"]) {
            let id = u32::try_from(i).unwrap();
            let before = list(["Red", "Blue", "Green"]);
            let beside = asked_meanwhile(
                before.clone(),
                list(after),
                point(id + 2, name, "ListItem", row(i)),
            );
            let alone = asked_meanwhile(
                only_rows(before),
                only_rows(list(after)),
                point(id + 1, name, "ListItem", row(i)),
            );
            for out in [beside, alone] {
                let got = (out.kind, out.reason.as_str());
                assert_eq!(got, (Kind::Changed, "control_gone"), "{name}");
            }
        }
    }
}

#[test]
fn a_button_that_stays_while_the_list_beside_it_changes_is_pointed_at() {
    let close = || point(1, "Close", "Button", Rect::from_xywh(180, 100, 16, 10));
    let before = list(["Red", "Blue", "Green"]);
    let after = list(["Pink", "Grey", "Brown"]);
    let out = asked_meanwhile(before.clone(), after.clone(), close());
    assert_eq!(out.kind, Kind::Point, "{out:?}");

    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), after)),
        (12.0, press((188, 105))),
    ]);
    fake.nodes.replace(before);
    let brain = guide(&fake, vec![close(), done()]);
    assert_eq!(fake.states(), [State::Looking, State::Done]);
    assert_eq!(brain.guide(0)["steps"][0]["name"], "Close");
}

#[test]
fn a_page_that_keeps_moving_gets_one_extra_look_in_the_whole_guide() {
    struct Carousel<'a>(&'a Fake, Replies);
    impl Brain for Carousel<'_> {
        fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
            let dy = i32::try_from(self.1.count()).unwrap() + 3;
            self.0.nodes.replace(moved_by(dy));
            self.1.point_ask(params)
        }
    }
    let none = json!({"action": "none", "reason": "both_none", "language": "en"});
    let fake = Fake::new(vec![(3.0, press(SUM)), (30.0, next()), (60.0, Act::Stop)]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    let brain = Carousel(&fake, Replies::new(vec![none; 3]));
    guide::run(&fake, &brain, "x", &window(), out, true);
    assert_eq!(brain.1.count(), 3); // two, then one after "next"
}

fn number_box(value: Option<&str>) -> Vec<UiNode> {
    let mut all = with_field(value);
    all.last_mut().unwrap().control_type = "Spinner".into();
    all
}

#[test]
fn a_number_box_counts_as_typing_also_when_only_the_whole_read_tells() {
    for vague in [false, true] {
        let mut fake = Fake::new(vec![
            (4.0, press((120, 130))),
            (5.0, Act::Screen(window(), number_box(Some("6")))),
        ]);
        fake.vague = vague;
        fake.nodes.replace(number_box(Some("5")));
        let first = point(4, "Name", "Spinner", Rect::from_xywh(104, 124, 60, 16));
        let brain = guide(&fake, vec![first, done()]);
        assert_eq!(brain.guide(0)["steps"][0]["typed"], true);
        assert!(fake.clock() < Duration::from_secs(14), "{vague}");
        assert_eq!(fake.last().state, State::Done);
    }
}

/// A window that is too busy to say what is in it.
fn busy() -> Vec<UiNode> {
    nodes().into_iter().take(1).collect()
}

#[test]
fn a_window_that_does_not_answer_brings_no_pointer_back() {
    let fake = Fake::new(vec![
        (3.0, Act::Screen(window(), without_sum())),
        (10.0, Act::Screen(window(), busy())),
        (14.0, press(SUM)),
        (20.0, Act::Stop),
    ]);
    let brain = guide(&fake, vec![sum()]);
    assert_eq!(brain.count(), 0);
    assert_eq!(fake.states(), [State::Unsure]);
}

#[test]
fn a_window_that_does_not_answer_is_not_typing() {
    let mut fake = Fake::new(vec![
        (3.0, Act::Screen(window(), busy())),
        (9.0, Act::Screen(window(), number_box(Some("5")))),
        (30.0, Act::Stop),
    ]);
    fake.vague = true;
    fake.nodes.replace(number_box(Some("5")));
    let first = point(4, "Name", "Spinner", Rect::from_xywh(104, 124, 60, 16));
    let brain = guide(&fake, vec![first]);
    assert_eq!(brain.count(), 0);
    assert!(fake.states().is_empty());
}

#[test]
fn a_click_on_what_the_address_bar_suggests_asks_nothing() {
    let suggestions = Some(Rect::from_xywh(140, 130, 50, 18));
    let stop = vec![(20.0, Act::Stop)];
    let (fake, asked) = on_a_page((170, 140), suggestions, stop, vec![]);
    assert_eq!(asked, 0);
    assert_eq!(fake.states(), [State::Unsure]);
}

#[test]
fn a_press_on_words_inside_the_row_is_the_step() {
    for inside in [vec!["Red"], vec![]] {
        let mut rows = list(["Red", "Blue", "Green"]);
        rows.push(node("Text", "2 left", Rect::from_xywh(140, 114, 20, 8), 2));
        let mut fake = Fake::new(vec![(5.0, press((150, 118)))]);
        fake.nodes.replace(rows);
        fake.inside = inside;
        let brain = guide(&fake, vec![red(), done()]);
        assert_eq!(brain.guide(0)["steps"][0]["name"], "Red");
        assert!(fake.clock() < Duration::from_secs(10));
    }
}

#[test]
fn a_press_on_a_button_inside_the_row_is_not_the_step() {
    let small = Rect::from_xywh(140, 114, 20, 8);
    let most_of_it = Rect::from_xywh(108, 112, 50, 12);
    for (inside, kind, place) in [
        (vec!["Red"], "Button", small),
        (vec![], "Button", small),
        (vec!["Red"], "CheckBox", small),
        (vec!["Red"], "Button", most_of_it),
    ] {
        let mut rows = list(["Red", "Blue", "Green"]);
        rows.push(node(kind, "Remove", place, 2));
        let mut fake = Fake::new(vec![(5.0, press((150, 118))), (20.0, Act::Stop)]);
        fake.nodes.replace(rows);
        fake.inside = inside;
        let brain = guide(&fake, vec![red()]);
        assert_eq!(brain.count(), 0);
        assert!(fake.states().is_empty()); // still pointing at the row
    }
}

#[test]
fn a_press_on_the_arrow_of_a_number_box_is_in_the_box() {
    let mut with_arrow = number_box(Some("5"));
    with_arrow.push(node("Button", "Up", Rect::from_xywh(154, 124, 10, 8), 2));
    let mut after = number_box(Some("6"));
    after.push(node("Button", "Up", Rect::from_xywh(154, 124, 10, 8), 2));
    let fake = Fake::new(vec![
        (4.0, press((158, 127))),
        (4.2, Act::Screen(window(), after)),
    ]);
    fake.nodes.replace(with_arrow);
    let first = point(4, "Name", "Spinner", Rect::from_xywh(104, 124, 60, 16));
    let brain = guide(&fake, vec![first, done()]);
    assert_eq!(brain.guide(0)["steps"][0]["name"], "Name");
}

/// A guide whose first answer has another window on top of it.
fn covered(process: Option<u32>, acts: Vec<(f64, Act)>, replies: Vec<Value>) -> (Fake, Replies) {
    covered_in(Fake::new(acts), process, replies)
}

fn covered_in(mut fake: Fake, process: Option<u32>, replies: Vec<Value>) -> (Fake, Replies) {
    fake.over.replace(Some(Rect::from_xywh(120, 100, 40, 30)));
    fake.over_process = process.unwrap_or(fake.over_process);
    let first = Replies::new(vec![bold()]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let mut out = flow::run(&fake, &first, &q, &mut |_| {});
    if out.pointed.as_ref().is_some_and(|p| p.behind_us) {
        out.cover(flow::Cover {
            name: String::new(),
            ours: true,
        });
    }
    assert_eq!((out.kind, out.reason.as_str()), (Kind::Changed, "covered"));
    let brain = Replies::new(replies);
    guide::run(&fake, &brain, "make it bold", &window(), out, false);
    (fake, brain)
}

#[test]
fn a_covered_button_is_pointed_at_for_free_once_the_window_on_top_is_gone() {
    let acts = vec![(5.0, Act::Over(None)), (9.0, press(BOLD))];
    let (fake, brain) = covered(None, acts, vec![done()]);
    assert_eq!(
        fake.states(),
        [State::Unsure, State::Step, State::Looking, State::Done]
    );
    let shown = fake.shown.borrow();
    let by = shown[0].cover.clone().expect("not said what is on top");
    assert_eq!((by.name.as_str(), by.ours), ("Find and Replace", false));
    assert_eq!(shown[1].cover, None);
    assert!(shown[1].outcome.as_ref().is_some_and(|o| o.point.is_some()));
    // The one question is the one after the press.
    assert_eq!(brain.count(), 1);
    assert_eq!(brain.guide(0)["steps"][0]["name"], "Bold");
}

#[test]
fn a_button_uncovered_on_another_screen_is_asked_about_again() {
    let acts = vec![
        (4.9, press((160, 140))),
        (5.0, Act::Screen(window(), moved_by(1))),
        (5.0, Act::Over(None)),
        (20.0, Act::Stop),
    ];
    let (fake, brain) = covered(None, acts, vec![bold()]);
    assert_eq!(fake.states(), [State::Unsure, State::Looking, State::Step]);
    // Nothing is told as done.
    assert_eq!(brain.count(), 1);
    assert!(brain.guide(0).is_null());
}

#[test]
fn a_button_that_stays_covered_costs_nothing() {
    let (fake, brain) = covered(None, vec![], vec![]);
    assert_eq!(fake.states(), [State::Unsure, State::Stopped]);
    assert_eq!(fake.last().reason, "idle");
    assert_eq!(brain.count(), 0);
}

#[test]
fn another_app_on_top_is_named_without_its_window_title() {
    let stop = || vec![(3.0, Act::Stop)];
    let (fake, _) = covered(Some(4321), stop(), vec![]);
    let by = fake.last().cover.expect("not said what is on top");
    assert_eq!((by.name.as_str(), by.ours), ("mail", false));
    let (fake, _) = covered(Some(std::process::id()), stop(), vec![]);
    let by = fake.last().cover.expect("not said what is on top");
    assert_eq!((by.name.as_str(), by.ours), ("", true));
}

fn not_sure() -> Value {
    json!({"action": "not_sure", "language": "en", "reason": "disagree"})
}

/// A guide whose second answer is "not sure"; what happens after that, 10 s in.
fn stuck(acts: Vec<(f64, Act)>, mut replies: Vec<Value>) -> (Fake, Replies) {
    let mut all = vec![(3.0, press(SUM))];
    all.extend(acts);
    let fake = Fake::new(all);
    replies.splice(0..0, [sum(), not_sure()]);
    let brain = guide(&fake, replies);
    (fake, brain)
}

#[test]
fn after_not_sure_a_press_that_changes_the_window_leads_to_a_new_look() {
    let acts = vec![
        (12.0, press((160, 140))),
        (12.5, Act::Screen(window(), moved_by(1))),
        (25.0, press(BOLD)),
    ];
    let (fake, brain) = stuck(acts, vec![bold(), done()]);
    let states = fake.states();
    assert_eq!(states[..2], [State::Looking, State::Unsure]);
    assert_eq!(states[2..4], [State::Looking, State::Step]);
    assert_eq!(states.last(), Some(&State::Done));
    assert!(fake.shown.borrow()[1].looks_again);
    // The person may have done the step or not: only the pressed button is told.
    let told = brain.guide(1);
    assert_eq!(told["steps"].as_array().map(Vec::len), Some(1));
    assert_eq!(told["steps"][0]["name"], "Sum");
}

#[test]
fn a_change_without_a_press_or_a_press_without_a_change_asks_nothing() {
    let end = |acts| stuck(acts, vec![]).1.count();
    assert_eq!(end(vec![(12.0, Act::Screen(window(), without_sum()))]), 1);
    assert_eq!(end(vec![(12.0, press((160, 140)))]), 1);
    // Back to a screen on which nothing was found.
    let there_and_back = vec![
        (12.0, press((160, 140))),
        (12.1, Act::Screen(window(), without_sum())),
        (12.9, Act::Screen(window(), nodes())),
    ];
    assert_eq!(end(there_and_back), 1);
}

#[test]
fn a_window_that_keeps_changing_is_waited_for() {
    let mut acts = vec![(12.0, press((160, 140)))];
    for i in 0..20 {
        acts.push((12.5 + f64::from(i), Act::Screen(window(), moved_by(1 + i))));
    }
    acts.push((50.0, Act::Stop));
    let mut fake = Fake::new(vec![(3.0, press(SUM))]);
    fake.acts.get_mut().extend(
        acts.into_iter()
            .map(|(s, a)| (Duration::from_secs_f64(s), a)),
    );
    let brain = guide(&fake, vec![sum(), not_sure(), bold()]);
    assert_eq!(brain.count(), 2);
    let at = fake.shown_at.borrow()[2];
    assert!(at >= Duration::from_secs(32), "asked at {at:?}");
}

#[test]
fn someone_still_typing_is_not_interrupted() {
    let mut acts = vec![
        (9.0, Act::Screen(window(), with_field(Some("")))),
        (12.0, press((160, 112))),
    ];
    for (i, text) in ["1", "12", "123", "1234"].into_iter().enumerate() {
        let at = 13.0 + 2.5 * f64::from(u32::try_from(i).unwrap());
        acts.push((at, Act::Screen(window(), with_field(Some(text)))));
    }
    acts.push((40.0, Act::Stop));
    let (fake, brain) = stuck(acts, vec![bold()]);
    assert_eq!(brain.count(), 2);
    let at = fake.shown_at.borrow()[2];
    assert!(at >= Duration::from_secs_f64(23.5), "asked at {at:?}");
}

#[test]
fn it_looks_by_itself_three_times_in_a_row_at_most() {
    let mut acts = Vec::new();
    for i in 0..5 {
        let at = 20.0 * f64::from(i + 1);
        acts.push((at, press((160, 140))));
        acts.push((at + 0.5, Act::Screen(window(), moved_by(1 + i))));
    }
    acts.push((130.0, next()));
    acts.push((150.0, Act::Stop));
    let (fake, brain) = stuck(acts, vec![not_sure(), not_sure(), not_sure(), not_sure()]);
    // One after the press on Sum, three by itself, one with the shortcut.
    assert_eq!(brain.count(), 5);
    let looks: Vec<bool> = fake
        .shown
        .borrow()
        .iter()
        .filter(|s| s.state == State::Unsure)
        .map(|s| s.looks_again)
        .collect();
    assert_eq!(looks, [true, true, true, false, true]);
}

#[test]
fn a_lessons_step_in_words_waits_for_next() {
    let words = json!({
        "action": "none", "language": "en", "explanation": "Press Ctrl+B.",
        "step_in_words": true,
        "lesson": {"id": "bold", "title": "Bold", "step": 2, "steps": 3},
    });
    let fake = Fake::new(vec![
        (3.0, press(SUM)),
        (12.0, press((160, 140))),
        (12.5, Act::Screen(window(), without_sum())),
        (60.0, next()),
    ]);
    let brain = guide(&fake, vec![sum(), words, done()]);
    assert_eq!(brain.count(), 2);
    assert!(!fake.shown.borrow()[1].looks_again);
    assert!(fake.clock() >= Duration::from_secs(60));
}

#[test]
fn a_window_that_opens_is_kept_clear_of_the_last_steps_words() {
    let dialog = WindowInfo {
        handle: 8,
        title: "Page Style".into(),
        owner_title: "Untitled 1".into(),
        rect: Rect::from_xywh(90, 90, 300, 200),
        ..window()
    };
    let rect = dialog.rect;
    let fake = Fake::new(vec![
        (3.0, press(SUM)),
        (3.5, Act::Screen(dialog, moved_by(1))),
        (20.0, Act::Stop),
    ]);
    guide(&fake, vec![sum(), bold()]);
    assert_eq!(fake.states(), [State::Looking, State::Looking, State::Step]);
    let shown = fake.shown.borrow();
    assert_eq!((shown[0].opened, shown[1].opened), (None, Some(rect)));
    // The step in it is shown beside it too.
    let step = shown[2].outcome.as_ref().and_then(|o| o.pointed.as_ref());
    assert_eq!(step.and_then(flow::Pointed::keep_clear), Some(rect));
}

#[test]
fn the_words_keep_clear_of_the_open_menu_or_the_whole_grid() {
    let menus = [
        Rect::from_xywh(120, 100, 60, 90),
        Rect::from_xywh(180, 120, 50, 40),
    ];
    let fake = Fake::new(vec![]);
    let first = Replies::new(vec![bold()]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: false,
    };
    let mut at = flow::run(&fake, &first, &q, &mut |_| {}).pointed.unwrap();
    assert_eq!(at.keep_clear(), None); // the app's main window
    at.menus = menus.to_vec();
    assert_eq!(at.keep_clear(), None); // not in the menu
    at.place.in_menu = true;
    assert_eq!(at.keep_clear(), Some(menus[0].union(&menus[1])));
    at.place.part = Some(Rect::from_xywh(124, 104, 4, 4));
    assert_eq!(at.keep_clear(), Some(at.place.rect));
}

#[test]
fn a_cover_that_comes_and_goes_by_itself_asks_nothing() {
    let mut acts = Vec::new();
    for i in 0..10 {
        let at = 10.0 * f64::from(i + 1);
        acts.push((at, Act::Screen(window(), moved_by(1 + i))));
        acts.push((at, Act::Over(None)));
        acts.push((at + 5.0, Act::Over(Some(Rect::from_xywh(120, 100, 40, 30)))));
    }
    acts.push((130.0, Act::Stop));
    let (fake, brain) = covered(None, acts, vec![]);
    assert_eq!(brain.count(), 0);
    assert_eq!(fake.states(), [State::Unsure, State::Unsure]);
    assert!(fake.last().looks_again && fake.last().cover.is_none());
}

#[test]
fn covered_again_and_again_it_still_looks_three_times_at_most() {
    let over = Some(Rect::from_xywh(120, 100, 40, 40));
    let mut acts = Vec::new();
    for i in 0..6 {
        let at = 20.0 * f64::from(i + 1);
        acts.push((at, press((160, 140))));
        acts.push((at, Act::Screen(window(), moved_by(1 + i))));
        acts.push((at, Act::Over(None)));
        acts.push((at + 2.6, Act::Over(over)));
    }
    acts.push((150.0, Act::Stop));
    let (fake, brain) = covered(None, acts, vec![bold(), bold(), bold()]);
    assert_eq!(brain.count(), 3);
    assert!(!fake.last().looks_again);
}

#[test]
fn typing_is_waited_for_also_when_something_else_changes_with_it() {
    let typed = |i: i32| {
        let mut all = with_field(Some(&"a".repeat(usize::try_from(i).unwrap())));
        all.push(node(
            "Button",
            &format!("{i} words"),
            Rect::from_xywh(170, 124, 20, 16),
            1,
        ));
        all
    };
    let mut acts = vec![
        (12.0, press((160, 130))),
        (12.1, Act::Screen(window(), typed(0))),
    ];
    for i in 1..=5 {
        acts.push((11.0 + 2.4 * f64::from(i), Act::Screen(window(), typed(i))));
    }
    acts.push((50.0, Act::Stop));
    let (fake, brain) = stuck(acts, vec![bold()]);
    assert_eq!(brain.count(), 2);
    let at = fake.shown_at.borrow()[2];
    assert!(at >= Duration::from_secs(26), "asked at {at:?}");
}

#[test]
fn a_button_of_the_window_on_top_listed_with_the_apps_is_no_change() {
    // LibreOffice lists the "Close" button of its open window with the main window's.
    let with_close = || {
        let mut all = nodes();
        all.push(node(
            "Button",
            "Close",
            Rect::from_xywh(146, 102, 10, 10),
            1,
        ));
        all
    };
    let run = |closed: Vec<UiNode>| {
        let acts = vec![
            (4.9, press((150, 106))),
            (5.0, Act::Screen(window(), closed)),
            (5.0, Act::Over(None)),
            (12.0, Act::Stop),
        ];
        let fake = Fake::new(acts);
        fake.nodes.replace(with_close());
        let (fake, brain) = covered_in(fake, None, vec![bold()]);
        (fake.states(), brain.count())
    };
    assert_eq!(run(nodes()), (vec![State::Unsure, State::Step], 0));
    // Something else changed too: a new look.
    assert_eq!(run(moved_by(1)).1, 1);
}

/// Models that take `secs` to answer. What the person does meanwhile waits, as on a PC.
struct Slow<'a> {
    fake: &'a Fake,
    replies: Replies,
    secs: u64,
}
impl Brain for Slow<'_> {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
        let until = self.fake.now.get() + Duration::from_secs(self.secs);
        self.fake.now.set(until);
        self.replies.point_ask(params)
    }
}

/// Sum is pressed at 3 s, and the models think about the next step until about 9 s.
fn while_thinking(acts: Vec<(f64, Act)>, replies: Vec<Value>) -> (Fake, Replies) {
    let mut all = vec![(3.0, press(SUM))];
    all.extend(acts);
    let fake = Fake::new(all);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    let brain = Slow {
        fake: &fake,
        replies: Replies::new(replies),
        secs: 5,
    };
    guide::run(&fake, &brain, "make it bold", &window(), out, true);
    let asked = brain.replies;
    (fake, asked)
}

#[test]
fn next_while_the_models_think_does_not_skip_the_step_they_answer_with() {
    let words = json!({"action": "none", "language": "en", "explanation": "Press Ctrl+S.",
                       "step_in_words": true});
    for (step, state) in [(bold(), State::Step), (words, State::Words)] {
        let acts = vec![(6.0, next()), (7.0, next()), (60.0, Act::Stop)];
        let (fake, brain) = while_thinking(acts, vec![step]);
        assert_eq!(brain.count(), 1);
        assert_eq!(fake.states(), [State::Looking, state]);
    }
}

#[test]
fn a_press_while_the_models_think_still_counts() {
    let acts = vec![(6.0, next()), (7.0, press(BOLD)), (60.0, Act::Stop)];
    let (fake, brain) = while_thinking(acts, vec![bold(), done()]);
    assert_eq!(brain.count(), 2);
    assert_eq!(brain.guide(1)["steps"][1]["name"], "Bold");
    assert_eq!(fake.last().state, State::Done);
}

#[test]
fn stopping_after_next_while_the_models_think_still_stops() {
    let acts = vec![(6.0, next()), (7.0, Act::Stop)];
    let (fake, brain) = while_thinking(acts, vec![bold()]);
    assert_eq!(brain.count(), 1);
    assert_eq!(fake.states(), [State::Looking]);
}

/// The desktop is in front between these two moments, because the app's window was
/// minimized or closed.
struct Desktop<'a> {
    fake: &'a Fake,
    from: Duration,
    until: Duration,
    closed: bool,
}

impl Desktop<'_> {
    fn shows(&self) -> bool {
        (self.from..self.until).contains(&self.fake.now.get())
    }
}

impl Eyes for Desktop<'_> {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        if !self.shows() {
            return self.fake.read(target, opts);
        }
        if self.closed {
            return Err(SeeError::WindowGone);
        }
        let os = FakeOs {
            window: Some(WindowInfo {
                minimized: true,
                ..window()
            }),
            nodes: vec![],
        };
        read_window(&os, target, opts)
    }
    fn foreground(&self) -> Option<u64> {
        self.fake.foreground().filter(|_| !self.shows())
    }
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        if !self.shows() {
            return self.fake.element_at(x, y);
        }
        Ok(Some(PointedElement {
            node: node("List", "Desktop", Rect::from_xywh(0, 0, 1920, 1080), 0),
            containers: vec![],
            window: 1000,
            process_id: 4242,
        }))
    }
}

impl Stage for Desktop<'_> {
    fn front(&self) -> Option<WindowInfo> {
        self.fake.front().filter(|_| !self.shows())
    }
    fn wait(&self, most: Duration) -> Option<Event> {
        self.fake.wait(most)
    }
    fn clock(&self) -> Duration {
        self.fake.clock()
    }
    fn running(&self) -> bool {
        self.fake.running()
    }
    fn show(&self, shown: Shown) {
        self.fake.show(shown);
    }
}

/// A guide that starts with Sum, with the desktop in front from 4.1 s until `until`.
fn on_the_desktop(
    acts: Vec<(f64, Act)>,
    until: f64,
    closed: bool,
    replies: Vec<Value>,
) -> (Fake, Replies) {
    let fake = Fake::new(acts);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
    let desktop = Desktop {
        fake: &fake,
        from: Duration::from_secs_f64(4.1),
        until: Duration::from_secs_f64(until),
        closed,
    };
    let brain = Replies::new(replies);
    guide::run(&desktop, &brain, "make it bold", &window(), out, true);
    (fake, brain)
}

#[test]
fn a_minimized_window_is_said_and_pointed_at_again_once_it_is_open() {
    let acts = vec![(4.0, press((180, 102))), (30.0, press(SUM))];
    let (fake, brain) = on_the_desktop(acts, 20.0, false, vec![done()]);
    assert_eq!(
        fake.states(),
        [State::Unsure, State::Moved, State::Looking, State::Done]
    );
    assert_eq!(fake.shown.borrow()[0].reason, "minimized");
    let at = fake.shown_at.borrow();
    assert!(at[0] < Duration::from_secs(7), "{:?}", at[0]);
    assert!(at[1] < Duration::from_secs(22), "{:?}", at[1]);
    // Pointing again is free: the one question is the one after the press.
    assert_eq!(brain.count(), 1);
}

#[test]
fn a_closed_app_ends_the_guide() {
    let by_the_step = vec![(4.0, press(SUM))];
    let by_its_x = vec![(4.0, press((180, 102)))];
    let by_the_keyboard = vec![];
    for (acts, states) in [
        (by_the_step, vec![State::Looking, State::Stopped]),
        (by_its_x, vec![State::Looking, State::Stopped]),
        (by_the_keyboard, vec![State::Unsure, State::Stopped]),
    ] {
        let (fake, brain) = on_the_desktop(acts, 1000.0, true, vec![]);
        assert_eq!(fake.states(), states);
        assert_eq!(fake.last().reason, "closed");
        // The pointer doesn't stay on the desktop meanwhile.
        let first = fake.shown_at.borrow()[0];
        assert!(first < Duration::from_secs(8), "{first:?}");
        assert!(fake.clock() < Duration::from_secs(17), "{:?}", fake.clock());
        assert_eq!(brain.count(), 0);
    }
}

#[test]
fn an_app_closed_while_nothing_was_pointed_at_ends_the_guide() {
    let unsure = json!({"action": "not_sure", "reason": "disagree", "language": "en"});
    let fake = Fake::new(vec![(1.0, press(SUM))]);
    let q = Question {
        text: "make it bold".into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: true,
    };
    let out = flow::run(&fake, &Replies::new(vec![unsure]), &q, &mut |_| {});
    let desktop = Desktop {
        fake: &fake,
        from: Duration::from_secs(5),
        until: Duration::from_secs(1000),
        closed: true,
    };
    let brain = Replies::new(vec![]);
    guide::run(&desktop, &brain, "make it bold", &window(), out, false);
    assert_eq!(fake.states(), [State::Unsure, State::Stopped]);
    assert_eq!(fake.last().reason, "closed");
    assert!(fake.clock() < Duration::from_secs(17), "{:?}", fake.clock());
}

#[test]
fn an_app_without_a_window_for_a_moment_is_not_closed() {
    // A sign-in window has gone and the main one comes one, three or nine seconds later.
    for back in [5.1, 7.0, 13.0] {
        let acts = vec![(4.0, press(SUM)), (30.0, Act::Stop)];
        let (fake, brain) = on_the_desktop(acts, back, true, vec![bold()]);
        assert_eq!(brain.count(), 1, "{back}");
        assert_eq!(fake.states(), [State::Looking, State::Step], "{back}");
    }
}

#[test]
fn a_window_minimized_while_the_models_think_is_read_again_once_it_is_open() {
    // The models are asked about the window at about 6 s and take 5 s.
    for back in [13.0, 30.0] {
        let fake = Fake::new(vec![(4.0, press(SUM)), (60.0, Act::Stop)]);
        let q = Question {
            text: "make it bold".into(),
            target: Target::Handle(7),
            prefetched: None,
            guide: None,
            guiding: true,
        };
        let out = flow::run(&fake, &Replies::new(vec![sum()]), &q, &mut |_| {});
        let desktop = Desktop {
            fake: &fake,
            from: Duration::from_secs(8),
            until: Duration::from_secs_f64(back),
            closed: false,
        };
        let brain = Slow {
            fake: &fake,
            replies: Replies::new(vec![bold(), bold()]),
            secs: 5,
        };
        guide::run(&desktop, &brain, "make it bold", &window(), out, true);
        assert_eq!(brain.replies.count(), 2, "{back}");
        assert_eq!(fake.last().state, State::Step, "{back}");
    }
}

#[test]
fn a_dialog_closed_with_enter_is_said_and_asks_nothing() {
    let dialog = WindowInfo {
        handle: 8,
        title: "Page Style".into(),
        owner_title: "Untitled 1".into(),
        ..window()
    };
    let ok = Rect::from_xywh(104, 104, 16, 16);
    let fake = Fake::new(vec![
        (3.0, press(SUM)),
        (
            3.2,
            Act::Screen(
                dialog,
                vec![nodes()[0].clone(), node("Button", "OK", ok, 1)],
            ),
        ),
        (12.0, Act::Screen(window(), nodes())),
        (40.0, Act::Stop),
    ]);
    let brain = guide(&fake, vec![sum(), point(1, "OK", "Button", ok)]);
    assert_eq!(brain.count(), 1);
    assert_eq!(
        fake.states(),
        [State::Looking, State::Looking, State::Step, State::Unsure]
    );
    assert_eq!(fake.last().reason, "window_closed");
}

#[test]
fn a_password_field_is_told_from_other_fields() {
    let is_password = |secret: bool| {
        let fake = Fake::new(vec![]);
        let mut all = with_field(None);
        all.last_mut().unwrap().is_password = secret;
        fake.nodes.replace(all);
        let q = Question {
            text: "sign in".into(),
            target: Target::Handle(7),
            prefetched: None,
            guide: None,
            guiding: true,
        };
        let out = flow::run(&fake, &Replies::new(vec![field()]), &q, &mut |_| {});
        out.pointed.expect("not pointed").around.is_password
    };
    assert!(is_password(true));
    assert!(!is_password(false));
}

#[test]
fn a_window_minimized_after_the_step_is_read_once_it_is_open() {
    let acts = vec![(4.0, press(SUM)), (40.0, Act::Stop)];
    let (fake, brain) = on_the_desktop(acts, 20.0, false, vec![bold()]);
    // Nothing was asked about the minimized window.
    assert_eq!(brain.count(), 1);
    assert_eq!(
        fake.states(),
        [State::Looking, State::Unsure, State::Looking, State::Step]
    );
    let shown = fake.shown.borrow();
    let out = shown[1].outcome.as_ref().expect("no outcome");
    assert_eq!(out.reason, "window_minimized");
    assert!(shown[1].looks_again);
}
