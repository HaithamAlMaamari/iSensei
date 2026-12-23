//! Plain, cross-platform types for what `see` reads from one app window.
//!
//! No OS handles or COM objects here: these cross the platform boundary.
//! All rectangles are physical screen pixels (the core is per-monitor-v2 DPI aware).
//! Rectangles are for this moment only and are never stored in lessons.

use serde::{Deserialize, Serialize};

/// A rectangle in physical screen pixels. `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn from_xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::new(x, y, x + w, y + h)
    }

    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn area(&self) -> i64 {
        i64::from(self.width()) * i64::from(self.height())
    }

    pub fn is_empty(&self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    pub fn center(&self) -> (f64, f64) {
        (
            f64::from(self.left) + f64::from(self.width()) / 2.0,
            f64::from(self.top) + f64::from(self.height()) / 2.0,
        )
    }

    pub fn intersection(&self, other: &Rect) -> Rect {
        let r = Rect::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        if r.is_empty() { Rect::default() } else { r }
    }

    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Rect::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    /// Share of `self`'s area that lies inside `other` (0..=1).
    pub fn fraction_inside(&self, other: &Rect) -> f64 {
        let a = self.area();
        if a == 0 {
            return 0.0;
        }
        self.intersection(other).area() as f64 / a as f64
    }

    /// Intersection over union (0..=1).
    pub fn iou(&self, other: &Rect) -> f64 {
        let i = self.intersection(other).area();
        let u = self.area() + other.area() - i;
        if u == 0 { 0.0 } else { i as f64 / u as f64 }
    }

    pub fn contains_rect(&self, other: &Rect) -> bool {
        !other.is_empty()
            && other.left >= self.left
            && other.top >= self.top
            && other.right <= self.right
            && other.bottom <= self.bottom
    }

    /// Moves the rectangle so `origin` becomes (0, 0).
    pub fn relative_to(&self, origin: &Rect) -> Rect {
        Rect::new(
            self.left - origin.left,
            self.top - origin.top,
            self.right - origin.left,
            self.bottom - origin.top,
        )
    }
}

/// The app window being read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Opaque OS handle, valid only while the window lives. Never stored.
    pub handle: u64,
    pub process_id: u32,
    /// Executable name, lower case (e.g. `notepad.exe`, `soffice.bin`).
    pub process_name: String,
    pub title: String,
    pub class_name: String,
    /// Title of the window that owns this one (a dialog's main window), or empty.
    #[serde(default)]
    pub owner_title: String,
    /// The visible frame of the window right above this one: the main window, or the
    /// small window it was opened from. None for a window without an owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_rect: Option<Rect>,
    /// The visible frame in physical screen pixels (no invisible resize borders).
    pub rect: Rect,
    /// Monitor scale for this window (DPI / 96).
    pub scale: f64,
    /// The window mirrors its layout right-to-left (e.g. Arabic Windows UI).
    pub rtl_layout: bool,
    pub minimized: bool,
    /// `Some(true)` when the app runs as administrator and iSensei does not,
    /// so the OS will not let us read it. `None` when this could not be told.
    pub elevated_above_us: Option<bool>,
}

/// Processes that run several apps, and the product name each app shows in its main
/// window's title. Only these fixed names are ever taken from a title.
const SHARED_PROCESSES: &[(&str, &[(&str, &str)])] = &[(
    "soffice.bin",
    &[
        ("LibreOffice Calc", "calc"),
        ("LibreOffice Writer", "writer"),
        ("LibreOffice Impress", "impress"),
        ("LibreOffice Draw", "draw"),
        ("LibreOffice Base", "base"),
        ("LibreOffice Math", "math"),
    ],
)];

impl WindowInfo {
    /// A window that another one owns: a dialog, not an app's main window.
    pub fn is_dialog(&self) -> bool {
        !self.owner_title.trim().is_empty()
    }

    /// Which app of a shared process this is ("calc" for LibreOffice Calc), or empty
    /// when the process is one app. Read from the main window's title (the owner's for
    /// a dialog), matching only fixed product names, so it holds no document or personal
    /// text and does not change with the UI language.
    pub fn app_module(&self) -> &'static str {
        self.shared_app().map_or("", |(_, module)| module)
    }

    /// The app's name for people and models: the product name for a shared process,
    /// else the program's name without its extension (`mspaint`).
    pub fn app_label(&self) -> String {
        if let Some((name, _)) = self.shared_app() {
            return name.to_owned();
        }
        let p = self.process_name.as_str();
        p.rsplit_once('.').map_or(p, |(stem, _)| stem).to_owned()
    }

    fn shared_app(&self) -> Option<(&'static str, &'static str)> {
        let (_, apps) = SHARED_PROCESSES
            .iter()
            .find(|(process, _)| self.process_name.eq_ignore_ascii_case(process))?;
        let title = if self.owner_title.trim().is_empty() {
            &self.title
        } else {
            &self.owner_title
        };
        // LibreOffice puts the product name last ("budget.ods — LibreOffice Calc");
        // a document whose name holds a product name ("LibreOffice Calc notes.odt —
        // LibreOffice Writer") must not count.
        let clean: String = title
            .chars()
            .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'))
            .collect();
        let clean = clean.trim_end();
        apps.iter()
            .find(|(name, _)| clean == *name || clean.ends_with(&format!(" {name}")))
            .map(|&(name, module)| (name, module))
    }
}

/// A captured window image: 32-bit BGRA, top-down rows, `width * 4` bytes per row.
/// Lives in memory only. Never written to disk or logs by the product.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print pixels.
        write!(f, "Image({}x{})", self.width, self.height)
    }
}

/// One element from the accessibility tree (UI Automation on Windows).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UiNode {
    /// Control type without prefix: `Button`, `Edit`, `MenuItem`...
    pub control_type: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub automation_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help_text: String,
    /// Longer description (UIA FullDescription); some apps put the tooltip here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Current value (edit text, combo selection). Never read for password fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub rect: Rect,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub offscreen: bool,
    #[serde(default)]
    pub is_password: bool,
    #[serde(default)]
    pub keyboard_focusable: bool,
    pub depth: u32,
    /// Index of the parent in the same list; `None` for the window itself.
    #[serde(default)]
    pub parent: Option<usize>,
}

fn yes() -> bool {
    true
}

/// One word found by OCR.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub rect: Rect,
}

/// One line found by OCR, words in reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrLine {
    /// Words joined in reading order (right-to-left lines already re-sorted).
    pub text: String,
    pub rect: Rect,
    pub words: Vec<OcrWord>,
    /// Which recogniser read it: a BCP-47 tag such as `en-US` or `ar-SA`.
    pub engine: String,
    /// The line reads right to left.
    pub rtl: bool,
}

/// Where a candidate came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The accessibility tree (most reliable).
    Uia,
    /// On-screen text only (no matching accessibility element).
    Ocr,
}

/// One thing the pointer may point at. The model picks one by `id`, or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// Mark number drawn on the screenshot, 1-based, in reading order.
    pub id: u32,
    pub source: Source,
    pub control_type: String,
    /// Best label: accessibility name, else OCR text inside it, else nearby label.
    pub name: String,
    /// Labels next to it (e.g. "Font size" beside an unnamed box).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nearby_text: Vec<String>,
    /// Names of the groups or rows it sits in, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub containers: Vec<String>,
    /// Text OCR read inside it, when that adds something to `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_text: Option<String>,
    /// Current value of a box (combo selection, short edit text). Never for passwords.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub automation_id: String,
    /// Clipped to the window, physical screen pixels.
    pub rect: Rect,
    pub enabled: bool,
    /// A control the user can click or type into.
    pub actionable: bool,
    /// Sensitive content was removed (password field).
    pub masked: bool,
    /// Script of `name`: `ar`, `latin` or `other`.
    pub script: String,
}

/// Can we read this window, and how well?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Read normally.
    Ok,
    /// Read, but the accessibility tree was thin; candidates lean on OCR.
    TextOnly,
    /// The app runs as administrator: say "I can't see this window" and do not point.
    Elevated,
    /// The window is minimised.
    Minimized,
    /// No app window in front (desktop, taskbar, or only iSensei's own windows).
    NoAppWindow,
    /// Nothing readable came back (blank capture and no accessibility tree).
    Unreadable,
    /// A private app (password manager, sign-in prompt, private browsing): not read at all.
    Private,
}

impl Status {
    /// Whether the pointer may point at anything in this snapshot.
    pub fn can_point(self) -> bool {
        matches!(self, Status::Ok | Status::TextOnly)
    }
}

/// Milliseconds spent in each step, for tuning.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Timings {
    pub find_window: u64,
    pub capture: u64,
    pub accessibility: u64,
    pub ocr: u64,
    pub candidates: u64,
    pub total: u64,
}

/// Everything read from one window at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub platform: &'static str,
    pub status: Status,
    pub window: Option<WindowInfo>,
    /// Menus open over the window that are drawn into the image, front to back.
    pub menus: Vec<Rect>,
    /// In memory only; never serialised, logged or written to disk by the product.
    pub image: Option<Image>,
    pub nodes: Vec<UiNode>,
    pub ocr_lines: Vec<OcrLine>,
    pub candidates: Vec<Candidate>,
    /// The candidates with the boxes as the app told them, when a quick read (no OCR) had
    /// to correct or drop boxes. Whether an app mirrors its boxes is only known after a
    /// full read, so this is what a quick read from before it can be compared with.
    pub as_told: Option<Vec<Candidate>>,
    /// Short machine-readable notes, e.g. `capture_fallback_screen`, `ocr_arabic_missing`.
    pub warnings: Vec<String>,
    pub ocr_languages: Vec<String>,
    pub timings: Timings,
}

impl Snapshot {
    /// The area the image shows: the window, and any open menu past its edge.
    pub fn view(&self) -> Rect {
        let window = self.window.as_ref().map(|w| w.rect).unwrap_or_default();
        self.menus.iter().fold(window, |a, m| a.union(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_maths() {
        let a = Rect::from_xywh(0, 0, 10, 10);
        let b = Rect::from_xywh(5, 5, 10, 10);
        assert_eq!(a.intersection(&b), Rect::new(5, 5, 10, 10));
        assert_eq!(a.union(&b), Rect::new(0, 0, 15, 15));
        assert!((a.iou(&b) - 25.0 / 175.0).abs() < 1e-9);
        assert!((a.fraction_inside(&b) - 0.25).abs() < 1e-9);
        assert!(Rect::from_xywh(0, 0, 0, 5).is_empty());
        assert_eq!(
            Rect::from_xywh(0, 0, 1, 1).intersection(&Rect::from_xywh(5, 5, 1, 1)),
            Rect::default()
        );
        assert!(a.contains_rect(&Rect::from_xywh(1, 1, 2, 2)));
        assert_eq!(b.relative_to(&b), Rect::new(0, 0, 10, 10));
    }

    #[test]
    fn image_debug_never_prints_pixels() {
        let img = Image {
            width: 2,
            height: 1,
            bgra: vec![1; 8],
        };
        assert_eq!(format!("{img:?}"), "Image(2x1)");
    }

    #[test]
    fn only_readable_states_can_point() {
        assert!(Status::Ok.can_point());
        assert!(Status::TextOnly.can_point());
        assert!(!Status::Elevated.can_point());
        assert!(!Status::Unreadable.can_point());
    }

    #[test]
    fn app_identity_uses_fixed_names_only() {
        let mut w = WindowInfo {
            handle: 0,
            process_id: 1,
            process_name: "soffice.bin".into(),
            title: "budget-ar.fods \u{200f} \u{2014} LibreOffice Calc".into(),
            class_name: "SALFRAME".into(),
            owner_title: String::new(),
            owner_rect: None,
            rect: Rect::new(0, 0, 10, 10),
            scale: 1.0,
            rtl_layout: false,
            minimized: false,
            elevated_above_us: None,
        };
        assert_eq!(
            (w.app_module(), w.app_label().as_str()),
            ("calc", "LibreOffice Calc")
        );
        // A dialog: its owner says which app.
        w.title = "Sort".into();
        w.owner_title = "LibreOffice Calc notes.odt - LibreOffice Writer".into();
        assert_eq!(w.app_module(), "writer");
        // Other programs: the program name, never the title.
        w.process_name = "mspaint.exe".into();
        w.title = "Holiday photo of Sara - Paint".into();
        assert_eq!((w.app_module(), w.app_label().as_str()), ("", "mspaint"));
    }
}
