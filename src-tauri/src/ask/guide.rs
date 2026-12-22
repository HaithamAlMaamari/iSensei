//! "Guide me step by step": after the first answer, point at each next control once
//! the person has done the step before it. Off unless the person asks for it.
//!
//! iSensei never clicks. It notices that the person pressed the control it pointed at
//! (mouse presses only, compared and forgotten), or that they said "next" with the
//! shortcut, waits until the window has settled, and asks the models again with the
//! steps done so far. Both must agree on every step, and on "done".
//!
//! Plain Rust over [`Stage`], so it is tested anywhere with a fake window, a fake clock
//! and recorded replies. [`super::commands`] wires it to the OS and the overlay.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use super::flow::{self, Brain, Eyes, Kind, Outcome, Question, recheck_options};
use super::on_top::{OnTop, on_top};
use super::recheck::{Recheck, recheck};
use crate::see::platform::{PointedElement, SeeError, Target};
use crate::see::types::{Rect, Snapshot, WindowInfo};

/// Most paid questions in one guide, the first included.
pub const MAX_STEPS: u32 = 15;
/// The guide stops when the person has done nothing for this long.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// How often the loop looks for a press or a stop.
const POLL: Duration = Duration::from_millis(200);
/// How often it looks at the app in front and at the pointed control.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// Looks in a row that must say the same before the guide acts on them.
const SURE: u32 = 2;
/// Typing is over when the field has not changed for this long.
const TYPING_REST: Duration = Duration::from_secs(2);
/// After a press somewhere else, when to check that the control is still there.
const AFTER_OTHER_PRESS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// Waiting for the window after a step: between reads, before believing that nothing
/// changed, and at most.
const SETTLE_EVERY: Duration = Duration::from_millis(300);
const SETTLE_SAME: Duration = Duration::from_millis(1500);
const SETTLE_MAX: Duration = Duration::from_secs(10);

/// What the person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A mouse button went down here (global physical pixels).
    Press { x: i32, y: i32 },
    /// The "next step" shortcut.
    Next,
}

/// What the guide shows, beside the pointer or on a card of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting for the window, or for the models.
    Looking,
    /// Point at the control.
    Step,
    /// The same control, moved. Point again, without reading it aloud again.
    Moved,
    /// The step has no control to point at: say it.
    Words,
    /// No step to show (not sure, covered, unreadable). The person can go on alone.
    Unsure,
    Done,
    Stopped,
}

/// One thing to show. `outcome` has the words; `reason` says why it stopped.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub state: State,
    pub reason: &'static str,
    /// Language of the question, for the fixed wording.
    pub language: String,
    pub outcome: Option<Outcome>,
}

/// The world the guide runs in. The real one is in `commands`; tests use a fake.
pub trait Stage: Eyes {
    /// The app window in front now, iSensei's own passed over.
    fn front(&self) -> Option<WindowInfo>;
    /// Waits up to `most` for the person to do something.
    fn wait(&self, most: Duration) -> Option<Event>;
    /// Time since the guide started.
    fn clock(&self) -> Duration;
    /// False once the person stopped the guide or asked something else.
    fn running(&self) -> bool;
    fn show(&self, shown: Shown);
}

/// A step the person has done.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DoneStep {
    /// The control's name, or the words of a step that has none.
    name: String,
    control_type: String,
    typed: bool,
}

/// What the models are told about the guide so far (`guide` in `point.ask`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trail {
    steps: Vec<DoneStep>,
    /// The lesson being followed, and its last step the person did.
    lesson: Option<(String, u32)>,
    /// The how-to page being followed: file and section.
    doc: Option<(String, String)>,
}

impl Trail {
    /// The first answer that comes from a lesson or a page sets what the guide follows.
    fn follow(&mut self, out: &Outcome) {
        if self.lesson.is_some() || self.doc.is_some() {
            return;
        }
        if let Some(l) = &out.lesson {
            self.lesson = Some((l.id.clone(), 0));
        } else if let Some(d) = &out.doc {
            self.doc = Some((d.file.clone(), d.section.clone()));
        }
    }

    fn push(&mut self, out: &Outcome, typed: bool) {
        let step = match (&out.pointed, &out.target) {
            (Some(p), target) => DoneStep {
                name: target
                    .as_ref()
                    .map_or_else(|| p.chosen.name.clone(), |t| t.name.clone()),
                control_type: p.chosen.control_type.clone(),
                typed,
            },
            _ => DoneStep {
                name: out.explanation.clone(),
                control_type: String::new(),
                typed,
            },
        };
        self.steps.push(step);
        if let (Some((_, done)), Some(l)) = (&mut self.lesson, &out.lesson) {
            *done = l.step;
        }
    }

    /// `None` until a step is done: that question is asked like the first one.
    pub fn to_json(&self) -> Option<Value> {
        if self.steps.is_empty() {
            return None;
        }
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|s| json!({"name": s.name, "control_type": s.control_type, "typed": s.typed}))
            .collect();
        let mut v = json!({ "steps": steps });
        if let Some((id, step)) = &self.lesson {
            v["lesson"] = json!({"id": id, "step": step});
        }
        if let Some((file, section)) = &self.doc {
            v["doc"] = json!({"file": file, "section": section});
        }
        Some(v)
    }
}

/// How waiting for one step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The person did it.
    Done {
        typed: bool,
    },
    /// It is no longer on screen, or can't be shown: look again.
    Again,
    Stop(&'static str),
    /// Stopped by the person: show nothing more.
    Quiet,
}

/// Runs a guide from its first answer until it is done or stops. `first` is already on
/// screen when it points and the caller showed it; otherwise pass `first_shown: false`.
pub fn run(
    stage: &dyn Stage,
    brain: &dyn Brain,
    goal: &str,
    app: &WindowInfo,
    first: Outcome,
    first_shown: bool,
) {
    let language = first.language.clone().unwrap_or_default();
    let guide = Guide {
        stage,
        brain,
        goal,
        app,
        language,
    };
    guide.run(first, first_shown);
}

struct Guide<'a> {
    stage: &'a dyn Stage,
    brain: &'a dyn Brain,
    goal: &'a str,
    app: &'a WindowInfo,
    language: String,
}

impl Guide<'_> {
    fn run(&self, first: Outcome, mut shown: bool) {
        let mut trail = Trail::default();
        let mut out = first;
        let mut asked = 1;
        loop {
            trail.follow(&out);
            let end = if out.kind == Kind::Point {
                if !shown {
                    self.show(State::Step, "", Some(&out));
                }
                self.wait_for_press(&mut out)
            } else {
                let words = out.kind == Kind::Answer && !out.explanation.is_empty();
                let state = if words { State::Words } else { State::Unsure };
                self.show(state, "", Some(&out));
                self.wait_for_next(&out)
            };
            shown = false;
            match end {
                End::Done { typed } => trail.push(&out, typed),
                End::Again => {}
                End::Stop(why) => return self.show(State::Stopped, why, None),
                End::Quiet => return,
            }
            let seen = out.pointed.as_ref().map(|p| p.seen);
            let mut tries = 0;
            loop {
                if asked >= MAX_STEPS {
                    return self.show(State::Stopped, "steps", None);
                }
                self.show(State::Looking, "", None);
                let window = match self.settle(if tries == 0 { seen } else { None }) {
                    Ok(w) => w,
                    Err(End::Stop(why)) => return self.show(State::Stopped, why, None),
                    Err(_) => return,
                };
                asked += 1;
                out = self.ask(window, &trail);
                if !self.stage.running() {
                    return;
                }
                tries += 1;
                // The window changed while the models looked: ask about the new one, once.
                if out.kind == Kind::Changed && out.reason != "covered" && tries < 2 {
                    continue;
                }
                break;
            }
            if out.done {
                return self.show(State::Done, "", Some(&out));
            }
            if out.kind == Kind::Error
                || matches!(out.reason.as_str(), "window_private" | "window_elevated")
            {
                return self.show(State::Stopped, "", Some(&out));
            }
        }
    }

    fn ask(&self, window: u64, trail: &Trail) -> Outcome {
        let q = Question {
            text: self.goal.to_owned(),
            target: Target::Handle(window),
            prefetched: None,
            guide: trail.to_json(),
        };
        let mut out = flow::run(self.stage, self.brain, &q, &mut |_| {});
        if out.pointed.as_ref().is_some_and(|p| p.behind_us) {
            // One of iSensei's own windows is over the control and stays there.
            out.cover();
        }
        out
    }

    fn show(&self, state: State, reason: &'static str, outcome: Option<&Outcome>) {
        if self.stage.running() {
            self.stage.show(Shown {
                state,
                reason,
                language: self.language.clone(),
                outcome: outcome.cloned(),
            });
        }
    }

    /// Another app is in front. `None` when it can't be told.
    fn other_app(&self, front: Option<&WindowInfo>) -> bool {
        front.is_some_and(|w| {
            w.process_id != self.app.process_id || w.process_name != self.app.process_name
        })
    }

    /// The pointed control: wait until it is pressed (or typed in), or has gone.
    fn wait_for_press(&self, out: &mut Outcome) -> End {
        let Some(mut pointed) = out.pointed.clone() else {
            return End::Again;
        };
        let typing = takes_text(&pointed.chosen.control_type);
        let mut spot = out.point.unwrap_or_else(|| {
            let (x, y) = pointed.place.rect.center();
            flow::ScreenPoint { x, y }
        });
        let look = |x: i32, y: i32| self.stage.element_at(x, y);
        let mut field = Field::new(text_at(look(px(spot.x), px(spot.y))));
        let (mut away, mut missing, mut pressed) = (0, 0, false);
        let mut last = self.stage.clock();
        let mut next_look = last + LOOK_EVERY;
        let mut checks: Vec<Duration> = Vec::new();
        loop {
            let event = self.stage.wait(POLL);
            if !self.stage.running() {
                return End::Quiet;
            }
            let now = self.stage.clock();
            match event {
                Some(Event::Next) => {
                    return End::Done {
                        typed: field.changed(),
                    };
                }
                Some(Event::Press { x, y }) => {
                    last = now;
                    if self.hits(&pointed.window, &pointed.place.rect, x, y) {
                        let greyed = out.target.as_ref().is_some_and(|t| !t.enabled)
                            && !matches!(look(x, y), Ok(Some(e)) if e.node.enabled);
                        if greyed {
                            continue; // pressing it did nothing
                        }
                        if !typing {
                            return End::Done { typed: false };
                        }
                        pressed = true;
                    } else {
                        checks = AFTER_OTHER_PRESS.iter().map(|d| now + *d).collect();
                    }
                }
                None => {}
            }
            if now.saturating_sub(last) >= IDLE {
                return End::Stop("idle");
            }
            if checks.first().is_some_and(|at| now >= *at) {
                checks.remove(0);
                match self.look_for(&pointed) {
                    (Recheck::Here(rect), Some(window)) if rect != pointed.place.rect => {
                        // The window moved or the page scrolled: follow it, for free.
                        pointed.place.frame = window.rect;
                        pointed.window = window;
                        pointed.chosen.rect = rect;
                        pointed.place.rect = rect;
                        match on_top(&pointed.chosen, &pointed.place, std::process::id(), look) {
                            OnTop::Clear(p) => {
                                spot = p;
                                out.point = Some(p);
                                out.pointed = Some(pointed.clone());
                                self.show(State::Moved, "", Some(out));
                            }
                            _ => return End::Again,
                        }
                    }
                    (Recheck::Changed(code), _) if code != "minimized" => {
                        return gone(pressed, &field);
                    }
                    _ => {}
                }
            }
            if now < next_look {
                continue;
            }
            next_look = now + LOOK_EVERY;
            let front = self.stage.front();
            away = if self.other_app(front.as_ref()) {
                away + 1
            } else {
                0
            };
            if away >= SURE {
                return End::Stop("other_app");
            }
            if away > 0 {
                continue;
            }
            let there = still_there(&pointed, look);
            missing = if there { 0 } else { missing + 1 };
            if missing >= SURE {
                return gone(pressed, &field);
            }
            if typing && there {
                let text = text_at(look(px(spot.x), px(spot.y)));
                if field.look(text, now) {
                    last = now;
                }
                if field.changed() && now.saturating_sub(field.since) >= TYPING_REST {
                    return End::Done { typed: true };
                }
            }
        }
    }

    /// Nothing to point at: wait until the person says "next".
    fn wait_for_next(&self, out: &Outcome) -> End {
        let start = self.stage.clock();
        let mut next_look = start + LOOK_EVERY;
        let (mut away, mut last) = (0, start);
        loop {
            let event = self.stage.wait(POLL);
            if !self.stage.running() {
                return End::Quiet;
            }
            let now = self.stage.clock();
            match event {
                // A step in words is done; without words there is no step to record.
                Some(Event::Next)
                    if matches!(out.kind, Kind::Answer | Kind::NotSure)
                        && !out.explanation.is_empty() =>
                {
                    return End::Done { typed: false };
                }
                Some(Event::Next) => return End::Again,
                Some(Event::Press { .. }) => last = now,
                None => {}
            }
            if now.saturating_sub(last) >= IDLE {
                return End::Stop("idle");
            }
            if now >= next_look {
                next_look = now + LOOK_EVERY;
                away = if self.other_app(self.stage.front().as_ref()) {
                    away + 1
                } else {
                    0
                };
                if away >= SURE {
                    return End::Stop("other_app");
                }
            }
        }
    }

    /// The press is on the control, wherever its window is now.
    fn hits(&self, window: &WindowInfo, rect: &Rect, x: i32, y: i32) -> bool {
        let inside = |r: &Rect| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if inside(rect) {
            return true;
        }
        let Some(now) = self.stage.front().filter(|w| w.handle == window.handle) else {
            return false;
        };
        let (dx, dy) = (
            now.rect.left - window.rect.left,
            now.rect.top - window.rect.top,
        );
        (dx, dy) != (0, 0)
            && inside(&Rect::new(
                rect.left + dx,
                rect.top + dy,
                rect.right + dx,
                rect.bottom + dy,
            ))
    }

    /// Looks for the control again: where it is now, and its window.
    fn look_for(&self, p: &flow::Pointed) -> (Recheck, Option<WindowInfo>) {
        let after = match self
            .stage
            .read(Target::Handle(p.window.handle), &recheck_options())
        {
            Ok(s) => s,
            Err(SeeError::WindowGone) => return (Recheck::Changed("window_gone"), None),
            Err(_) => return (Recheck::Here(p.place.rect), None), // can't tell: leave it
        };
        let found = recheck(&p.window, &p.menus, &p.chosen, &after, None);
        (found, after.window)
    }

    /// Waits until the app has reacted and two looks in a row are the same, and returns
    /// the window to read (a dialog the step opened is a new one).
    fn settle(&self, before: Option<u64>) -> Result<u64, End> {
        let start = self.stage.clock();
        let mut last: Option<u64> = None;
        let mut window = self.app.handle;
        let mut away = 0;
        loop {
            // Presses made meanwhile are not steps.
            let until = self.stage.clock() + SETTLE_EVERY;
            loop {
                let now = self.stage.clock();
                if now >= until {
                    break;
                }
                self.stage.wait(until.checked_sub(now).unwrap_or(POLL));
                if !self.stage.running() {
                    return Err(End::Quiet);
                }
            }
            let waited = self.stage.clock().saturating_sub(start);
            let front = self.stage.front();
            if self.other_app(front.as_ref()) {
                away += 1;
                // A slow app can leave another one in front for a moment.
                if away > SURE && waited >= SETTLE_SAME {
                    return Err(End::Stop("other_app"));
                }
                continue;
            }
            away = 0;
            if let Some(w) = front {
                window = w.handle;
            }
            let now = self
                .stage
                .read(Target::Handle(window), &recheck_options())
                .ok()
                .map(|s| signature(&s));
            let same = now.is_some() && now == last;
            if same && (before.is_some_and(|b| now != Some(b)) || waited >= SETTLE_SAME)
                || waited >= SETTLE_MAX
            {
                return Ok(window);
            }
            last = now;
        }
    }
}

/// The control left the screen. If the person was typing in it, that step is done (Enter
/// closed the dialog); otherwise look again without counting it as done.
fn gone(pressed: bool, field: &Field) -> End {
    if pressed || field.changed() {
        End::Done {
            typed: field.changed(),
        }
    } else {
        End::Again
    }
}

/// A field: the step is typing, not one press.
pub fn takes_text(control_type: &str) -> bool {
    matches!(control_type, "Edit" | "Spinner")
}

fn px(v: f64) -> i32 {
    v.round() as i32
}

/// Watches a field for typing. Only a hash of its text is kept, in memory; the keys
/// themselves are never seen.
struct Field {
    first: Option<u64>,
    now: Option<u64>,
    since: Duration,
}

impl Field {
    fn new(text: Option<u64>) -> Self {
        Self {
            first: text,
            now: text,
            since: Duration::ZERO,
        }
    }

    /// Takes a fresh look; true when the text differs from the last look.
    fn look(&mut self, text: Option<u64>, at: Duration) -> bool {
        if text.is_none() || text == self.now {
            return false;
        }
        let first_look = self.now.is_none();
        self.now = text;
        if first_look {
            self.first = text;
            return false;
        }
        self.since = at;
        true
    }

    fn changed(&self) -> bool {
        self.now != self.first
    }
}

/// A hash of the text in the field at a spot. `None` for passwords and other controls.
fn text_at(at: Result<Option<PointedElement>, SeeError>) -> Option<u64> {
    let node = at.ok()??.node;
    node.value.filter(|_| !node.is_password).map(|v| hash(&v))
}

fn hash(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// The pointed control still takes the press. A tooltip or iSensei's own window over it
/// does not count against it.
fn still_there(
    p: &flow::Pointed,
    look: impl Fn(i32, i32) -> Result<Option<PointedElement>, SeeError>,
) -> bool {
    let passing = std::cell::Cell::new(false);
    let found = on_top(&p.chosen, &p.place, std::process::id(), |x, y| {
        let at = look(x, y);
        match &at {
            Ok(Some(e)) if e.node.control_type == "ToolTip" => passing.set(true),
            Ok(None) | Err(_) => passing.set(true),
            _ => {}
        }
        at
    });
    passing.get() || found != OnTop::Covered
}

/// A number that changes when what is on screen changes: which window, and the names,
/// places and states of its controls. Kept in memory only.
pub fn signature(s: &Snapshot) -> u64 {
    let mut h = DefaultHasher::new();
    s.window.as_ref().map(|w| w.handle).hash(&mut h);
    for c in &s.candidates {
        c.control_type.hash(&mut h);
        c.name.hash(&mut h);
        c.enabled.hash(&mut h);
        c.value.hash(&mut h);
        (c.rect.left, c.rect.top, c.rect.right, c.rect.bottom).hash(&mut h);
    }
    h.finish()
}
