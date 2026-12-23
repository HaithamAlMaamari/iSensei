//! A recording end to end with a fake screen and a fake sidecar.

use std::cell::RefCell;

use serde_json::{Value, json};

use super::platform::{Button, Input};
use super::session::{Eyes, Session, Sink, State};
use crate::see::ReadOptions;
use crate::see::geometry::{self, Verdict, Votes};
use crate::see::ocr::RawLine;
use crate::see::platform::{Captured, PointedElement, SeeError, Target, WalkLimits, WindowReader};
use crate::see::types::{Candidate, Image, Rect, Snapshot, Source, Status, UiNode, WindowInfo};
use crate::sidecar::SidecarError;

const OWN_PID: u32 = 99;
const APP_PID: u32 = 5;
const OTHER_PID: u32 = 6;

fn window(pid: u32) -> WindowInfo {
    WindowInfo {
        handle: 7,
        process_id: pid,
        process_name: "scalc.exe".into(),
        title: "Budget.ods - LibreOffice Calc".into(),
        class_name: "SALFRAME".into(),
        owner_title: String::new(),
        owner_rect: None,
        rect: Rect::from_xywh(0, 0, 200, 100),
        scale: 1.0,
        rtl_layout: false,
        minimized: false,
        elevated_above_us: Some(false),
    }
}

fn candidate(id: u32, t: &str, name: &str, r: Rect) -> Candidate {
    Candidate {
        id,
        source: Source::Uia,
        control_type: t.into(),
        name: name.into(),
        nearby_text: vec!["Font".into()],
        containers: Vec::new(),
        ocr_text: None,
        value: None,
        automation_id: String::new(),
        rect: r,
        enabled: true,
        actionable: true,
        masked: false,
        script: "latin".into(),
    }
}

const VIEW: Rect = Rect {
    left: 10,
    top: 10,
    right: 40,
    bottom: 24,
};
const NAME_BOX: Rect = Rect {
    left: 50,
    top: 10,
    right: 120,
    bottom: 24,
};

fn snapshot(status: Status) -> Snapshot {
    Snapshot {
        platform: "fake",
        status,
        window: Some(window(APP_PID)),
        menus: vec![],
        image: Some(Image {
            width: 200,
            height: 100,
            bgra: [240u8, 240, 240, 255].repeat(200 * 100),
        }),
        nodes: Vec::new(),
        ocr_lines: Vec::new(),
        candidates: vec![
            candidate(1, "MenuItem", "View", VIEW),
            candidate(2, "ComboBox", "Name Box", NAME_BOX),
        ],
        warnings: Vec::new(),
        ocr_languages: Vec::new(),
        as_told: None,
        timings: Default::default(),
    }
}

fn element(t: &str, name: &str, r: Rect, pid: u32) -> PointedElement {
    PointedElement {
        node: UiNode {
            control_type: t.into(),
            name: name.into(),
            rect: r,
            enabled: true,
            ..Default::default()
        },
        containers: vec!["Menu Bar".into()],
        window: 7,
        process_id: pid,
    }
}

struct FakeEyes {
    under: RefCell<Option<PointedElement>>,
    status: Status,
    /// The next read finds out that this window is mirrored; this is then at the point.
    learns: RefCell<Option<(u64, Option<PointedElement>)>>,
    /// How many words in that window show it.
    words: usize,
    /// Windows that close on the click, before they can be read.
    closed: Vec<u64>,
}

impl FakeEyes {
    fn new() -> Self {
        Self {
            under: RefCell::new(None),
            status: Status::Ok,
            learns: RefCell::new(None),
            words: 5,
            closed: vec![4301, 4303],
        }
    }

    fn at(&self, el: PointedElement) {
        *self.under.borrow_mut() = Some(el);
    }
}

impl Eyes for FakeEyes {
    fn element_at(&self, _x: i32, _y: i32) -> Result<Option<PointedElement>, SeeError> {
        Ok(self.under.borrow().clone())
    }

    fn read(&self, target: Target, _opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        if let Some((handle, then)) = self.learns.take() {
            assert_eq!(target, Target::Handle(handle));
            let mut window = window(APP_PID);
            window.handle = handle;
            let votes = Votes {
                direct: 0,
                mirrored: self.words,
            };
            geometry::remember(&window, Verdict::Mirrored { axis: 100.0 }, votes);
            *self.under.borrow_mut() = then;
            return Ok(snapshot(self.status));
        }
        if matches!(target, Target::Handle(h) if self.closed.contains(&h)) {
            return Err(SeeError::WindowGone);
        }
        if target != Target::Handle(7) {
            // A window with too little text to tell which way its boxes are.
            return Ok(snapshot(self.status));
        }
        Ok(snapshot(self.status))
    }
}

#[derive(Default)]
struct FakeSink {
    calls: RefCell<Vec<(String, Value)>>,
}

impl Sink for FakeSink {
    fn call(&self, method: &str, params: Value) -> Result<Value, SidecarError> {
        let mut calls = self.calls.borrow_mut();
        calls.push((method.to_owned(), params));
        let steps = calls
            .iter()
            .filter(|(m, _)| m == "lessons.record.step")
            .count();
        Ok(json!({"steps": steps}))
    }
}

fn click(time_ms: u32) -> Input {
    Input::Click {
        x: 20,
        y: 15,
        button: Button::Left,
        time_ms,
    }
}

fn started() -> (Session, FakeEyes, FakeSink) {
    let mut s = Session::new(
        "Freeze the top row",
        "en",
        OWN_PID,
        Some("Ctrl+Shift+Space".into()),
    );
    let eyes = FakeEyes::new();
    let sink = FakeSink::default();
    eyes.at(element("MenuItem", "View", VIEW, APP_PID));
    s.handle(click(0), &eyes, &sink).unwrap();
    (s, eyes, sink)
}

#[test]
fn first_click_picks_the_app_and_is_not_a_step() {
    let (s, _eyes, sink) = started();
    let calls = sink.calls.borrow();
    assert_eq!(calls.len(), 1);
    let (method, params) = &calls[0];
    assert_eq!(method, "lessons.record.start");
    assert_eq!(
        params["app"],
        json!({"name": "scalc", "module": "", "process": "scalc.exe"})
    );
    assert_eq!(params["title"], "Freeze the top row");
    assert_eq!(params["candidates"].as_array().unwrap().len(), 2);
    // The window title can name a private document; it is never sent.
    assert!(!params.to_string().contains("Budget"));
    assert_eq!(s.status().state, State::Recording);
    assert_eq!(s.status().steps, 0);
}

#[test]
fn a_click_is_a_step_with_what_the_control_is_and_its_picture() {
    let (mut s, eyes, sink) = started();
    s.handle(click(1000), &eyes, &sink).unwrap();
    let calls = sink.calls.borrow();
    let (method, p) = &calls[1];
    assert_eq!(method, "lessons.record.step");
    assert_eq!(p["action"], "click");
    assert_eq!(p["target"]["name"], "View");
    assert_eq!(p["target"]["control_type"], "MenuItem");
    // The groups as the window read names them (none for this menu item).
    assert_eq!(p["target"]["containers"], json!([]));
    assert_eq!(p["target"]["nearby_text"], json!(["Font"]));
    assert_eq!(p["target"]["masked"], false);
    // Rectangles travel only to cut the picture; the sidecar drops them.
    assert_eq!(p["target_rect"]["left"], 10);
    assert!(p["image"]["bgra"].is_string());
    assert_eq!(s.status().steps, 1);
}

#[test]
fn two_quick_clicks_on_one_control_are_a_double_click() {
    let (mut s, eyes, sink) = started();
    s.handle(click(1000), &eyes, &sink).unwrap();
    s.handle(click(1300), &eyes, &sink).unwrap();
    s.handle(click(5000), &eyes, &sink).unwrap();
    let calls = sink.calls.borrow();
    let actions: Vec<&str> = calls[1..]
        .iter()
        .map(|(_, p)| p["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["click", "double_click", "click"]);
}

#[test]
fn clicks_elsewhere_are_ignored_and_keys_follow_the_app() {
    let (mut s, eyes, sink) = started();
    eyes.at(element("Button", "Send", VIEW, OTHER_PID));
    s.handle(click(1000), &eyes, &sink).unwrap();
    eyes.at(element("Button", "Stop", VIEW, OWN_PID));
    s.handle(click(2000), &eyes, &sink).unwrap();
    // Keys pressed while another app has the last click are not this lesson's.
    s.handle(
        Input::Key {
            chord: "Ctrl+S".into(),
        },
        &eyes,
        &sink,
    )
    .unwrap();
    assert_eq!(sink.calls.borrow().len(), 1);
    eyes.at(element("MenuItem", "View", VIEW, APP_PID));
    s.handle(click(3000), &eyes, &sink).unwrap();
    s.handle(
        Input::Key {
            chord: "Ctrl+S".into(),
        },
        &eyes,
        &sink,
    )
    .unwrap();
    // The stop shortcut is never a step.
    s.handle(
        Input::Key {
            chord: "Ctrl+Shift+Space".into(),
        },
        &eyes,
        &sink,
    )
    .unwrap();
    let calls = sink.calls.borrow();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2].1, json!({"action": "key", "keys": "Ctrl+S"}));
}

#[test]
fn typing_is_one_step_on_the_field_and_never_carries_text() {
    let (mut s, eyes, sink) = started();
    // Typing before any field was clicked is not a step.
    s.handle(Input::Typed, &eyes, &sink).unwrap();
    assert_eq!(sink.calls.borrow().len(), 1);
    eyes.at(element("ComboBox", "Name Box", NAME_BOX, APP_PID));
    s.handle(click(1000), &eyes, &sink).unwrap();
    for _ in 0..5 {
        s.handle(Input::Typed, &eyes, &sink).unwrap();
    }
    let calls = sink.calls.borrow();
    assert_eq!(calls.len(), 3);
    let p = &calls[2].1;
    assert_eq!(p["action"], "type");
    assert_eq!(p["target"]["name"], "Name Box");
    assert!(p.get("text").is_none() && p.get("image").is_none());
}

#[test]
fn private_windows_are_never_recorded() {
    let mut s = Session::new("t", "ar", OWN_PID, None);
    let mut eyes = FakeEyes::new();
    eyes.status = Status::Private;
    let sink = FakeSink::default();
    eyes.at(element("Edit", "Master password", VIEW, APP_PID));
    s.handle(click(0), &eyes, &sink).unwrap();
    assert!(sink.calls.borrow().is_empty());
    assert_eq!(s.status().state, State::Waiting);
    assert_eq!(s.status().skipped, 1);
}

#[test]
fn password_and_secret_fields_are_marked_masked() {
    let (mut s, eyes, sink) = started();
    let mut el = element("Edit", "PIN", NAME_BOX, APP_PID);
    el.node.is_password = false; // the label alone gives it away
    eyes.at(el);
    s.handle(click(1000), &eyes, &sink).unwrap();
    let mut el = element("Edit", "Account", NAME_BOX, APP_PID);
    el.node.is_password = true;
    eyes.at(el);
    s.handle(click(2000), &eyes, &sink).unwrap();
    let calls = sink.calls.borrow();
    assert_eq!(calls[1].1["target"]["masked"], true);
    assert_eq!(calls[2].1["target"]["masked"], true);
}

#[test]
fn no_picture_when_the_control_has_gone_from_the_window() {
    let (mut s, eyes, sink) = started();
    // A menu item that closed before the window was read: no matching candidate.
    eyes.at(element("MenuItem", "Freeze First Row", NAME_BOX, APP_PID));
    s.handle(click(1000), &eyes, &sink).unwrap();
    let calls = sink.calls.borrow();
    let p = &calls[1].1;
    assert_eq!(p["target"]["name"], "Freeze First Row");
    assert_eq!(p["target"]["containers"], json!(["Menu Bar"])); // from the OS
    assert!(p.get("image").is_none() && p.get("target_rect").is_none());
}

#[test]
fn the_first_click_in_a_mirrored_window_is_not_saved_as_the_control_on_the_other_side() {
    let in_window = |el: PointedElement, handle| PointedElement {
        window: handle,
        ..el
    };
    let other_side = element(
        "Button",
        "Cancel",
        Rect::from_xywh(150, 80, 30, 15),
        APP_PID,
    );
    let clicked = element("MenuItem", "View", VIEW, APP_PID);
    let (mut s, eyes, sink) = started();
    // A dialog opened: nothing is known of it until it has been read.
    eyes.at(in_window(other_side.clone(), 4201));
    let found = in_window(clicked.clone(), 4201);
    eyes.learns.replace(Some((4201, Some(found))));
    s.handle(click(1000), &eyes, &sink).unwrap();
    assert_eq!(sink.calls.borrow()[1].1["target"]["name"], "View");

    // It closed on the click, so what was clicked can't be told any more: no step.
    eyes.at(in_window(other_side, 4202));
    eyes.learns.replace(Some((4202, Some(clicked))));
    s.handle(click(5000), &eyes, &sink).unwrap();
    assert_eq!(sink.calls.borrow().len(), 2);
    assert_eq!((s.status().steps, s.status().skipped), (1, 1));
}

#[test]
fn in_a_mirrored_app_a_click_in_a_window_that_tells_nothing_is_left_out() {
    let in_window = |t, name, window| PointedElement {
        window,
        ..element(t, name, VIEW, APP_PID)
    };
    let (mut s, eyes, sink) = started();
    // Nothing says that this app is mirrored: a dialog that closes is saved as before.
    eyes.at(in_window("Button", "OK", 4301));
    s.handle(click(1000), &eyes, &sink).unwrap();
    assert_eq!((s.status().steps, s.status().skipped), (1, 0));

    let field = in_window("Edit", "Width", 4302);
    eyes.at(field.clone());
    eyes.learns.replace(Some((4302, Some(field))));
    s.handle(click(5000), &eyes, &sink).unwrap();
    assert_eq!((s.status().steps, s.status().skipped), (2, 0));

    // Now it does. One closes on the click, the other can be read but has too little text.
    for (window, skipped) in [(4303, 1), (4304, 2)] {
        eyes.at(in_window("Button", "Cancel", window));
        s.handle(click(9000), &eyes, &sink).unwrap();
        assert_eq!((s.status().steps, s.status().skipped), (2, skipped));
    }
    // What is typed next doesn't go to the field from before.
    s.handle(Input::Typed, &eyes, &sink).unwrap();
    assert_eq!(s.status().steps, 2);
    // An open menu that names only itself, not the entry: no step without a name.
    eyes.at(in_window("Pane", "", 4305));
    let menu = in_window("Pane", "", 4305);
    eyes.learns.replace(Some((4305, Some(menu))));
    s.handle(click(13000), &eyes, &sink).unwrap();
    assert_eq!((s.status().steps, s.status().skipped), (2, 3));
}

#[test]
fn a_click_on_something_with_nothing_to_find_it_by_is_left_out() {
    let (mut s, eyes, sink) = started();
    eyes.at(element("Pane", " ", VIEW, APP_PID));
    s.handle(click(1000), &eyes, &sink).unwrap();
    assert_eq!((s.status().steps, s.status().skipped), (0, 1));
    // An ID is enough.
    let mut canvas = element("Pane", "", VIEW, APP_PID);
    canvas.node.automation_id = "canvas".into();
    eyes.at(canvas);
    s.handle(click(5000), &eyes, &sink).unwrap();
    assert_eq!((s.status().steps, s.status().skipped), (1, 1));
}

#[test]
fn a_click_in_a_window_only_assumed_to_be_mirrored_is_left_out() {
    let (mut s, mut eyes, sink) = started();
    eyes.words = 1;
    let ok = PointedElement {
        window: 4306,
        ..element("Button", "OK", VIEW, APP_PID)
    };
    eyes.at(ok.clone());
    eyes.learns.replace(Some((4306, Some(ok))));
    s.handle(click(1000), &eyes, &sink).unwrap();
    assert!(geometry::known_mirrored(4306) && !geometry::known_for_sure(4306));
    assert_eq!((s.status().steps, s.status().skipped), (0, 1));
}

/// An open menu as LibreOffice in Arabic shows it: a small window of its own that holds
/// one empty pane, whatever entry is under the mouse.
struct OpenMenu;

const MENU: u64 = 4401;

impl WindowReader for OpenMenu {
    fn platform(&self) -> &'static str {
        "fake"
    }
    fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
        Ok(Some(WindowInfo {
            handle: MENU,
            process_id: 4400,
            process_name: "soffice.bin".into(),
            class_name: "SALTMPSUBFRAME".into(),
            ..window(4400)
        }))
    }
    fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
        let mut bgra = [240u8, 240, 240, 255].repeat(200 * 100);
        bgra[..4000].fill(0); // not a blank picture
        let image = Image {
            width: 200,
            height: 100,
            bgra,
        };
        Ok(Captured {
            image,
            from_screen: false,
        })
    }
    fn accessibility_tree(&self, w: &WindowInfo, _l: &WalkLimits) -> Result<Vec<UiNode>, SeeError> {
        let mut pane = element("Pane", "", w.rect, w.process_id).node;
        (pane.parent, pane.depth) = (Some(0), 1);
        Ok(vec![element("Window", "", w.rect, w.process_id).node, pane])
    }
    fn ocr_languages(&self) -> Vec<String> {
        vec!["ar-SA".into()]
    }
    fn ocr_max_dimension(&self) -> u32 {
        200
    }
    fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
        Ok(Vec::new())
    }
    fn element_at(&self, _x: i32, _y: i32) -> Result<Option<PointedElement>, SeeError> {
        let rect = Rect::from_xywh(0, 0, 200, 100);
        Ok(Some(PointedElement {
            window: MENU,
            containers: Vec::new(),
            ..element("Pane", "", rect, APP_PID)
        }))
    }
}

impl Eyes for OpenMenu {
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        crate::see::element_at(self, x, y)
    }
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError> {
        crate::see::read_window(self, target, opts)
    }
}

#[test]
fn an_entry_of_an_open_menu_in_a_mirrored_app_is_left_out() {
    let mut main = window(4400);
    (main.handle, main.rect) = (4402, Rect::from_xywh(0, 0, 1920, 1040));
    let votes = Votes {
        direct: 0,
        mirrored: 5,
    };
    geometry::remember(&main, Verdict::Mirrored { axis: 960.0 }, votes);

    let (mut s, _, sink) = started();
    s.handle(click(1000), &OpenMenu, &sink).unwrap();
    assert!(geometry::known_mirrored(MENU), "taken from the main window");
    assert_eq!((s.status().steps, s.status().skipped), (0, 1));
    assert_eq!(sink.calls.borrow().len(), 1); // only the start
}
