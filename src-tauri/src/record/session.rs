//! One recording, as plain Rust over two small traits so it can be tested anywhere
//! with a fake screen and a fake sidecar.
//!
//! The first click in another app picks the app (it is not a step). After that,
//! each click, shortcut and bout of typing in that app becomes a step sent to the
//! sidecar's `lessons.record.step`. Clicks in other apps and in iSensei are ignored.

use serde::Serialize;
use serde_json::{Value, json};

use super::platform::{Button, Input};
use crate::privacy::detect::{scrub, sensitive_label};
use crate::see::ReadOptions;
use crate::see::geometry::{known_for_sure, known_mirrored};
use crate::see::platform::{PointedElement, SeeError, Target, WalkLimits};
use crate::see::types::{Candidate, Rect, Snapshot};
use crate::sidecar::SidecarError;

/// Reads the screen for the recorder. The real one wraps `see`; tests use a fake.
pub trait Eyes {
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError>;
    fn read(&self, target: Target, opts: &ReadOptions) -> Result<Snapshot, SeeError>;
}

/// Calls the sidecar. The real one wraps it; tests record the calls.
pub trait Sink {
    fn call(&self, method: &str, params: Value) -> Result<Value, SidecarError>;
}

/// Two clicks on one control within this many milliseconds are a double click.
const DOUBLE_CLICK_MS: u32 = 500;

/// Controls a person types into.
const FIELD_TYPES: &[&str] = &["Edit", "ComboBox", "Document", "Spinner", "DataItem"];

/// Read for each step: tree, image and on-screen text. The text is needed so the
/// privacy gate can paint over secret-looking words (a card number in a cell next to
/// the clicked control) before any part of the picture is kept.
pub fn step_options() -> ReadOptions {
    ReadOptions {
        walk: WalkLimits {
            budget_ms: 1500,
            ..WalkLimits::default()
        },
        skip_ocr: false,
        keep_image: true,
        ..ReadOptions::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting for the first click in the app to record.
    Waiting,
    Recording,
}

/// What the main window shows while recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    pub steps: u32,
    /// The recorded app's process name, once picked.
    pub app: Option<String>,
    /// Clicks that could not be recorded (control unknown, private window).
    pub skipped: u32,
}

struct App {
    pid: u32,
    process: String,
}

pub struct Session {
    title: String,
    language: String,
    own_pid: u32,
    /// The shortcut that stops recording; never a step.
    stop_chord: Option<String>,
    app: Option<App>,
    last_click: Option<(String, String, Rect, u32)>,
    /// The last click was in the recorded app, so keys go to it.
    in_app: bool,
    last_field: Option<Value>,
    typing: bool,
    /// The recorded app reports its boxes unmirrored in at least one window.
    mirrored: bool,
    steps: u32,
    skipped: u32,
}

impl Session {
    pub fn new(title: &str, language: &str, own_pid: u32, stop_chord: Option<String>) -> Self {
        Self {
            title: title.trim().to_owned(),
            language: language.to_owned(),
            own_pid,
            stop_chord,
            app: None,
            last_click: None,
            in_app: false,
            last_field: None,
            typing: false,
            mirrored: false,
            steps: 0,
            skipped: 0,
        }
    }

    pub fn status(&self) -> Status {
        Status {
            state: if self.app.is_some() {
                State::Recording
            } else {
                State::Waiting
            },
            steps: self.steps,
            app: self.app.as_ref().map(|a| a.process.clone()),
            skipped: self.skipped,
        }
    }

    /// Handle one input. Errors are the sidecar's; the caller shows them.
    pub fn handle(
        &mut self,
        input: Input,
        eyes: &dyn Eyes,
        sink: &dyn Sink,
    ) -> Result<(), SidecarError> {
        match input {
            Input::Click {
                x,
                y,
                button,
                time_ms,
            } => self.click(x, y, button, time_ms, eyes, sink),
            Input::Key { chord } => {
                if self.app.is_none() || !self.in_app || self.stop_chord.as_ref() == Some(&chord) {
                    return Ok(());
                }
                self.typing = false;
                self.step(sink, json!({"action": "key", "keys": chord}))
            }
            Input::Typed => {
                // Only that a field was typed into; the text is never known here.
                if !self.in_app || self.typing {
                    return Ok(());
                }
                let Some(target) = self.last_field.clone() else {
                    return Ok(());
                };
                self.typing = true;
                self.step(sink, json!({"action": "type", "target": target}))
            }
        }
    }

    /// What was clicked can't be told. No step is better than a wrong one, and what is
    /// typed next belongs to no known field.
    fn leave_out(&mut self) {
        self.skipped += 1;
        self.last_click = None;
        self.last_field = None;
    }

    fn step(&mut self, sink: &dyn Sink, params: Value) -> Result<(), SidecarError> {
        let out = sink.call("lessons.record.step", params)?;
        if let Some(n) = out.get("steps").and_then(Value::as_u64) {
            self.steps = u32::try_from(n).unwrap_or(u32::MAX);
        }
        Ok(())
    }

    fn click(
        &mut self,
        x: i32,
        y: i32,
        button: Button,
        time_ms: u32,
        eyes: &dyn Eyes,
        sink: &dyn Sink,
    ) -> Result<(), SidecarError> {
        let Ok(Some(mut el)) = eyes.element_at(x, y) else {
            self.in_app = false;
            return Ok(());
        };
        if el.process_id == self.own_pid {
            self.in_app = false;
            return Ok(());
        }
        let Some(app) = self.app.as_ref() else {
            return self.pick_app(&el, eyes, sink);
        };
        if el.process_id != app.pid {
            self.in_app = false;
            return Ok(());
        }
        self.in_app = true;
        self.typing = false;

        let known = known_for_sure(el.window);
        let snap = eyes.read(Target::Handle(el.window), &step_options()).ok();
        if !known && known_mirrored(el.window) {
            // The first click in this window, and only this read showed that the app reports
            // its boxes unmirrored: `el` is the control on the other side. Ask again.
            self.mirrored = true;
            if !known_for_sure(el.window) {
                self.leave_out(); // only assumed from the app's other windows
                return Ok(());
            }
            match eyes.element_at(x, y) {
                Ok(Some(again)) if again.window == el.window => el = again,
                _ => {
                    self.leave_out(); // it closed on the click
                    return Ok(());
                }
            }
        } else if self.mirrored && !known && !known_for_sure(el.window) {
            // The app mirrors its windows, and this one closed before it could be read, or
            // says too little to tell. `el` may be the control on the other side.
            self.leave_out();
            return Ok(());
        }
        if snap.as_ref().is_some_and(|s| !s.status.can_point()) {
            // A private window (passwords, sign-in): never recorded.
            self.skipped += 1;
            return Ok(());
        }
        let node = &el.node;
        let (name, _) = scrub(node.name.trim());
        if node.control_type.is_empty() || node.rect.is_empty() {
            self.skipped += 1;
            return Ok(());
        }
        let seen = snap.as_ref().and_then(|s| same_control(s, &el));
        let masked =
            node.is_password || sensitive_label(&name) || seen.is_some_and(|(_, c)| c.masked);
        // Prefer the groups as `see` names them, so the lesson matches live screens
        // the same way; else the ones the OS gave for the clicked control.
        let containers: Vec<String> = seen
            .map(|(_, c)| c.containers.clone())
            .unwrap_or_else(|| el.containers.clone())
            .iter()
            .map(|c| scrub(c).0)
            .collect();
        let nearby: Vec<String> = seen.map(|(_, c)| c.nearby_text.clone()).unwrap_or_default();
        if name.is_empty() && node.automation_id.is_empty() && nearby.is_empty() {
            // Nothing to find it by later. LibreOffice in Arabic answers with an empty
            // pane for the entries of an open menu.
            self.leave_out();
            return Ok(());
        }
        let target = json!({
            "name": name,
            "control_type": node.control_type,
            "automation_id": node.automation_id,
            "containers": containers,
            "nearby_text": nearby,
            "masked": masked,
        });

        let key = (name.clone(), node.control_type.clone(), node.rect, time_ms);
        let action = match button {
            Button::Right => "right_click",
            Button::Left => match &self.last_click {
                Some((n, t, r, at))
                    if *n == key.0
                        && *t == key.1
                        && *r == key.2
                        && time_ms.wrapping_sub(*at) <= DOUBLE_CLICK_MS =>
                {
                    "double_click"
                }
                _ => "click",
            },
        };
        self.last_click = Some(key);
        self.last_field = FIELD_TYPES
            .contains(&node.control_type.as_str())
            .then(|| target.clone());

        let mut params = json!({"action": action, "target": target});
        // The picture only if the window read still shows this control where it was
        // clicked; a menu that closed already would give the wrong picture.
        if let Some((s, _)) = seen
            && let Some(img) = s.image.as_ref()
        {
            params["image"] = crate::ask::flow::image_json(img);
            params["window_rect"] = json!(s.view());
            params["target_rect"] = json!(node.rect);
        }
        self.step(sink, params)
    }

    fn pick_app(
        &mut self,
        el: &PointedElement,
        eyes: &dyn Eyes,
        sink: &dyn Sink,
    ) -> Result<(), SidecarError> {
        let Ok(snap) = eyes.read(Target::Handle(el.window), &ReadOptions::default()) else {
            return Ok(());
        };
        let Some(window) = snap.window.as_ref() else {
            return Ok(());
        };
        if !snap.status.can_point() || window.process_name.is_empty() {
            self.skipped += 1;
            return Ok(());
        }
        let process = window.process_name.clone();
        let name = window.app_label();
        let module = window.app_module();
        let params = json!({
            "title": self.title,
            "language": self.language,
            "app": {"name": name, "module": module, "process": process},
            "candidates": snap.candidates,
        });
        sink.call("lessons.record.start", params)?;
        self.mirrored = known_mirrored(el.window);
        self.app = Some(App {
            pid: window.process_id,
            process,
        });
        self.in_app = true;
        Ok(())
    }
}

/// The snapshot (if it still shows the clicked control in place) and its candidate.
fn same_control<'a>(
    snap: &'a Snapshot,
    el: &PointedElement,
) -> Option<(&'a Snapshot, &'a Candidate)> {
    let r = el.node.rect;
    let name = el.node.name.trim();
    snap.candidates
        .iter()
        .filter(|c| c.control_type == el.node.control_type && c.name.trim() == name)
        .find(|c| {
            let shared = c.rect.intersection(&r).area();
            let small = c.rect.area().min(r.area());
            small > 0 && shared * 2 >= small
        })
        .map(|c| (snap, c))
}
