//! The loop end to end with a fake window and recorded `point.ask` replies.
//!
//! `fixtures/request.json` is what this core sends for the fake window, and each
//! scenario in `fixtures/scenarios.json` holds recorded model replies plus the exact
//! decision the sidecar makes from them. The sidecar's `tests/test_wp5_contract.py`
//! checks the same files from its side, so the two halves cannot drift apart.

use std::cell::RefCell;
use std::collections::VecDeque;

use serde_json::{Value, json};

use super::flow::{self, Brain, Eyes, Kind, Outcome, Phase, Question};
use crate::see::ReadOptions;
use crate::see::ocr::RawLine;
use crate::see::platform::{Captured, PointedElement, SeeError, Target, WalkLimits, WindowReader};
use crate::see::read_window;
use crate::see::types::{Image, Rect, Snapshot, Status, UiNode, WindowInfo};
use crate::sidecar::SidecarError;

const REQUEST: &str = include_str!("fixtures/request.json");
const SCENARIOS: &str = include_str!("fixtures/scenarios.json");

// ------------------------------------------------------------- fake window

#[derive(Clone)]
pub(super) struct FakeOs {
    pub(super) window: Option<WindowInfo>,
    pub(super) nodes: Vec<UiNode>,
}

pub(super) fn window() -> WindowInfo {
    WindowInfo {
        handle: 7,
        process_id: 1,
        process_name: "scalc.exe".into(),
        title: "Untitled 1 - LibreOffice Calc".into(),
        class_name: "SALFRAME".into(),
        owner_title: String::new(),
        owner_rect: None,
        rect: Rect::from_xywh(100, 100, 96, 48),
        scale: 1.0,
        rtl_layout: false,
        minimized: false,
        elevated_above_us: Some(false),
    }
}

pub(super) fn node(t: &str, n: &str, r: Rect, depth: u32) -> UiNode {
    UiNode {
        control_type: t.into(),
        name: n.into(),
        rect: r,
        enabled: true,
        keyboard_focusable: t != "Window",
        depth,
        parent: (depth > 0).then_some(0),
        ..Default::default()
    }
}

pub(super) fn nodes() -> Vec<UiNode> {
    vec![
        node("Window", "Calc", Rect::from_xywh(100, 100, 96, 48), 0),
        node("Button", "Sum", Rect::from_xywh(104, 104, 16, 16), 1),
        node("Button", "Bold", Rect::from_xywh(124, 104, 16, 16), 1),
        node(
            "ComboBox",
            "Font Name",
            Rect::from_xywh(144, 104, 40, 16),
            1,
        ),
    ]
}

fn image() -> Image {
    // Light grey with a darker band, so the capture is not "blank". No real screenshot.
    let mut img = Image {
        width: 96,
        height: 48,
        bgra: [240u8, 240, 240, 255].repeat(96 * 48),
    };
    for px in 0..96 * 8 {
        img.bgra[px * 4..px * 4 + 3].copy_from_slice(&[200, 200, 200]);
    }
    img
}

impl WindowReader for FakeOs {
    fn platform(&self) -> &'static str {
        "fake"
    }
    fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
        Ok(self.window.clone())
    }
    fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
        Ok(Captured {
            image: image(),
            from_screen: false,
        })
    }
    fn accessibility_tree(
        &self,
        _w: &WindowInfo,
        _l: &WalkLimits,
    ) -> Result<Vec<UiNode>, SeeError> {
        Ok(self.nodes.clone())
    }
    fn ocr_languages(&self) -> Vec<String> {
        Vec::new()
    }
    fn ocr_max_dimension(&self) -> u32 {
        10_000
    }
    fn ocr(&self, _i: &Image, _l: &str) -> Result<Vec<RawLine>, SeeError> {
        Ok(Vec::new())
    }
}

/// First read sees `first`; the recheck sees `then` (the window a few seconds later).
struct FakeEyes {
    reads: RefCell<VecDeque<FakeOs>>,
    foreground: Option<u64>,
    /// What is on top at any spot; `None` when the OS can't say.
    on_top: Option<PointedElement>,
}

impl FakeEyes {
    fn new(first: FakeOs, then: FakeOs) -> Self {
        Self {
            reads: RefCell::new(VecDeque::from([first, then])),
            foreground: Some(7),
            on_top: None,
        }
    }
    fn same() -> Self {
        let os = FakeOs {
            window: Some(window()),
            nodes: nodes(),
        };
        Self::new(os.clone(), os)
    }
}

impl Eyes for FakeEyes {
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        let os = self
            .reads
            .borrow_mut()
            .pop_front()
            .expect("unexpected read");
        read_window(&os, target, opts)
    }
    fn foreground(&self) -> Option<u64> {
        self.foreground
    }
    fn element_at(&self, _x: i32, _y: i32) -> Result<Option<PointedElement>, SeeError> {
        self.on_top.clone().map(Some).ok_or(SeeError::NotSupported)
    }
}

struct Replay {
    reply: Result<Value, SidecarError>,
    seen: RefCell<Option<Value>>,
}

impl Replay {
    fn ok(v: Value) -> Self {
        Self {
            reply: Ok(v),
            seen: RefCell::new(None),
        }
    }
    fn err(e: SidecarError) -> Self {
        Self {
            reply: Err(e),
            seen: RefCell::new(None),
        }
    }
}

impl Brain for Replay {
    fn point_ask(&self, params: Value) -> Result<Value, SidecarError> {
        *self.seen.borrow_mut() = Some(params);
        self.reply.clone()
    }
}

fn question(text: &str) -> Question {
    Question {
        text: text.into(),
        target: Target::Handle(7),
        prefetched: None,
        guide: None,
        guiding: false,
    }
}

fn run(eyes: &FakeEyes, brain: &Replay, text: &str) -> (Outcome, Vec<Phase>) {
    let mut phases = Vec::new();
    let out = flow::run(eyes, brain, &question(text), &mut |p| phases.push(p));
    (out, phases)
}

fn scenario(name: &str) -> Value {
    let all: Value = serde_json::from_str(SCENARIOS).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no scenario {name}"))
        .clone()
}

// ------------------------------------------------------------- the contract

#[test]
fn request_matches_the_shared_fixture() {
    let eyes = FakeEyes::same();
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    run(&eyes, &brain, "How do I make text bold?");
    let sent = brain.seen.borrow().clone().unwrap();
    let mut fixture: Value = serde_json::from_str(REQUEST).unwrap();
    fixture["question"] = json!("How do I make text bold?");
    assert_eq!(
        sent,
        fixture,
        "request changed; if on purpose, update fixtures/request.json to:\n{}",
        serde_json::to_string_pretty(&sent).unwrap()
    );
}

#[test]
fn every_recorded_scenario_gives_its_expected_outcome() {
    let all: Value = serde_json::from_str(SCENARIOS).unwrap();
    for s in all.as_array().unwrap() {
        let eyes = FakeEyes::same();
        let brain = Replay::ok(s["decision"].clone());
        let (out, _) = run(&eyes, &brain, s["question"].as_str().unwrap());
        let want = &s["expect"];
        let kind = serde_json::to_value(out.kind).unwrap();
        assert_eq!(kind, want["kind"], "{}: {out:?}", s["name"]);
        assert_eq!(out.reason, want["reason"], "{}", s["name"]);
        if let Some(lang) = want.get("language") {
            assert_eq!(json!(out.language), *lang, "{}", s["name"]);
        }
    }
}

// ------------------------------------------------------------- outcomes

#[test]
fn agreed_point_flies_to_the_control_centre_with_its_words() {
    let eyes = FakeEyes::same();
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let (out, phases) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(
        phases,
        vec![Phase::Reading, Phase::Thinking, Phase::Checking]
    );
    assert_eq!(out.kind, Kind::Point);
    // Bold is (124, 104, 16, 16): centre (132, 112).
    let p = out.point.unwrap();
    assert_eq!((p.x, p.y), (132.0, 112.0));
    assert!(!out.explanation.is_empty());
    assert!(out.best_guess);
    assert_eq!(out.language.as_deref(), Some("en"));
}

#[test]
fn answer_from_company_docs_names_the_page() {
    let eyes = FakeEyes::same();
    let mut decision = scenario("point_en")["decision"].clone();
    decision["reason"] = json!("docs_agreed");
    decision["best_guess"] = json!(false);
    decision["source"] = json!("docs");
    decision["doc"] =
        json!({"title": "Calc how-to", "section": "Make text bold", "file": "calc.md"});
    let brain = Replay::ok(decision);
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::Point);
    assert!(!out.best_guess);
    let doc = out.doc.expect("doc");
    assert_eq!(doc.title, "Calc how-to");
    assert_eq!(doc.section, "Make text bold");
    let shown = serde_json::to_value(&doc).unwrap();
    assert_eq!(
        shown,
        json!({"title": "Calc how-to", "section": "Make text bold"})
    );
}

#[test]
fn arabic_question_keeps_arabic_words() {
    let eyes = FakeEyes::same();
    let s = scenario("point_ar");
    let brain = Replay::ok(s["decision"].clone());
    let (out, _) = run(&eyes, &brain, s["question"].as_str().unwrap());
    assert_eq!(out.kind, Kind::Point);
    assert_eq!(out.language.as_deref(), Some("ar"));
    assert!(
        out.explanation
            .chars()
            .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
    );
}

#[test]
fn risky_step_carries_its_warning() {
    let eyes = FakeEyes::same();
    let s = scenario("point_risky");
    let brain = Replay::ok(s["decision"].clone());
    let (out, _) = run(&eyes, &brain, s["question"].as_str().unwrap());
    assert_eq!(out.kind, Kind::Point);
    assert_eq!(out.risk, vec!["delete".to_string()]);
}

#[test]
fn disagreement_is_not_sure_and_names_the_choices() {
    let eyes = FakeEyes::same();
    let brain = Replay::ok(scenario("not_sure")["decision"].clone());
    let (out, phases) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::NotSure);
    assert!(out.point.is_none());
    assert!(!out.alternatives.is_empty());
    assert!(!phases.contains(&Phase::Checking));
}

#[test]
fn missing_picker_key_is_its_own_error() {
    let eyes = FakeEyes::same();
    let brain = Replay::ok(scenario("no_key")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::Error);
    assert_eq!(out.reason, "no_key");
}

#[test]
fn missing_optional_grounder_key_is_not_a_missing_key() {
    // Only the picker and checker are required; the grounder's key is optional.
    let mut decision = scenario("checker_no_key")["decision"].clone();
    for pick in decision["rounds"][0]["picks"].as_array_mut().unwrap() {
        if pick["error"] == "no_key" {
            pick["role"] = "grounder".into();
        }
    }
    let eyes = FakeEyes::same();
    let brain = Replay::ok(decision);
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert!(!out.key_missing);
}

#[test]
fn missing_checker_key_never_points_on_one_model() {
    // Two models must agree before it points: no checker answer means not sure.
    let eyes = FakeEyes::same();
    let brain = Replay::ok(scenario("checker_no_key")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::NotSure);
    assert_eq!(out.reason, "checker_failed");
    assert!(out.key_missing);
    assert!(out.target.is_none());
}

#[test]
fn sidecar_failures_map_to_plain_codes() {
    for (err, code) in [
        (SidecarError::Timeout, "timeout"),
        (SidecarError::Disconnected, "sidecar"),
        (
            SidecarError::NotStarted {
                message: "no python".into(),
            },
            "sidecar",
        ),
        (
            SidecarError::Rpc {
                code: -32000,
                message: "x".into(),
                data: Some(json!({"code": "local_only"})),
            },
            "local_only",
        ),
        (
            SidecarError::Rpc {
                code: -32602,
                message: "x".into(),
                data: None,
            },
            "bad_request",
        ),
    ] {
        let eyes = FakeEyes::same();
        let (out, _) = run(&eyes, &Replay::err(err), "Where is Bold?");
        assert_eq!(out.kind, Kind::Error);
        assert_eq!(out.reason, code);
    }
}

#[test]
fn garbled_reply_never_points() {
    let eyes = FakeEyes::same();
    let (out, _) = run(&eyes, &Replay::ok(json!({"what": 1})), "Where is Bold?");
    assert_eq!(
        (out.kind, out.reason.as_str()),
        (Kind::Error, "bad_response")
    );
    let eyes = FakeEyes::same();
    let no_target = json!({"action": "point", "reason": "agreed", "language": "en"});
    let (out, _) = run(&eyes, &Replay::ok(no_target), "Where is Bold?");
    assert_eq!(out.kind, Kind::Error);
}

#[test]
fn window_that_cannot_be_read_never_reaches_a_model() {
    let mut w = window();
    w.elevated_above_us = Some(true);
    let os = FakeOs {
        window: Some(w),
        nodes: nodes(),
    };
    let eyes = FakeEyes::new(os.clone(), os);
    let brain = Replay::ok(json!({}));
    let (out, _) = run(&eyes, &brain, "Where is Bold?");
    assert_eq!(
        (out.kind, out.reason.as_str()),
        (Kind::CannotSee, "window_elevated")
    );
    assert!(brain.seen.borrow().is_none());

    let none = FakeOs {
        window: None,
        nodes: vec![],
    };
    let eyes = FakeEyes::new(none.clone(), none);
    let (out, _) = run(&eyes, &brain, "Where is Bold?");
    assert_eq!(out.reason, "window_no_app_window");
    assert!(brain.seen.borrow().is_none());
}

#[test]
fn window_changed_while_thinking_is_refused() {
    // The Bold button is gone by the time the models answer (a dialog replaced the toolbar).
    let first = FakeOs {
        window: Some(window()),
        nodes: nodes(),
    };
    let mut later = first.clone();
    later.nodes.retain(|n| n.name != "Bold");
    let eyes = FakeEyes::new(first, later);
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(
        (out.kind, out.reason.as_str()),
        (Kind::Changed, "control_gone")
    );
    assert!(out.point.is_none());
}

#[test]
fn moved_window_points_at_the_new_place() {
    let first = FakeOs {
        window: Some(window()),
        nodes: nodes(),
    };
    let mut later = first.clone();
    let dx = 50;
    later.window.as_mut().unwrap().rect = Rect::from_xywh(150, 100, 96, 48);
    for n in &mut later.nodes {
        n.rect = Rect::new(
            n.rect.left + dx,
            n.rect.top,
            n.rect.right + dx,
            n.rect.bottom,
        );
    }
    let eyes = FakeEyes::new(first, later);
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::Point);
    assert_eq!(out.point.unwrap().x, 182.0);
}

#[test]
fn user_switched_app_is_refused() {
    let mut eyes = FakeEyes::same();
    eyes.foreground = Some(99);
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(
        (out.kind, out.reason.as_str()),
        (Kind::Changed, "not_in_front")
    );
}

#[test]
fn a_covered_control_is_refused() {
    let mut eyes = FakeEyes::same();
    let dialog = PointedElement {
        node: node(
            "Window",
            "Save changes?",
            Rect::from_xywh(90, 90, 80, 60),
            0,
        ),
        containers: vec![],
        window: 8,
        process_id: 1,
    };
    eyes.on_top = Some(dialog.clone());
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!((out.kind, out.reason.as_str()), (Kind::Changed, "covered"));
    assert!(out.point.is_none());

    // Only iSensei's own box is over it: point, once the box is out of the way.
    let mut eyes = FakeEyes::same();
    eyes.on_top = Some(PointedElement {
        process_id: std::process::id(),
        ..dialog
    });
    let (out, _) = run(&eyes, &brain, "How do I make text bold?");
    assert_eq!(out.kind, Kind::Point);
    assert!(out.pointed.is_some_and(|p| p.behind_us));
}

#[test]
fn outcome_json_is_camel_case_for_the_ui() {
    let mut o = Outcome::new(Kind::NotSure, "disagree");
    o.one_model_only = true;
    let v = serde_json::to_value(&o).unwrap();
    assert_eq!(v["kind"], "not_sure");
    assert_eq!(v["oneModelOnly"], true);
    assert!(v.get("bestGuess").is_some() && v.get("keyMissing").is_some());
}

#[test]
fn snapshot_status_reads_as_snake_case() {
    let s = Snapshot {
        platform: "fake",
        status: Status::NoAppWindow,
        window: None,
        menus: vec![],
        image: None,
        nodes: vec![],
        ocr_lines: vec![],
        candidates: vec![],
        warnings: vec![],
        ocr_languages: vec![],
        as_told: None,
        timings: Default::default(),
    };
    assert_eq!(json!(s.status), json!("no_app_window"));
}

#[test]
fn private_window_is_refused_before_any_model_call() {
    // The privacy gate (WP7) runs inside `see`; the loop must respect its verdict.
    let mut w = window();
    w.process_name = "keepass.exe".into();
    let os = FakeOs {
        window: Some(w),
        nodes: nodes(),
    };
    let eyes = FakeEyes::new(os.clone(), os);
    let brain = Replay::ok(json!({}));
    let (out, _) = run(&eyes, &brain, "Where is Bold?");
    assert_eq!(
        (out.kind, out.reason.as_str()),
        (Kind::CannotSee, "window_private")
    );
    assert!(brain.seen.borrow().is_none());
}

#[test]
fn a_window_read_while_typing_is_used_instead_of_a_new_read() {
    let os = FakeOs {
        window: Some(window()),
        nodes: nodes(),
    };
    let pre = read_window(&os, Target::Handle(7), &ReadOptions::default()).unwrap();
    // Only the recheck may read now.
    let eyes = FakeEyes {
        reads: RefCell::new(VecDeque::from([os])),
        foreground: Some(7),
        on_top: None,
    };
    let brain = Replay::ok(scenario("point_en")["decision"].clone());
    let mut q = question("How do I make text bold?");
    q.prefetched = Some(pre);
    let out = flow::run(&eyes, &brain, &q, &mut |_| {});
    assert_eq!(out.kind, Kind::Point);
    assert!(out.timings.prefetched);
    assert_eq!(out.timings.rounds, 1);
    assert!(eyes.reads.borrow().is_empty());
}
