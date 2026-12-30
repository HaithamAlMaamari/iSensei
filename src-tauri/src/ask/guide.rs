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

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use super::again::{self, Place, value_at};
use super::flow::{self, Brain, Cover, Eyes, Kind, Outcome, Question, recheck_options};
use super::on_top::{OnTop, has_own_press, on_top};
use super::recheck::{Chosen, Recheck, recheck, same_text};
use crate::see::image::same_but_cursor;
use crate::see::platform::{PointedElement, SeeError, Target};
use crate::see::types::{Candidate, Rect, Snapshot, UiNode, WindowInfo};
use crate::see::{ReadOptions, is_browser};

/// Most paid questions in one guide, the first included.
pub const MAX_STEPS: u32 = 15;
/// The guide stops when the person has done nothing for this long.
pub const IDLE: Duration = Duration::from_secs(5 * 60);

/// How often the loop looks for a press or a stop.
const POLL: Duration = Duration::from_millis(200);
/// How often it looks at the app in front and at the pointed control.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How often it reads the window when the spot alone can't tell that the page scrolled.
const READ_EVERY: Duration = Duration::from_secs(2);
/// Looks in a row that must say the same before the guide acts on them.
const SURE: u32 = 2;
/// Typing is over when the field has not changed for this long.
const TYPING_REST: Duration = Duration::from_secs(3);
/// After a press somewhere else, when to check that the control is still there.
const AFTER_OTHER_PRESS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// A press this recent can be why the control went away.
const RECENT_PRESS: Duration = Duration::from_secs(5);
/// Waiting for the window after a step: between reads, before believing that nothing
/// changed, and at most.
const SETTLE_EVERY: Duration = Duration::from_millis(200);
const SETTLE_SAME: Duration = Duration::from_millis(1500);
/// The same, when there is nothing to compare the window with.
const SETTLE_BLIND: Duration = Duration::from_millis(1000);
const SETTLE_MAX: Duration = Duration::from_secs(10);
/// The app is closed when its windows have been gone for this long with nothing in front.
/// Between a splash screen or a sign-in window and the main one there can be none for
/// several seconds.
const CLOSED: Duration = Duration::from_secs(10);
/// After this long without a window the pointer goes: it would be on the desktop.
const NO_WINDOW: Duration = Duration::from_millis(1500);

/// Paid looks in a row that iSensei takes by itself while it finds nothing to point at.
/// After that it waits for the "next" shortcut.
const MAX_OWN_LOOKS: u32 = 3;
/// After this much of [`TYPING_REST`] the window is already read for the next question.
const READ_IN_REST: Duration = Duration::from_secs(2);

/// How long a changed window must stay the same before such a look, and how long when only
/// what is in its fields changed: the person may still be typing.
const REST: Duration = Duration::from_secs(1);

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
    /// No step to show (not sure, covered, gone, unreadable). The person can go on alone.
    Unsure,
    Done,
    Stopped,
}

/// One thing to show. `outcome` has the words; `reason` says why it stopped,
/// or why the control can't be pointed at any more (`gone`, `covered`, `minimized`,
/// `window_closed`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub state: State,
    pub reason: &'static str,
    /// Language of the question, for the fixed wording.
    pub language: String,
    pub outcome: Option<Outcome>,
    /// What is on top of the control, with the reason `covered`.
    pub cover: Option<Cover>,
    /// While looking: the menu or the dialog that is open now, so that the last step's
    /// words don't cover it.
    pub opened: Option<Rect>,
    /// Nothing to point at: iSensei looks again by itself once the person has pressed
    /// something and the window has changed.
    pub looks_again: bool,
    /// Names of the shortcuts for the next step and to stop; the stage knows them.
    pub next: &'static str,
    pub stop: &'static str,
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
    /// The person wants something done, not just to get to a place: no need to ask again
    /// at every field.
    is_task: bool,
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
        self.is_task |= out.is_task;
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
        if self.is_task {
            v["is_task"] = json!(true);
        }
        Some(v)
    }
}

/// How waiting for one step ended.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    /// The person did it.
    Done {
        typed: bool,
    },
    /// They typed, and nothing happened for [`TYPING_REST`].
    Rested,
    /// It is no longer on screen, or can't be shown: look again.
    Again,
    /// The person went on by themselves and the window shows something new: look again.
    /// Whether they did the step isn't known, so it is never told as done.
    Changed,
    /// Nothing is on top of it any more: point at it.
    Clear(flow::ScreenPoint),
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
        kept: RefCell::default(),
        window: Cell::new(app.handle),
        closed_since: Cell::new(None),
    };
    guide.run(first, first_shown);
}

/// A window that was read for the next question while it was still being watched. Used only
/// if every look after the read shows the same as the one before it.
struct Ahead {
    /// When the look before the read was taken.
    at: Duration,
    seen: u64,
    snapshot: Snapshot,
}

/// A window that is still: which one, its signature, and its read if there is one already.
struct Settled {
    window: u64,
    seen: Option<u64>,
    read: Option<Snapshot>,
}

struct Guide<'a> {
    stage: &'a dyn Stage,
    brain: &'a dyn Brain,
    goal: &'a str,
    app: &'a WindowInfo,
    language: String,
    /// Presses made while the models were thinking, for the step they answered with.
    kept: RefCell<VecDeque<Event>>,
    /// The app's window that was last in front.
    window: Cell<u64>,
    /// Since when the app's windows are gone with nothing in front.
    closed_since: Cell<Option<Duration>>,
}

impl Guide<'_> {
    fn run(&self, first: Outcome, mut shown: bool) {
        let mut trail = Trail::default();
        let mut out = first;
        let mut asked = 1;
        // A second look that found nothing: this page keeps moving, so don't pay for more.
        let mut in_vain = false;
        // Looks iSensei took by itself since it last had something to point at, and the
        // screens on which the models found nothing meanwhile.
        let mut own_looks = 0;
        let mut found_nothing: Vec<u64> = Vec::new();
        let mut asked_about: Option<u64> = None;
        // The window as it was read while the person rested from typing.
        let mut ahead: Option<Ahead> = None;
        loop {
            trail.follow(&out);
            if out.kind == Kind::Point {
                own_looks = 0;
                found_nothing.clear();
            } else if let Some(screen) = asked_about.filter(|_| !minimized(&out)) {
                found_nothing.push(screen);
            }
            let end = if out.kind == Kind::Point {
                if !shown {
                    self.show(State::Step, "", Some(&out));
                }
                self.wait_for_press(&mut out, &mut ahead)
            } else if out.hidden.is_some() {
                self.show(State::Unsure, "", Some(&out));
                found_nothing.extend(out.hidden.as_ref().map(|p| p.seen));
                let looks = (own_looks < MAX_OWN_LOOKS).then_some(&found_nothing);
                self.wait_for_clear(&mut out, looks)
            } else {
                let state = if out.step_in_words && out.kind == Kind::Answer {
                    State::Words
                } else {
                    State::Unsure
                };
                // A lesson or a page goes from step to step: it can't tell from the window
                // that a step in words was done.
                let follows = out.step_in_words && (out.lesson.is_some() || out.doc.is_some());
                let looks = own_looks < MAX_OWN_LOOKS && !follows;
                self.show_with(state, "", Some(&out), None, looks);
                self.wait_for_next(&out, looks.then_some(&found_nothing), false)
            };
            shown = false;
            match end {
                End::Done { typed } => trail.push(&out, typed),
                End::Rested => trail.push(&out, true),
                End::Again => own_looks = 0,
                End::Changed => own_looks += 1,
                End::Clear(at) => {
                    out.uncover(at);
                    continue;
                }
                End::Stop(why) => return self.show(State::Stopped, why, None),
                End::Quiet => return,
            }
            // After typing, the window differs by the text alone, which says nothing about
            // whether the app has reacted.
            let typed = matches!(end, End::Done { typed: true } | End::Rested);
            // The app had its time to react while the field rested.
            let at_least = if end == End::Rested {
                Duration::ZERO
            } else {
                SETTLE_BLIND
            };
            let seen = out.pointed.as_ref().map(|p| p.seen).filter(|_| !typed);
            let mut ahead = ahead.take().filter(|_| end == End::Rested);
            let mut tries = 0;
            loop {
                if asked >= MAX_STEPS {
                    return self.show(State::Stopped, "steps", None);
                }
                self.show(State::Looking, "", None);
                let started = self.stage.clock();
                let (seen, at_least) = if tries == 0 {
                    (seen, at_least)
                } else {
                    (None, SETTLE_BLIND)
                };
                let still = match self.settle(seen, at_least, ahead.take()) {
                    Ok(s) => s,
                    Err(End::Stop(why)) => return self.show(State::Stopped, why, None),
                    Err(_) => return,
                };
                asked += 1;
                let before = still.seen;
                asked_about = before;
                let settled = self.stage.clock();
                out = self.ask(still.window, still.read, &trail);
                self.keep_presses();
                let t = &out.timings;
                // Timings only: never the task, the answer or any pixels.
                eprintln!(
                    "[guide] {:?}: settle {} ms, read {} ms, brain {} ms (models {} ms, {} round(s)), recheck {} ms",
                    out.kind,
                    settled.saturating_sub(started).as_millis(),
                    t.read,
                    t.brain,
                    t.models,
                    t.rounds,
                    t.recheck,
                );
                if !self.stage.running() {
                    return;
                }
                tries += 1;
                // The window changed while the models looked: ask about the new one, once.
                let look_again = tries < 2
                    && match out.kind {
                        Kind::Changed => out.reason != "covered",
                        Kind::Answer if out.done || out.step_in_words => false,
                        Kind::Answer | Kind::NotSure => !in_vain && self.changed_since(before),
                        _ => false,
                    };
                in_vain |= tries == 2 && out.kind != Kind::Point && !out.done;
                if !look_again {
                    break;
                }
                // Minimized meanwhile: what the models found there was never shown.
                found_nothing.extend(before.filter(|_| !minimized(&out)));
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

    fn ask(&self, window: u64, read: Option<Snapshot>, trail: &Trail) -> Outcome {
        let q = Question {
            text: self.goal.to_owned(),
            target: Target::Handle(window),
            prefetched: read,
            guide: trail.to_json(),
            guiding: true,
        };
        let mut out = flow::run(self.stage, self.brain, &q, &mut |_| {});
        if out.pointed.as_ref().is_some_and(|p| p.behind_us) {
            // One of iSensei's own windows is over the control and stays there.
            out.cover(Cover {
                name: String::new(),
                ours: true,
            });
        }
        out
    }

    /// What the person did next, waiting up to `most` for it.
    fn wait(&self, most: Duration) -> Option<Event> {
        let kept = self.kept.borrow_mut().pop_front();
        kept.or_else(|| self.stage.wait(most))
    }

    /// Drops every "next" from while the models were thinking: nobody has seen the step it
    /// would skip. The person may have pressed the right control already, so presses stay.
    fn keep_presses(&self) {
        while let Some(event) = self.stage.wait(Duration::ZERO) {
            if event != Event::Next {
                self.kept.borrow_mut().push_back(event);
            }
        }
    }

    fn show(&self, state: State, reason: &'static str, outcome: Option<&Outcome>) {
        let cover = outcome.and_then(|o| o.cover.clone());
        self.show_with(state, reason, outcome, cover, false);
    }

    fn show_with(
        &self,
        state: State,
        reason: &'static str,
        outcome: Option<&Outcome>,
        cover: Option<Cover>,
        looks_again: bool,
    ) {
        if self.stage.running() {
            self.stage.show(Shown {
                state,
                reason,
                language: self.language.clone(),
                outcome: outcome.cloned(),
                cover,
                looks_again,
                opened: None,
                next: "",
                stop: "",
            });
        }
    }

    /// Still looking, and this has opened meanwhile.
    fn show_opened(&self, opened: Option<Rect>) {
        if self.stage.running() {
            self.stage.show(Shown {
                state: State::Looking,
                reason: "",
                language: self.language.clone(),
                outcome: None,
                cover: None,
                opened,
                looks_again: false,
                next: "",
                stop: "",
            });
        }
    }

    /// Another app is in front. `None` when it can't be told.
    fn other_app(&self, front: Option<&WindowInfo>) -> bool {
        front.is_some_and(|w| {
            w.process_id != self.app.process_id || w.process_name != self.app.process_name
        })
    }

    /// The app has been closed: for [`CLOSED`] its windows are gone and nothing is in front.
    /// `front`: the window in front now, when it is not another app's.
    fn app_closed(&self, front: Option<&WindowInfo>) -> bool {
        if let Some(w) = front {
            self.window.set(w.handle);
        }
        let gone = |handle| {
            let read = || self.stage.read(Target::Handle(handle), &recheck_options());
            self.stage.window(handle).is_none() && matches!(read(), Err(SeeError::WindowGone))
        };
        if front.is_some() || !gone(self.window.get()) || !gone(self.app.handle) {
            self.closed_since.set(None);
            return false;
        }
        let now = self.stage.clock();
        let since = self.closed_since.get().unwrap_or(now);
        self.closed_since.set(Some(since));
        now.saturating_sub(since) >= CLOSED
    }

    /// The pointed control: wait until it is pressed (or typed in), or has gone.
    fn wait_for_press(&self, out: &mut Outcome, ahead: &mut Option<Ahead>) -> End {
        let Some(mut pointed) = out.pointed.clone() else {
            return End::Again;
        };
        let typing = takes_text(&pointed.chosen.control_type);
        let twins = pointed.around.twins;
        let mut spot = out.point.unwrap_or_else(|| {
            let (x, y) = pointed.place.rect.center();
            flow::ScreenPoint { x, y }
        });
        let look = |x: i32, y: i32| self.stage.element_at(x, y);
        let first = look(px(spot.x), px(spot.y));
        // The app names the control at its spot, so another name there means it moved.
        // Fields answer with their text, and twins with the same name.
        let mut named = is_it(&first, &pointed.chosen);
        let must_read = |named: bool| typing || twins || !named;
        // Some apps don't tell what is in a field at its spot, only in the whole read.
        let secret = matches!(&first, Ok(Some(e)) if e.node.is_password);
        let mut text = text_at(first);
        let by_read = typing && !secret && text.is_none();
        if by_read {
            text = Some(hash(&pointed.around.value.clone().unwrap_or_default()));
        }
        let mut field = Field::new(text);
        let (mut away, mut missing, mut pressed) = (0, 0, false);
        let mut last = self.stage.clock();
        let mut next_look = last + LOOK_EVERY;
        let mut next_read = last + READ_EVERY;
        let mut checks: Vec<Duration> = Vec::new();
        let mut other_press: Option<(Duration, i32, i32)> = None;
        // Why the pointer is hidden, while the control can't be pointed at.
        let mut lost: Option<&'static str> = None;
        loop {
            let event = self.wait(POLL);
            if !self.stage.running() {
                return End::Quiet;
            }
            let now = self.stage.clock();
            match event {
                // It may never have been done if it isn't there any more.
                Some(Event::Next) if lost.is_some() && !pressed && !field.changed() => {
                    return End::Again;
                }
                Some(Event::Next) => {
                    return End::Done {
                        typed: field.changed(),
                    };
                }
                Some(Event::Press { x, y }) => {
                    last = now;
                    if lost.is_none()
                        && self.hits(&pointed.window, &pointed.place.rect, x, y)
                        && !self.on_something_else(&pointed, named, x, y)
                    {
                        let greyed = out.target.as_ref().is_some_and(|t| !t.enabled)
                            && !matches!(look(x, y), Ok(Some(e)) if e.node.enabled);
                        if greyed {
                            continue; // pressing it did nothing
                        }
                        if !typing {
                            return End::Done { typed: false };
                        }
                        pressed = true;
                    } else if field.changed() && lost.is_none() {
                        // They typed, then went on to something else.
                        return End::Done { typed: true };
                    } else {
                        // A list the browser opened over its page is a window of its own.
                        let apart = pointed.place.web
                            && matches!(look(x, y), Ok(Some(e)) if e.window != pointed.window.handle);
                        other_press = (!apart).then_some((now, x, y));
                        checks = AFTER_OTHER_PRESS.iter().map(|d| now + *d).collect();
                    }
                }
                None => {}
            }
            if now.saturating_sub(last) >= IDLE {
                return End::Stop("idle");
            }
            let check = checks.first().is_some_and(|at| now >= *at);
            if check {
                checks.remove(0);
            }
            let look_now = now >= next_look;
            if !check && !look_now {
                continue;
            }
            if look_now {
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
                if away == 0 && self.app_closed(front.as_ref()) {
                    return End::Stop("closed");
                }
            }
            if away > 0 {
                continue;
            }
            let at = look(px(spot.x), px(spot.y));
            let passing = match &at {
                Ok(Some(e)) => e.node.control_type == "ToolTip",
                _ => true,
            };
            let there = still_there(&pointed, look)
                && (!named || passing || typing || is_it(&at, &pointed.chosen));
            missing = if there { 0 } else { missing + 1 };
            let mut text = if by_read { None } else { text_at(at) };
            let read = field.differs(text) || (must_read(named) && now >= next_read);
            if check || read || missing >= SURE || lost.is_some() {
                next_read = now + READ_EVERY;
                let found = self.find(&pointed);
                if let Found::Moved(rect, window, around) = &found {
                    // The window moved or the page scrolled: follow it, for free.
                    let value = pointed.around.value.take();
                    pointed.around = around.clone();
                    pointed.around.value = value;
                    pointed.place.frame = window.rect;
                    pointed.window = (**window).clone();
                    pointed.chosen.rect = *rect;
                    pointed.place.part = pointed
                        .place
                        .part
                        .and_then(|part| flow::part_of(&pointed.place.rect, &part, rect));
                    pointed.place.rect = *rect;
                }
                let open = match &found {
                    Found::Gone { .. } | Found::Minimized => None,
                    Found::Unknown => continue,
                    _ => match on_top(&pointed.chosen, &pointed.place, std::process::id(), look) {
                        OnTop::Clear(p) => Some(p),
                        _ => None,
                    },
                };
                let trouble = match (&found, open) {
                    (Found::Same(value), Some(_)) if lost.is_none() => {
                        missing = 0;
                        // The app's own word for it: a hint such as "Search" that shows
                        // in an empty field is not something the person typed.
                        if by_read {
                            text = Some(hash(&value.clone().unwrap_or_default()));
                        } else if typing && *value == pointed.around.value && !field.changed() {
                            field = Field::new(text);
                        }
                        None
                    }
                    (_, Some(p)) => {
                        missing = 0;
                        lost = None;
                        spot = p;
                        named = is_it(&look(px(p.x), px(p.y)), &pointed.chosen);
                        out.point = Some(p);
                        out.pointed = Some(pointed.clone());
                        self.show(State::Moved, "", Some(out));
                        continue;
                    }
                    (
                        Found::Gone {
                            scrolled,
                            closed,
                            page,
                        },
                        None,
                    ) => {
                        // Typing or pressing in it closed it: that was the step.
                        if field.changed() || pressed && !scrolled {
                            return End::Done {
                                typed: field.changed(),
                            };
                        }
                        // A press somewhere else took the person on. Without one (a
                        // scroll, another tab), a new question is theirs to ask for.
                        // In a browser only a press in the page counts: not one on its
                        // tabs or its address bar.
                        let recent = other_press.is_some_and(|(at, x, y)| {
                            now - at <= RECENT_PRESS
                                && (!pointed.place.web || page.iter().any(|r| contains(r, x, y)))
                        });
                        if recent && !scrolled {
                            return End::Again;
                        }
                        Some(if *closed { "window_closed" } else { "gone" })
                    }
                    (Found::Minimized, None) => Some("minimized"),
                    _ => Some("covered"),
                };
                if let Some(why) = trouble {
                    let sure = match why {
                        "gone" => true,
                        // The app's next window may be on its way.
                        "window_closed" => self
                            .closed_since
                            .get()
                            .is_none_or(|since| now.saturating_sub(since) >= NO_WINDOW),
                        _ => missing >= SURE,
                    };
                    if lost != trouble && sure {
                        lost = trouble;
                        let by = (why == "covered").then(|| flow::cover_of(self.stage, &pointed));
                        self.show_with(State::Unsure, why, None, by, false);
                    }
                    continue;
                }
            }
            if typing && there {
                if field.look(text, now) {
                    last = now;
                }
                let rested = now.saturating_sub(field.since);
                if field.changed() && rested >= TYPING_REST {
                    return End::Rested;
                }
                let fresh = ahead.as_ref().is_some_and(|a| a.at >= field.since);
                if field.changed() && rested >= READ_IN_REST && !fresh {
                    *ahead = self.stage.front().and_then(|w| {
                        let seen = self.look(w.handle)?.all;
                        self.read_ahead(w.handle, seen, now)
                    });
                }
            }
        }
    }

    /// Something is on top of the control: wait until it is gone. The models chose the
    /// control on another screen if anything else has changed meanwhile: then there is
    /// nothing to point at, as in [`Self::wait_for_next`].
    fn wait_for_clear(&self, out: &mut Outcome, seen: Option<&Vec<u64>>) -> End {
        let Some(p) = out.hidden.clone() else {
            return End::Again;
        };
        let mut pressed = false;
        let mut last = self.stage.clock();
        let mut next_look = last + LOOK_EVERY;
        let mut away = 0;
        loop {
            let event = self.wait(POLL);
            if !self.stage.running() {
                return End::Quiet;
            }
            let now = self.stage.clock();
            match event {
                Some(Event::Next) => return End::Again,
                Some(Event::Press { .. }) => {
                    last = now;
                    pressed = true;
                }
                None => {}
            }
            if now.saturating_sub(last) >= IDLE {
                return End::Stop("idle");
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
            if self.app_closed(front.as_ref()) {
                return End::Stop("closed");
            }
            let look = |x: i32, y: i32| self.stage.element_at(x, y);
            if let OnTop::Clear(at) = on_top(&p.chosen, &p.place, std::process::id(), look) {
                let read = Target::Handle(p.window.handle);
                let unchanged = self
                    .stage
                    .read(read, &recheck_options())
                    .is_ok_and(|now| match p.beside {
                        Some(b) => signature_beside(&now, &b.over) == b.seen,
                        None => signature(&now) == p.seen,
                    });
                let same = unchanged && matches!(self.find(&p), Found::Same(_));
                if same {
                    return End::Clear(at);
                }
                out.reason = "window_changed".into();
                (out.hidden, out.cover) = (None, None);
                if !pressed || seen.is_none() {
                    self.show_with(State::Unsure, "", Some(out), None, seen.is_some());
                }
                return self.wait_for_next(out, seen, pressed);
            }
        }
    }

    /// Nothing to point at: wait until the person says "next", or has pressed something
    /// and the window shows a screen the models haven't seen yet. `seen`: the screens on
    /// which they found nothing; `None` to wait for "next" only. `pressed`: the person has
    /// already pressed something since.
    fn wait_for_next(&self, out: &Outcome, seen: Option<&Vec<u64>>, mut pressed: bool) -> End {
        let mut known = seen.cloned().unwrap_or_default();
        // A minimized window only has to be opened.
        pressed |= minimized(out);
        // The last read of the window, and until when it has to stay like that.
        let mut still: Option<(Look, Duration)> = None;
        if seen.is_some()
            && let Some(look) = self.stage.front().and_then(|w| self.look(w.handle))
        {
            if known.is_empty() && !minimized(out) {
                known.push(look.all);
            }
            still = Some((look, self.stage.clock() + REST));
        }
        let start = self.stage.clock();
        let mut next_look = start + LOOK_EVERY;
        let (mut away, mut last) = (0, start);
        loop {
            let event = self.wait(POLL);
            if !self.stage.running() {
                return End::Quiet;
            }
            let now = self.stage.clock();
            match event {
                // Only a step can be done. Words that say why there is none are not one.
                Some(Event::Next) if out.step_in_words => {
                    return End::Done { typed: false };
                }
                Some(Event::Next) => return End::Again,
                Some(Event::Press { .. }) => {
                    last = now;
                    pressed = true;
                }
                None => {}
            }
            if now.saturating_sub(last) >= IDLE {
                return End::Stop("idle");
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
            if away == 0 && self.app_closed(front.as_ref()) {
                return End::Stop("closed");
            }
            if away > 0 || !pressed || seen.is_none() {
                continue;
            }
            let Some(look) = front.and_then(|w| self.look(w.handle)) else {
                still = None;
                continue;
            };
            still = match still {
                Some((before, until)) if before == look => {
                    if now >= until && !known.contains(&look.all) {
                        return End::Changed;
                    }
                    Some((before, until))
                }
                // They may still be typing, whatever else changes with it (a word count).
                Some((before, until)) if before.other_text(&look) => {
                    Some((look, until.max(now + TYPING_REST)))
                }
                Some((_, until)) => Some((look, until.max(now + REST))),
                None => Some((look, now + REST)),
            };
        }
    }

    /// The press is on the control, wherever its window is now.
    fn hits(&self, window: &WindowInfo, rect: &Rect, x: i32, y: i32) -> bool {
        let inside = |r: &Rect| contains(r, x, y);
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

    /// The press was in the control's place but not on it: on a button inside it, or on
    /// what a scroll has brought there.
    /// `named`: the spot gave the control's own name before.
    fn on_something_else(&self, p: &flow::Pointed, named: bool, x: i32, y: i32) -> bool {
        // On another page the press has already done its work.
        let same_page = |w: &WindowInfo| w.handle == p.window.handle && w.title == p.window.title;
        if !self.stage.front().as_ref().is_some_and(same_page) {
            return false;
        }
        match self.stage.element_at(x, y) {
            Ok(Some(e)) if !same_text(&e.node.name, &p.chosen.name) => {
                // A press on a square closes the grid at once: what is behind it shows.
                let gone = |f| matches!(f, Found::Gone { scrolled, .. } if !scrolled);
                if p.place.part.is_some() && gone(self.find(p)) {
                    return false;
                }
                if has_own_press(&p.chosen, &e.node) {
                    return true;
                }
                // Words inside the control are the control.
                if e.containers.iter().any(|c| same_text(c, &p.chosen.name)) {
                    return false;
                }
                // A new row of the same kind, or another name than this spot had before.
                let own = p.around.own_name && !e.node.name.trim().is_empty();
                let another = e.node.control_type == p.chosen.control_type
                    || named && e.node.control_type != "ToolTip";
                p.around.was_elsewhere(&e.node)
                    || own && another && !matches!(self.find(p), Found::Same(_))
            }
            _ if p.around.twins => match self.find(p) {
                Found::Moved(rect, ..) => !contains(&rect, x, y),
                Found::Gone { scrolled, .. } => scrolled,
                _ => false,
            },
            _ => false,
        }
    }

    /// Looks for the control again in the same window.
    fn find(&self, p: &flow::Pointed) -> Found {
        let after = match self
            .stage
            .read(Target::Handle(p.window.handle), &recheck_options())
        {
            Ok(s) => s,
            Err(SeeError::WindowGone) => return Found::closed(),
            Err(_) => return Found::Unknown,
        };
        let Some(window) = after.window.clone() else {
            return Found::closed();
        };
        let by_place = recheck(&p.window, &p.menus, &p.chosen, &after, None);
        if by_place == Recheck::Changed("minimized") {
            return Found::Minimized;
        }
        if p.around.unanswered(&after) {
            return Found::Unknown;
        }
        let gone = |scrolled| {
            let page =
                |n: &&UiNode| is_browser(&window.process_name) && n.control_type == "Document";
            Found::Gone {
                scrolled,
                closed: false,
                page: after.nodes.iter().filter(page).map(|n| n.rect).collect(),
            }
        };
        let rect = match (
            p.around.find(&p.chosen, &p.window, &window, &after),
            by_place,
        ) {
            (Some(Place::At(rect)), _) | (None, Recheck::Here(rect)) => rect,
            (Some(Place::Gone { scrolled }), _) => return gone(scrolled),
            (None, Recheck::Changed(_)) => return gone(false),
        };
        let chosen = Chosen {
            rect,
            ..p.chosen.clone()
        };
        if rect == p.place.rect && window.rect == p.window.rect {
            Found::Same(value_at(&chosen, &after.nodes))
        } else {
            Found::Moved(
                rect,
                Box::new(window),
                again::Around::new(&chosen, &after.nodes),
            )
        }
    }

    /// The app shows something else than when the models were asked.
    fn changed_since(&self, before: Option<u64>) -> bool {
        let now = self.stage.front().and_then(|w| self.sign(w.handle));
        before.is_some() && now.is_some() && now != before
    }

    fn sign(&self, window: u64) -> Option<u64> {
        self.look(window).map(|l| l.all)
    }

    fn look(&self, window: u64) -> Option<Look> {
        self.look_and_picture(window, false).0
    }

    /// The same, with the window's picture if `picture`.
    fn look_and_picture(&self, window: u64, picture: bool) -> (Option<Look>, Option<Snapshot>) {
        let opts = ReadOptions {
            keep_image: picture,
            ..recheck_options()
        };
        let Ok(s) = self.stage.read(Target::Handle(window), &opts) else {
            return (None, None);
        };
        let look = Look {
            all: signature(&s),
            texts: texts(&s),
            opened: s.window.as_ref().and_then(|w| flow::opened(w, &s.menus)),
        };
        (Some(look), picture.then_some(s))
    }

    /// Reads the window as a question needs it, after a look at `at` that showed `seen`.
    fn read_ahead(&self, window: u64, seen: u64, at: Duration) -> Option<Ahead> {
        let read = self
            .stage
            .read(Target::Handle(window), &ReadOptions::default());
        read.ok().map(|snapshot| Ahead { at, seen, snapshot })
    }

    /// Waits until the app has reacted and two looks in a row are the same, and returns
    /// the window to read (a dialog the step opened is a new one) with its signature.
    /// With no `before` to compare with, it waits `at_least` that long.
    ///
    /// Reading the window for the question takes about as long as the time between two looks,
    /// so it is done between them. An app can tell of its controls before it has drawn them, so
    /// the picture must be the same in the last look too; if not, `read` is `None` and the
    /// window is read afresh. `ahead`:
    /// such a look and read from before, which leaves only the looks to wait for.
    fn settle(
        &self,
        before: Option<u64>,
        at_least: Duration,
        mut ahead: Option<Ahead>,
    ) -> Result<Settled, End> {
        let start = self.stage.clock();
        let mut last: Option<u64> = None;
        let mut looked = start;
        let mut opened: Option<Rect> = None;
        let mut window = self.app.handle;
        let mut away = 0;
        loop {
            // Presses made meanwhile are not steps.
            let until = looked + SETTLE_EVERY;
            loop {
                let left = until.saturating_sub(self.stage.clock());
                let event = self.wait(left);
                if !self.stage.running() {
                    return Err(End::Quiet);
                }
                if event.is_none() && self.stage.clock() >= until {
                    break;
                }
            }
            looked = self.stage.clock();
            let waited = looked.saturating_sub(start);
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
            if self.app_closed(front.as_ref()) {
                return Err(End::Stop("closed"));
            }
            if let Some(w) = front {
                window = w.handle;
            }
            let (look, shown) = self.look_and_picture(window, ahead.is_some());
            if let Some(l) = look.as_ref().filter(|l| l.opened != opened) {
                opened = l.opened;
                self.show_opened(opened);
            }
            let now = look.map(|l| l.all);
            let same = now.is_some() && now == last;
            ahead = ahead.filter(|a| now == Some(a.seen));
            let enough = if before.is_some() {
                SETTLE_SAME
            } else {
                at_least
            };
            let reacted = before.is_some_and(|b| now != Some(b));
            if self.closed_since.get().is_some() {
                last = None;
                continue; // the next window comes, or the app is closed
            }
            if same && (reacted || waited >= enough) || waited >= SETTLE_MAX {
                return Ok(Settled {
                    window,
                    seen: now,
                    read: ahead
                        .map(|a| a.snapshot)
                        .filter(|read| shown.is_some_and(|now| drawn_alike(read, &now))),
                });
            }
            last = now;
            // The next look can be the last one.
            if let Some(seen) = now
                && ahead.is_none()
                && (reacted || waited + SETTLE_EVERY >= enough)
            {
                ahead = self.read_ahead(window, seen, looked);
            }
        }
    }
}

/// The window was minimized, before the question or while the models thought.
fn minimized(out: &Outcome) -> bool {
    matches!(out.reason.as_str(), "window_minimized" | "minimized")
}

/// The two pictures of a window show the same.
fn drawn_alike(a: &Snapshot, b: &Snapshot) -> bool {
    let scale = a.window.as_ref().map_or(1.0, |w| w.scale);
    matches!((&a.image, &b.image), (Some(a), Some(b)) if same_but_cursor(a, b, scale))
}

/// What a window shows, as [`signature`] tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Look {
    all: u64,
    /// Which control has a text, and what the text is, in this window. Hashes only.
    texts: Vec<(u64, u64)>,
    /// The menus open in it, and the window itself when it is a dialog.
    opened: Option<Rect>,
}

impl Look {
    /// A field that is in both has another text.
    fn other_text(&self, then: &Self) -> bool {
        let differs = |(c, t): &(u64, u64)| then.texts.iter().any(|(d, u)| c == d && t != u);
        self.texts.iter().any(differs)
    }
}

/// The texts in the fields of a window, each with which field it is.
fn texts(s: &Snapshot) -> Vec<(u64, u64)> {
    let window = s.window.as_ref().map(|w| w.handle);
    let fields = s.candidates.iter().filter(|c| {
        c.value.is_some() || matches!(c.control_type.as_str(), "Edit" | "ComboBox" | "Spinner")
    });
    let mut same = std::collections::HashMap::new();
    fields
        .map(|c| {
            let nth = same.entry((&c.control_type, &c.name)).or_insert(0u32);
            *nth += 1;
            let which = hash(&(window, &c.control_type, &c.name, *nth));
            (which, hash(&c.value.clone().unwrap_or_default()))
        })
        .collect()
}

/// Where the pointed control is now.
enum Found {
    /// Where it was, with the text in it when it is a field.
    Same(Option<String>),
    Moved(Rect, Box<WindowInfo>, again::Around),
    Gone {
        /// What was around it is still there, further up or down.
        scrolled: bool,
        /// Its whole window is gone.
        closed: bool,
        /// In a browser: where web pages show in its window.
        page: Vec<Rect>,
    },
    /// Its window is minimized.
    Minimized,
    /// It can't be told; try again later.
    Unknown,
}

impl Found {
    /// Its window is gone.
    fn closed() -> Self {
        Self::Gone {
            scrolled: false,
            closed: true,
            page: vec![],
        }
    }
}

fn contains(r: &Rect, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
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
    /// The text before the person typed, once it could be told.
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

    /// Takes a fresh look; true when the text differs from the last look. `None` when it
    /// can't be told.
    fn look(&mut self, text: Option<u64>, at: Duration) -> bool {
        if text.is_none() || text == self.now {
            return false;
        }
        self.now = text;
        if self.first.is_none() {
            self.first = text;
            return false;
        }
        self.since = at;
        true
    }

    /// This look says something else than the last one.
    fn differs(&self, text: Option<u64>) -> bool {
        text.is_some() && text != self.now
    }

    fn changed(&self) -> bool {
        self.now != self.first
    }
}

/// A hash of the text in the field at a spot. `None` when it can't be told: a password,
/// or something else is there. An empty field has no value, which counts as empty text.
fn text_at(at: Result<Option<PointedElement>, SeeError>) -> Option<u64> {
    let node = at.ok()??.node;
    if node.is_password {
        return None;
    }
    match node.control_type.as_str() {
        "Edit" | "ComboBox" | "Spinner" => Some(hash(&node.value.unwrap_or_default())),
        // Some browsers answer with the text inside the field. Dots are a password.
        "Text" if !node.name.chars().all(|c| "\u{2022}\u{25cf}*".contains(c)) => {
            Some(hash(&node.name))
        }
        _ => None,
    }
}

fn hash(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// The app says that this control is at the spot, by name.
fn is_it(at: &Result<Option<PointedElement>, SeeError>, chosen: &Chosen) -> bool {
    matches!(at, Ok(Some(e)) if same_text(&e.node.name, &chosen.name))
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
/// places and states of its controls. Kept in memory only. It goes by the boxes the app
/// told, so learning that they are mirrored does not make it another screen.
pub fn signature(s: &Snapshot) -> u64 {
    hash_of(s, s.as_told.as_ref().unwrap_or(&s.candidates), None)
}

/// The same without the controls that lie inside `over`.
pub fn signature_beside(s: &Snapshot, over: &Rect) -> u64 {
    hash_of(s, &s.candidates, Some(over))
}

fn hash_of(s: &Snapshot, all: &[Candidate], without: Option<&Rect>) -> u64 {
    let mut h = DefaultHasher::new();
    s.window.as_ref().map(|w| w.handle).hash(&mut h);
    let shows = |r: &Rect| without.is_none_or(|w| r.fraction_inside(w) < 1.0);
    for c in all.iter().filter(|c| shows(&c.rect)) {
        c.control_type.hash(&mut h);
        c.name.hash(&mut h);
        c.enabled.hash(&mut h);
        c.value.hash(&mut h);
        (c.rect.left, c.rect.top, c.rect.right, c.rect.bottom).hash(&mut h);
    }
    h.finish()
}
