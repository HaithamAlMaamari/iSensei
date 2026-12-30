//! The question-to-pointer loop, as plain Rust over two small traits so it can be
//! tested anywhere with a fake window and recorded brain replies.
//!
//! read the window → (privacy gate runs inside `see`) → ask the brain →
//! re-check the chosen control → point, or say plainly why not.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::again::Around;
use super::guide::{signature, signature_beside};
use super::on_top::{OnTop, Place, on_top};
use super::recheck::{Chosen, Recheck, recheck};
use crate::see::ReadOptions;
use crate::see::platform::{PointedElement, SeeError, Target, WalkLimits};
use crate::see::types::{Image, Rect, Snapshot, Status, WindowInfo};
use crate::sidecar::SidecarError;

/// Reads app windows. The real one wraps `see`; tests use a fake.
pub trait Eyes {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError>;
    /// Handle of the app window in front now (iSensei's own windows skipped), if known.
    fn foreground(&self) -> Option<u64>;
    /// The control at this screen point, in whatever window is on top there.
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        let _ = (x, y);
        Err(SeeError::NotSupported)
    }
    /// This top-level window, to say what is on top of a control.
    fn window(&self, handle: u64) -> Option<WindowInfo> {
        let _ = handle;
        None
    }
}

/// Asks the sidecar's `point.ask`. The real one wraps the sidecar; tests replay.
pub trait Brain {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError>;
}

/// Where the loop is, for the question box's "working" line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Reading,
    Thinking,
    Checking,
}

/// How the loop ended. Mirrored in `src/windows/question/outcome.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Point at `point`, with the explanation.
    Point,
    /// The brain answered but there is nothing on screen to point at.
    Answer,
    /// The models did not agree: say so, do not point.
    NotSure,
    /// The window cannot or may not be read.
    CannotSee,
    /// The window changed while the models were thinking.
    Changed,
    /// Something failed (keys, network, sidecar). `reason` says what.
    Error,
    /// The user cancelled or asked again; show nothing.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    pub name: String,
    pub control_type: String,
    pub enabled: bool,
}

/// Which lesson an answer came from, and which of its steps (1-based).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonView {
    /// Which lesson, for the next question of a guide. The UI doesn't need it.
    #[serde(default, skip_serializing)]
    pub id: String,
    pub title: String,
    pub step: u32,
    pub steps: u32,
}

/// Which of the team's how-to pages an answer came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocView {
    pub title: String,
    #[serde(default)]
    pub section: String,
    /// The page's file, for the next question of a guide. The UI doesn't need it.
    #[serde(default, skip_serializing)]
    pub file: String,
}

/// Physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ScreenPoint {
    pub x: f64,
    pub y: f64,
}

/// What the question box and the overlay need to show. Never holds pixels.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub kind: Kind,
    /// Machine code for the wording: the brain's `reason`, `window_<status>`,
    /// a recheck code, or an error code (`no_key`, `auth`, `timeout`, `sidecar`, ...).
    pub reason: String,
    /// Language of the question (`ar`/`en`), when the brain told us.
    pub language: Option<String>,
    /// The model's words, already in the question's language, or empty.
    pub explanation: String,
    /// `delete`, `send`, `pay`.
    pub risk: Vec<String>,
    pub best_guess: bool,
    /// Found by raw vision, not by a numbered mark.
    pub less_sure: bool,
    /// Only one model checked it (the second failed or has no key).
    pub one_model_only: bool,
    /// A configured model has no key stored.
    pub key_missing: bool,
    /// Voice is on but nothing on this computer can read the answer's language
    /// aloud (set once per run, so the user is told once).
    pub voice_missing: bool,
    pub target: Option<TargetView>,
    pub point: Option<ScreenPoint>,
    /// Names of the controls the models were split between.
    pub alternatives: Vec<String>,
    /// The recorded lesson this answer came from, if any.
    pub lesson: Option<LessonView>,
    /// The how-to page this answer came from, if any.
    pub doc: Option<DocView>,
    /// Where the time went, for tuning. Never holds content.
    pub timings: AskTimings,
    /// In a guide: both models say the task is finished.
    pub done: bool,
    /// In a guide: both models say the person wants something done, not just to get to a
    /// place.
    #[serde(skip)]
    pub is_task: bool,
    /// In a guide: the explanation is a step to do, with nothing to point at. Otherwise
    /// it only says why no step was found.
    pub step_in_words: bool,
    /// A step-by-step guide goes on from this answer.
    pub guiding: bool,
    /// What `point` is on, to check it again and to follow it in a guide.
    #[serde(skip)]
    pub pointed: Option<Pointed>,
    /// What is on top of the control, when that is why it isn't pointed at.
    pub cover: Option<Cover>,
    /// That control, to point at once nothing is on top of it.
    #[serde(skip)]
    pub hidden: Option<Pointed>,
}

/// What is on top of a control. Shown on this screen only: never spoken, sent or kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Cover {
    /// The window's title when it is the same app's, else only the name of its app: a
    /// title can say what the person is reading there. Empty when it can't be told.
    pub name: String,
    /// It is one of iSensei's own windows.
    pub ours: bool,
}

/// What an app's window showed around another window that lay over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beside {
    pub over: Rect,
    /// [`super::guide::signature_beside`] of the app's window.
    pub seen: u64,
}

/// The control the pointer is on, as last checked. Never leaves the core.
#[derive(Debug, Clone, PartialEq)]
pub struct Pointed {
    pub chosen: Chosen,
    pub place: Place,
    /// Its window when it was last checked, and the menus open over it.
    pub window: WindowInfo,
    pub menus: Vec<Rect>,
    /// The controls around it, to find it again after a scroll.
    pub around: Around,
    /// [`super::guide::signature`] of that window, to tell when it changes.
    pub seen: u64,
    /// The same without what lies under the window on top of the control, whose own
    /// buttons can be listed with the app's. Set when it is known.
    pub beside: Option<Beside>,
    /// One of iSensei's own windows hid the control from the check, so look again once
    /// the question box is hidden, before pointing.
    pub behind_us: bool,
}

impl Pointed {
    /// What the words must leave in view: the grid a square is in, else [`opened`].
    pub fn keep_clear(&self) -> Option<Rect> {
        if self.place.part.is_some() {
            return Some(self.place.rect);
        }
        let menus = if self.place.in_menu {
            &self.menus[..]
        } else {
            &[]
        };
        opened(&self.window, menus)
    }
}

/// The open menus and the window itself when it is a dialog, as one box.
pub fn opened(window: &WindowInfo, menus: &[Rect]) -> Option<Rect> {
    let dialog = window.is_dialog().then_some(window.rect);
    menus
        .iter()
        .copied()
        .chain(dialog)
        .reduce(|a, b| a.union(&b))
}

/// Milliseconds per step of one question.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskTimings {
    /// Waiting for the window read after Enter (near 0 when it was read while typing).
    pub read: u64,
    /// The read was done in the background while the user typed.
    pub prefetched: bool,
    /// The whole `point.ask` call, sidecar included.
    pub brain: u64,
    /// Model time as the sidecar counts it (slowest role per round, rounds added).
    pub models: u64,
    /// Model rounds: 1 when both agree at once, more for zoom or grounding.
    pub rounds: u32,
    pub recheck: u64,
    pub total: u64,
}

impl Outcome {
    pub fn new(kind: Kind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
            language: None,
            explanation: String::new(),
            risk: Vec::new(),
            best_guess: true,
            less_sure: false,
            one_model_only: false,
            key_missing: false,
            voice_missing: false,
            target: None,
            point: None,
            alternatives: Vec::new(),
            lesson: None,
            doc: None,
            timings: AskTimings::default(),
            done: false,
            is_task: false,
            step_in_words: false,
            guiding: false,
            pointed: None,
            cover: None,
            hidden: None,
        }
    }
}

impl Outcome {
    /// Something else would take the press: say so instead of pointing.
    pub fn cover(&mut self, by: Cover) {
        self.kind = Kind::Changed;
        self.reason = "covered".into();
        self.point = None;
        self.hidden = self.pointed.take();
        self.cover = Some(by);
    }

    /// Nothing is on top of the control any more: point at it after all.
    pub fn uncover(&mut self, at: ScreenPoint) {
        self.kind = Kind::Point;
        self.reason.clear();
        self.point = Some(at);
        self.pointed = self.hidden.take();
        self.cover = None;
    }
}

/// One question.
#[derive(Debug, Clone)]
pub struct Question {
    pub text: String,
    /// The app window that was in front when the question box opened.
    pub target: Target,
    /// That window, already read while the user typed. Used instead of a new read.
    pub prefetched: Option<Snapshot>,
    /// The steps done so far, when this is a later question of a step-by-step guide.
    pub guide: Option<Value>,
    /// The person asked to be guided, also at the first question. Lets the sidecar get
    /// ready for the next step; the models aren't told.
    pub guiding: bool,
}

/// Longest question the sidecar accepts.
pub const MAX_QUESTION_CHARS: usize = 2000;
/// Caps that match the sidecar's request limits.
const MAX_CANDIDATES: usize = 600;
const MAX_CONTROLS: usize = 2000;

/// Light read for the recheck: tree only, short budget, no OCR, no image.
pub fn recheck_options() -> ReadOptions {
    ReadOptions {
        walk: WalkLimits {
            budget_ms: 1500,
            ..WalkLimits::default()
        },
        skip_ocr: true,
        keep_image: false,
        ..ReadOptions::default()
    }
}

/// The same with the window's picture, for a window that is still being watched.
pub fn watch_options() -> ReadOptions {
    ReadOptions {
        keep_image: true,
        ..recheck_options()
    }
}

/// Runs the loop once. `progress` is told each phase as it starts.
pub fn run(
    eyes: &dyn Eyes,
    brain: &dyn Brain,
    q: &Question,
    progress: &mut dyn FnMut(Phase),
) -> Outcome {
    let start = Instant::now();
    let mut t = AskTimings::default();
    let mut out = run_timed(eyes, brain, q, progress, &mut t);
    t.total = ms(start);
    out.timings = t;
    out
}

fn ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn run_timed(
    eyes: &dyn Eyes,
    brain: &dyn Brain,
    q: &Question,
    progress: &mut dyn FnMut(Phase),
    t: &mut AskTimings,
) -> Outcome {
    // 1. Read the window. The privacy gate runs inside `see`, so what comes back
    //    is already masked (or refused with a status), before any model sees it.
    //    Usually it was already read while the user typed.
    progress(Phase::Reading);
    let step = Instant::now();
    t.prefetched = q.prefetched.is_some();
    let read = match q.prefetched.clone() {
        Some(s) => Ok(s),
        None => eyes.read(q.target, &ReadOptions::default()),
    };
    t.read = ms(step);
    let snap = match read {
        Ok(s) => s,
        Err(SeeError::NotSupported) => return Outcome::new(Kind::Error, "not_supported"),
        Err(SeeError::WindowGone) => return Outcome::new(Kind::CannotSee, "window_gone"),
        Err(SeeError::Os(_)) => return Outcome::new(Kind::CannotSee, "read_failed"),
    };
    let Some(window) = snap.window.clone() else {
        return Outcome::new(Kind::CannotSee, status_reason(snap.status));
    };
    if !snap.status.can_point() {
        return Outcome::new(Kind::CannotSee, status_reason(snap.status));
    }
    if snap.candidates.is_empty() && snap.image.is_none() {
        return Outcome::new(Kind::CannotSee, "window_unreadable");
    }

    // 2. Ask the brain (two models must agree; see sidecar `point`).
    progress(Phase::Thinking);
    let step = Instant::now();
    let reply = brain.point_ask(request(q, &snap));
    t.brain = ms(step);
    let reply = match reply {
        Ok(v) => v,
        Err(e) => return Outcome::new(Kind::Error, error_code(&e)),
    };
    let Ok(d) = serde_json::from_value::<Decision>(reply) else {
        return Outcome::new(Kind::Error, "bad_response");
    };
    let mut out = d.outcome_base();
    t.models = d.latency_ms;
    t.rounds = u32::try_from(d.rounds.len()).unwrap_or(u32::MAX);

    match d.action.as_str() {
        "point" => {}
        "none" => {
            out.kind = Kind::Answer;
            return out;
        }
        "not_sure" => {
            out.kind = Kind::NotSure;
            out.alternatives = d.alternative_names();
            return out;
        }
        "cannot_see" => {
            out.kind = Kind::CannotSee;
            return out;
        }
        _ => {
            out.kind = Kind::Error;
            out.reason = brain_error_code(&d.reason);
            return out;
        }
    }
    let Some(picked) = d.target.as_ref() else {
        out.kind = Kind::Error;
        out.reason = "bad_response".into();
        return out;
    };

    // 3. Is it still there? Re-read the same window and look for the control again.
    progress(Phase::Checking);
    let step = Instant::now();
    let chosen = snap
        .candidates
        .iter()
        .find(|c| picked.id > 0 && c.id == picked.id)
        .map(Chosen::from_candidate)
        .unwrap_or_else(|| Chosen {
            name: picked.name.clone(),
            control_type: picked.control_type.clone(),
            rect: picked.rect,
            source: None,
        });
    let after = match eyes.read(Target::Handle(window.handle), &recheck_options()) {
        Ok(s) => s,
        Err(_) => {
            out.kind = Kind::Changed;
            out.reason = "window_gone".into();
            return out;
        }
    };
    let mut verdict = recheck(&window, &snap.menus, &chosen, &after, eyes.foreground());
    if let (Recheck::Here(rect), Some(now)) = (&verdict, &after.window)
        && !Around::new(&chosen, &snap.nodes).is_still_at(rect, &chosen, &window, now, &after)
    {
        // Same type and place, but a scroll brought something else there.
        verdict = Recheck::Changed("control_gone");
    }
    match verdict {
        Recheck::Here(rect) => {
            let mut place =
                Place::new(rect, after.window.as_ref().unwrap_or(&window), &after.menus);
            place.part = part_of(&chosen.rect, &picked.rect, &rect);
            let look = |x, y| eyes.element_at(x, y);
            let found = on_top(&chosen, &place, std::process::id(), look);
            // Where it is now: the window may have moved since the first read.
            let chosen = Chosen { rect, ..chosen };
            let beside = matches!(found, OnTop::Covered)
                .then(|| window_over(eyes, &place))
                .flatten()
                .map(|w| Beside {
                    over: w.rect,
                    seen: signature_beside(&after, &w.rect),
                });
            let pointed = Pointed {
                beside,
                around: Around::new(&chosen, &after.nodes),
                chosen,
                place,
                seen: signature(&after),
                window: after.window.unwrap_or(window),
                menus: after.menus,
                behind_us: matches!(found, OnTop::BehindUs(_)),
            };
            match found {
                OnTop::Clear(p) | OnTop::BehindUs(p) => {
                    out.kind = Kind::Point;
                    out.point = Some(p);
                    out.pointed = Some(pointed);
                }
                OnTop::Covered => {
                    let by = cover_of(eyes, &pointed);
                    out.pointed = Some(pointed);
                    out.cover(by);
                }
            }
        }
        Recheck::Changed(code) => {
            out.kind = Kind::Changed;
            out.reason = code.into();
        }
    }
    t.recheck = ms(step);
    out
}

/// The window that lies over a control, when it isn't the control's own.
fn window_over(eyes: &dyn Eyes, place: &Place) -> Option<WindowInfo> {
    let (x, y) = place.part.unwrap_or(place.rect).center();
    let at = eyes.element_at(x.round() as i32, y.round() as i32).ok()??;
    (at.window != place.window)
        .then(|| eyes.window(at.window))
        .flatten()
}

/// What is on top of a control that can't be pointed at.
pub fn cover_of(eyes: &dyn Eyes, p: &Pointed) -> Cover {
    let (x, y) = p.place.part.unwrap_or(p.place.rect).center();
    let Ok(Some(at)) = eyes.element_at(x.round() as i32, y.round() as i32) else {
        return Cover::default();
    };
    if at.process_id == std::process::id() {
        return Cover {
            name: String::new(),
            ours: true,
        };
    }
    if at.window == p.place.window {
        return Cover::default(); // a pop-up inside the page or the window
    }
    let name = match eyes.window(at.window) {
        Some(w) if w.process_id == p.window.process_id => w.title.trim().to_owned(),
        Some(w) => w.app_label(),
        None => String::new(),
    };
    Cover { name, ours: false }
}

/// The brain can choose a part of a control, such as one square of a size grid. Where that
/// part is now that the control is at `now`.
pub(super) fn part_of(control: &Rect, picked: &Rect, now: &Rect) -> Option<Rect> {
    if picked == control || picked.is_empty() || picked.fraction_inside(control) < 1.0 {
        return None;
    }
    let (dx, dy) = (now.left - control.left, now.top - control.top);
    Some(Rect::new(
        picked.left + dx,
        picked.top + dy,
        picked.right + dx,
        picked.bottom + dy,
    ))
}

fn status_reason(s: Status) -> String {
    let name = serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".into());
    format!("window_{name}")
}

/// The `point.ask` request. The image goes over the sidecar's stdio pipe only.
pub fn request(q: &Question, snap: &Snapshot) -> Value {
    let text: String = q.text.trim().chars().take(MAX_QUESTION_CHARS).collect();
    let window = snap.window.as_ref();
    // The area the image shows, so open menus past the window's edge are in it.
    let view = snap.view();
    let candidates: Vec<_> = snap.candidates.iter().take(MAX_CANDIDATES).collect();
    let mut snapshot = json!({
        "status": snap.status,
        "window": {
            "rect": view,
            "rtl_layout": window.is_some_and(|w| w.rtl_layout),
            // Picks the app's recorded lessons. A program name, never a title.
            "process": window.map(|w| w.process_name.as_str()).unwrap_or_default(),
            // Tells apart apps that share a process (Calc and Writer). Fixed names only,
            // never a document name or other title text.
            "app": window.map(WindowInfo::app_label).unwrap_or_default(),
            "module": window.map(WindowInfo::app_module).unwrap_or_default(),
        },
        "candidates": candidates,
        "controls": controls(snap, &view),
    });
    if let Some(img) = snap.image.as_ref() {
        snapshot["image"] = image_json(img);
    }
    let mut request = json!({ "question": text, "snapshot": snapshot });
    if let Some(guide) = &q.guide {
        request["guide"] = guide.clone();
    }
    if q.guiding {
        request["guiding"] = json!(true);
    }
    request
}

/// Everything the grounder's raw point may land on: accessibility elements and OCR lines.
fn controls(snap: &Snapshot, view: &Rect) -> Vec<Value> {
    let tree = snap
        .nodes
        .iter()
        .skip(1)
        .filter(|n| !n.offscreen && !n.is_password)
        .map(|n| (n.name.as_str(), n.control_type.as_str(), n.rect));
    let text = snap
        .ocr_lines
        .iter()
        .map(|l| (l.text.as_str(), "Text", l.rect));
    tree.chain(text)
        .filter_map(|(name, control_type, r)| {
            let r = r.intersection(view);
            (!r.is_empty()).then(|| json!({"name": name, "control_type": control_type, "rect": r}))
        })
        .take(MAX_CONTROLS)
        .collect()
}

pub(crate) fn image_json(img: &Image) -> Value {
    use base64::Engine as _;
    json!({
        "width": img.width,
        "height": img.height,
        "bgra": base64::engine::general_purpose::STANDARD.encode(&img.bgra),
    })
}

/// Error code for the UI from a failed sidecar call.
pub fn error_code(e: &SidecarError) -> String {
    match e {
        SidecarError::Timeout => "timeout".into(),
        SidecarError::NotStarted { .. } | SidecarError::Disconnected | SidecarError::Io { .. } => {
            "sidecar".into()
        }
        SidecarError::Rpc { code, data, .. } => data
            .as_ref()
            .and_then(|d| d.get("code"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if *code == -32602 {
                    "bad_request".into()
                } else {
                    "failed".into()
                }
            }),
    }
}

/// `picker_no_key` → `no_key`; `no_picker` → `config`.
fn brain_error_code(reason: &str) -> String {
    if reason == "no_picker" {
        return "config".into();
    }
    reason.strip_prefix("picker_").unwrap_or(reason).to_owned()
}

// ----------------------------------------------------------------- reply

#[derive(Debug, Deserialize)]
struct Decision {
    action: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    target: Option<DecisionTarget>,
    #[serde(default)]
    explanation: String,
    #[serde(default)]
    risk: Risk,
    #[serde(default)]
    alternatives: Vec<Value>,
    #[serde(default)]
    less_sure: bool,
    #[serde(default = "yes")]
    best_guess: bool,
    #[serde(default)]
    rounds: Vec<RoundJson>,
    #[serde(default)]
    lesson: Option<LessonView>,
    #[serde(default)]
    doc: Option<DocView>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    is_task: bool,
    #[serde(default)]
    step_in_words: bool,
    #[serde(default)]
    latency_ms: u64,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct DecisionTarget {
    id: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    control_type: String,
    rect: Rect,
    #[serde(default = "yes")]
    enabled: bool,
}

#[derive(Debug, Default, Deserialize)]
struct Risk {
    #[serde(default)]
    kinds: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RoundJson {
    #[serde(default)]
    picks: Vec<PickJson>,
}

#[derive(Debug, Deserialize)]
struct PickJson {
    #[serde(default)]
    role: String,
    #[serde(default)]
    error: Option<String>,
}

/// The optional raw-vision role. The picker and checker must both answer before
/// iSensei points, but the grounder's key may be left out, so its missing key
/// never shows the "no API key" note.
const OPTIONAL_ROLE: &str = "grounder";

impl Decision {
    fn outcome_base(&self) -> Outcome {
        let mut o = Outcome::new(Kind::Error, self.reason.clone());
        o.language = self.language.clone();
        o.explanation = self.explanation.trim().to_owned();
        o.risk = self.risk.kinds.clone();
        o.best_guess = self.best_guess;
        o.less_sure = self.less_sure;
        o.one_model_only =
            self.reason.starts_with("checker_failed") || self.reason.starts_with("single_");
        o.key_missing = self
            .rounds
            .iter()
            .flat_map(|r| &r.picks)
            .any(|p| p.error.as_deref() == Some("no_key") && p.role != OPTIONAL_ROLE);
        o.lesson = self.lesson.clone();
        o.doc = self.doc.clone();
        o.done = self.done;
        o.is_task = self.is_task;
        o.step_in_words = self.step_in_words && !o.explanation.is_empty();
        o.target = self.target.as_ref().map(|t| TargetView {
            name: t.name.clone(),
            control_type: t.control_type.clone(),
            enabled: t.enabled,
        });
        o
    }

    fn alternative_names(&self) -> Vec<String> {
        self.alternatives
            .iter()
            .filter_map(|a| a.get("name").and_then(Value::as_str))
            .filter(|n| !n.trim().is_empty())
            .map(str::to_owned)
            .take(3)
            .collect()
    }
}
