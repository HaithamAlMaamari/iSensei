//! Can the accessibility tree's rectangles be trusted for this window?
//!
//! Some apps mirror what they draw for right-to-left languages but keep
//! reporting left-to-right rectangles. LibreOffice in Arabic reports Bold near
//! x=300 while drawing it near x=1620, so pointing at the reported box lands on
//! the mirror image. Native Windows apps (Notepad, Settings) report the true
//! boxes in Arabic, so this is checked per window, never assumed for all
//! right-to-left apps.
//!
//! OCR reads pixels, so its boxes are true. Named elements whose name OCR also
//! reads vote: "the text is where the element says it is" (direct) or "the text
//! is at the mirror image of where it says" (mirrored). With clear votes the
//! boxes are kept or flipped; with no clear verdict in a right-to-left window
//! the tree's geometry is not used at all, because a wrong point is worse than
//! a refusal.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::popups;
use super::text;
use super::types::{OcrLine, Rect, UiNode, WindowInfo};

/// What was decided about a window's accessibility rectangles.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Verdict {
    /// Rectangles match the screen (or the window is left-to-right with no sign
    /// of trouble).
    Trusted,
    /// Rectangles are mirrored around the vertical line `axis` (screen x); fixed.
    Mirrored { axis: f64 },
    /// Right-to-left window without clear evidence either way: do not use them.
    Unverified,
}

/// Evidence counts, for the dump and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Votes {
    pub direct: usize,
    pub mirrored: usize,
}

/// Fewest agreeing elements for a verdict.
const MIN_VOTES: usize = 3;

pub(super) fn mirror(r: &Rect, axis: f64) -> Rect {
    let l = (2.0 * axis - f64::from(r.right)).round() as i32;
    let rr = (2.0 * axis - f64::from(r.left)).round() as i32;
    Rect::new(l, r.top, rr, r.bottom)
}

fn gap(a: &Rect, b: &Rect) -> i32 {
    let dx = (a.left - b.right).max(b.left - a.right).max(0);
    let dy = (a.top - b.bottom).max(b.top - a.bottom).max(0);
    dx.max(dy)
}

/// Text spans OCR read: every run of 1 to `max_words` consecutive words in a
/// line, with the union of their boxes.
fn spans(ocr: &[OcrLine], max_words: usize) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    for line in ocr {
        let words = &line.words;
        for start in 0..words.len() {
            let mut rect = Rect::default();
            let mut parts: Vec<&str> = Vec::new();
            for w in words.iter().skip(start).take(max_words) {
                rect = rect.union(&w.rect);
                parts.push(&w.text);
                out.push((parts.join(" "), rect));
            }
        }
    }
    out
}

/// Elements worth checking: named, visible, not the window itself, not drawn
/// by Windows (title bar), not in an open menu (placed by its own window), and with a name long enough to be distinctive.
fn checkable(nodes: &[UiNode]) -> Vec<usize> {
    let in_title_bar = system_drawn(nodes);
    let in_menu = popups::under_menu_item(nodes);
    (1..nodes.len())
        .filter(|&i| {
            let n = &nodes[i];
            let folded = text::fold_ocr(&n.name);
            !n.offscreen
                && !n.is_password
                && !n.rect.is_empty()
                && !in_title_bar[i]
                && !in_menu[i]
                && folded.chars().filter(|c| c.is_alphanumeric()).count() >= 2
                && !text::is_cell_reference(&n.name)
        })
        .collect()
}

/// Nodes inside the title bar: Windows draws those, so they are never mirrored
/// by the app.
fn system_drawn(nodes: &[UiNode]) -> Vec<bool> {
    let mut out = vec![false; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        let parent = n.parent.filter(|&p| p < i).map(|p| out[p]).unwrap_or(false);
        out[i] = parent || n.control_type == "TitleBar";
    }
    out
}

/// Counts which way the evidence points. `axis` is the mirror line to test.
fn count(nodes: &[UiNode], ocr: &[OcrLine], axis: f64, scale: f64) -> (Votes, Vec<usize>) {
    let mut votes = Votes::default();
    let mut direct_nodes = Vec::new();
    let max_words = 4;
    let spans = spans(ocr, max_words);
    for i in checkable(nodes) {
        let n = &nodes[i];
        let words = text::words(&n.name).len().clamp(1, max_words);
        let tol = ((8.0 * scale) as i32).max(n.rect.height() / 4);
        let (mut direct, mut mirrored) = (false, false);
        let flipped = mirror(&n.rect, axis);
        for (t, r) in &spans {
            if text::words(t).len() > words + 1 || !text::similar(t, &n.name) {
                continue;
            }
            // Short names must match exactly (after folding), not by containment.
            if text::fold_ocr(&n.name).chars().count() < 4
                && text::fold_ocr(t) != text::fold_ocr(&n.name)
            {
                continue;
            }
            if gap(r, &n.rect) <= tol {
                direct = true;
            }
            if gap(r, &flipped) <= tol {
                mirrored = true;
            }
        }
        match (direct, mirrored) {
            (true, false) => {
                votes.direct += 1;
                direct_nodes.push(i);
            }
            (false, true) => votes.mirrored += 1,
            _ => {} // no evidence, or the element sits on the axis
        }
    }
    (votes, direct_nodes)
}

/// Looks for a right-to-left interface: a mirrored window style, or OCR text
/// that is mostly Arabic over several lines (an Arabic document in an English
/// app is not enough).
pub fn looks_rtl(window: &WindowInfo, ocr: &[OcrLine]) -> bool {
    if window.rtl_layout {
        return true;
    }
    let arabic_lines = ocr
        .iter()
        .filter(|l| text::arabic_share(&l.text) >= 0.5)
        .count();
    let all: String = ocr
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    arabic_lines >= 3 && text::arabic_share(&all) >= 0.6
}

/// A small window that LibreOffice draws: a dialog, not a main window.
pub fn small_libreoffice(window: &WindowInfo) -> bool {
    window.class_name.starts_with(LIBREOFFICE_CLASS)
        && (window.owner_rect.is_some() || window.is_dialog())
}

/// The vertical line a window's boxes are mirrored around: its own middle, or for a small
/// LibreOffice window the middle of the window it was opened from. The app works out its
/// place in there, so the two differ as soon as the small one isn't in the middle. None
/// when that window can't be seen: then the line isn't known.
pub fn mirror_line(window: &WindowInfo) -> Option<f64> {
    if small_libreoffice(window) {
        return window.owner_rect.map(|r| r.center().0);
    }
    Some(window.rect.center().0)
}

/// Whether the text on the screen agrees with [`mirror_line`]: it doesn't when more of it
/// is where the window's own middle would put it.
pub fn line_fits(window: &WindowInfo, nodes: &[UiNode], ocr: &[OcrLine]) -> bool {
    let centre = window.rect.center().0;
    let scale = if window.scale > 0.0 {
        window.scale
    } else {
        1.0
    };
    let around = |axis| count(nodes, ocr, axis, scale).0.mirrored;
    mirror_line(window).is_some_and(|l| l == centre || around(centre) <= around(l))
}

/// Decides whether the tree's rectangles can be trusted, using OCR as ground truth.
pub fn check(window: &WindowInfo, nodes: &[UiNode], ocr: &[OcrLine]) -> (Verdict, Votes) {
    let scale = if window.scale > 0.0 {
        window.scale
    } else {
        1.0
    };
    let centre = window.rect.center().0;
    let line = mirror_line(window);
    let (votes, _) = count(nodes, ocr, line.unwrap_or(centre), scale);
    if votes.mirrored >= MIN_VOTES && votes.mirrored > 2 * votes.direct {
        // The line is not worked out from the text: that is off by several pixels,
        // because text is rarely centred in its box, and twice that error lands on the
        // control next door. The text only has the last word on whether the line is right.
        return match line {
            Some(axis) if line_fits(window, nodes, ocr) => (Verdict::Mirrored { axis }, votes),
            _ => (Verdict::Unverified, votes),
        };
    }
    if votes.direct >= MIN_VOTES && votes.direct > 2 * votes.mirrored {
        // The app mirrors all of its windows or none, so in one that is known to, a few
        // words that lie right are chance.
        let chance = small_libreoffice(window) && app_is_mirrored(window);
        let verdict = if chance {
            Verdict::Unverified
        } else {
            Verdict::Trusted
        };
        return (verdict, votes);
    }
    // Some Arabic windows of LibreOffice are half in English, so one line is enough there.
    // The names count too: a short "Yes" and "No" are often not read from the screen.
    let some_arabic = || {
        let read = ocr.iter().map(|l| l.text.as_str());
        let named = nodes.iter().skip(1).map(|n| n.name.as_str());
        read.chain(named).any(|t| text::arabic_share(t) >= 0.5)
    };
    if looks_rtl(window, ocr) || small_libreoffice(window) && (votes.mirrored > 0 || some_arabic())
    {
        (Verdict::Unverified, votes)
    } else {
        (Verdict::Trusted, votes)
    }
}

/// The windows LibreOffice draws itself start with this class name. Its file dialogs are
/// drawn by Windows and are never mirrored by the app.
const LIBREOFFICE_CLASS: &str = "SAL";

/// For a small LibreOffice dialog whose own text doesn't settle [`check`]: mirrored, when
/// another of the app's windows has shown lately that it is. The app mirrors all of its
/// windows or none, and a new language needs a restart.
pub fn from_the_app(window: &WindowInfo, votes: Votes) -> Option<Verdict> {
    let against = votes.direct >= MIN_VOTES || votes.direct > votes.mirrored;
    if against || !window.class_name.starts_with(LIBREOFFICE_CLASS) {
        return None;
    }
    if !app_is_mirrored(window) {
        return None;
    }
    mirror_line(window).map(|axis| Verdict::Mirrored { axis })
}

/// Whether the app's windows have lately shown by their text that they are mirrored.
fn app_is_mirrored(window: &WindowInfo) -> bool {
    let Ok(guard) = CACHE.lock() else {
        return false;
    };
    let mut sure = guard
        .iter()
        .flat_map(HashMap::values)
        .filter(|c| c.process_id == window.process_id && c.sure && c.at.elapsed() < CACHE_TTL)
        .peekable();
    // One window that is surely not mirrored is enough to doubt the rest.
    sure.peek().is_some() && sure.all(|c| c.axis_from_line.is_some())
}

/// Flips mirrored rectangles in place. The window itself, the title bar (drawn
/// by Windows), open menus ([`popups::place`] moves those) and elements whose text OCR
/// found exactly where they say stay put, unless they would lie [`on_another`] there. In a
/// small LibreOffice window everything turns: a word there lies right by chance.
pub fn apply(window: &WindowInfo, nodes: &mut [UiNode], ocr: &[OcrLine], axis: f64) {
    let scale = if window.scale > 0.0 {
        window.scale
    } else {
        1.0
    };
    let direct = if small_libreoffice(window) {
        Vec::new()
    } else {
        count(nodes, ocr, axis, scale).1
    };
    let system = system_drawn(nodes);
    let in_menu = popups::under_menu_item(nodes);
    for i in 1..nodes.len() {
        if system[i] || in_menu[i] || direct.contains(&i) || nodes[i].rect.is_empty() {
            continue;
        }
        nodes[i].rect = mirror(&nodes[i].rect, axis);
    }
    // The text was another control's: "Left:" also reads in the list "Right and left",
    // which is drawn where the field Left says it is.
    let wrong: Vec<usize> = direct
        .iter()
        .copied()
        .filter(|&i| !system[i] && !in_menu[i])
        .filter(|&i| {
            on_another(nodes, i, &nodes[i].rect, &direct)
                && !on_another(nodes, i, &mirror(&nodes[i].rect, axis), &direct)
        })
        .collect();
    for i in wrong {
        nodes[i].rect = mirror(&nodes[i].rect, axis);
    }
}

/// Control types that hold others, so lying over them says nothing.
const HOLDERS: &[&str] = &[
    "Window",
    "Pane",
    "Group",
    "Document",
    "List",
    "Tree",
    "Table",
    "DataGrid",
    "Tab",
    "ToolBar",
    "MenuBar",
    "StatusBar",
    "TitleBar",
    "Custom",
];

/// Whether node `i`, placed at `rect`, would lie on a control that is neither around nor
/// inside it. Those in `unsure` don't count.
fn on_another(nodes: &[UiNode], i: usize, rect: &Rect, unsure: &[usize]) -> bool {
    let above = |mut k: usize, top: usize| {
        while let Some(p) = nodes[k].parent.filter(|&p| p < k) {
            if p == top {
                return true;
            }
            k = p;
        }
        false
    };
    (1..nodes.len()).any(|k| {
        let n = &nodes[k];
        k != i
            && !n.offscreen
            && !n.rect.is_empty()
            && !HOLDERS.contains(&n.control_type.as_str())
            && !unsure.contains(&k)
            && 10 * n.rect.intersection(rect).area() >= 3 * n.rect.area().min(rect.area())
            && !above(i, k)
            && !above(k, i)
    })
}

/// Shows the controls of a small mirrored LibreOffice window that the app marks as hidden
/// only because the place it reports for them is outside the window. `told` holds the boxes
/// as reported; [`apply`] has turned the nodes. One that would lie on a control in view
/// stays hidden: it may be hidden for a reason.
pub fn show_turned_into_view(window: &WindowInfo, nodes: &mut [UiNode], told: &[Rect]) {
    if !small_libreoffice(window) {
        return;
    }
    let outside = |r: &Rect| {
        let (x, _) = r.center();
        x < f64::from(window.rect.left) || x >= f64::from(window.rect.right)
    };
    let system = system_drawn(nodes);
    let in_menu = popups::under_menu_item(nodes);
    let back: Vec<usize> = (1..nodes.len())
        .filter(|&i| {
            let n = &nodes[i];
            n.offscreen
                && !system[i]
                && !in_menu[i]
                && !told[i].is_empty()
                && outside(&told[i])
                && n.rect.fraction_inside(&window.rect) >= 0.9
                // Password boxes always come back, so they are painted over.
                && (n.is_password || !on_another(nodes, i, &n.rect, &[]))
        })
        .collect();
    for i in back {
        nodes[i].offscreen = false;
    }
}

/// Hides the rows of a LibreOffice list that are scrolled out of it. The app says so of
/// most, but still calls a few shown that would lie below the list, on the buttons there.
pub fn hide_scrolled_rows(window: &WindowInfo, nodes: &mut [UiNode]) {
    if !window.class_name.starts_with(LIBREOFFICE_CLASS) {
        return;
    }
    // The box of the list or tree each node is in, the nearest one.
    let mut list: Vec<Option<Rect>> = vec![None; nodes.len()];
    for i in 1..nodes.len() {
        let Some(p) = nodes[i].parent.filter(|&p| p < i) else {
            continue;
        };
        let holds = matches!(nodes[p].control_type.as_str(), "List" | "Tree");
        list[i] = if holds && !nodes[p].rect.is_empty() {
            Some(nodes[p].rect)
        } else {
            list[p]
        };
        let (_, y) = nodes[i].rect.center();
        // Password boxes stay, so they are always painted over.
        if !nodes[i].is_password
            && list[i].is_some_and(|l| y < f64::from(l.top) || y >= f64::from(l.bottom))
        {
            nodes[i].offscreen = true;
        }
    }
}

/// Recent verdicts per window, so a quick re-read without OCR (the check just
/// before pointing) applies the same correction.
struct Cached {
    /// When the read it comes from began.
    taken: Instant,
    process_id: u32,
    /// Axis relative to the window's [`mirror_line`], so it follows a moved window.
    axis_from_line: Option<f64>,
    trusted: bool,
    /// Text on the screen showed which way the boxes are, and it wasn't only assumed.
    sure: bool,
    at: Instant,
}

static CACHE: Mutex<Option<HashMap<u64, Cached>>> = Mutex::new(None);
const CACHE_TTL: Duration = Duration::from_secs(600);

#[cfg(test)]
pub fn remember(window: &WindowInfo, verdict: Verdict, votes: Votes) {
    remember_from(Instant::now(), window, verdict, votes);
}

/// Keeps the verdict of a read begun at `taken`, unless a later one is known: reads of a
/// window that is being watched can overlap.
pub fn remember_from(taken: Instant, window: &WindowInfo, verdict: Verdict, votes: Votes) {
    let Ok(mut guard) = CACHE.lock() else { return };
    let map = guard.get_or_insert_with(HashMap::new);
    map.retain(|_, c| c.at.elapsed() < CACHE_TTL);
    let later = |c: &Cached| c.process_id == window.process_id && c.taken > taken;
    if map.get(&window.handle).is_some_and(later) {
        return;
    }
    map.insert(
        window.handle,
        Cached {
            taken,
            process_id: window.process_id,
            axis_from_line: match verdict {
                Verdict::Mirrored { axis } => mirror_line(window).map(|line| axis - line),
                _ => None,
            },
            trusted: verdict == Verdict::Trusted,
            sure: match verdict {
                Verdict::Mirrored { .. } => votes.mirrored >= MIN_VOTES,
                Verdict::Trusted => votes.direct >= MIN_VOTES,
                Verdict::Unverified => false,
            },
            at: Instant::now(),
        },
    );
}

/// Whether [`recall`] has a mirrored verdict for this window: a quick look first, without
/// asking the OS about the window.
pub fn known_mirrored(handle: u64) -> bool {
    let guard = CACHE.lock().ok();
    let cached = guard.as_ref().and_then(|g| g.as_ref()?.get(&handle));
    cached.is_some_and(|c| c.axis_from_line.is_some() && c.at.elapsed() < CACHE_TTL)
}

/// Whether the text in this window has shown lately which way its boxes are.
pub fn known_for_sure(handle: u64) -> bool {
    let guard = CACHE.lock().ok();
    let cached = guard.as_ref().and_then(|g| g.as_ref()?.get(&handle));
    cached.is_some_and(|c| c.sure && c.at.elapsed() < CACHE_TTL)
}

/// The last verdict for this window, if recent.
pub fn recall(window: &WindowInfo) -> Option<Verdict> {
    let guard = CACHE.lock().ok()?;
    let c = guard.as_ref()?.get(&window.handle)?;
    if c.process_id != window.process_id || c.at.elapsed() >= CACHE_TTL {
        return None;
    }
    Some(match c.axis_from_line {
        Some(a) => match mirror_line(window) {
            Some(line) => Verdict::Mirrored { axis: a + line },
            None => Verdict::Unverified,
        },
        None if c.trusted => Verdict::Trusted,
        None => Verdict::Unverified,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::see::types::OcrWord;

    pub(crate) fn win(rtl_layout: bool) -> WindowInfo {
        WindowInfo {
            handle: 99,
            process_id: 5,
            process_name: "soffice.bin".into(),
            title: "Calc".into(),
            class_name: "SALFRAME".into(),
            owner_title: String::new(),
            owner_rect: None,
            rect: Rect::from_xywh(0, 0, 1920, 1040),
            scale: 1.0,
            rtl_layout,
            minimized: false,
            elevated_above_us: Some(false),
        }
    }

    #[test]
    fn the_picture_taken_last_has_the_last_word() {
        let mut w = win(false);
        w.handle = 6301;
        let votes = Votes {
            direct: 9,
            mirrored: 0,
        };
        let early = Instant::now();
        let late = early + Duration::from_millis(5);
        remember_from(late, &w, Verdict::Trusted, votes);
        remember_from(early, &w, Verdict::Unverified, Votes::default());
        assert_eq!(recall(&w), Some(Verdict::Trusted));
    }

    fn node(t: &str, name: &str, r: Rect, parent: Option<usize>) -> UiNode {
        UiNode {
            control_type: t.into(),
            name: name.into(),
            rect: r,
            enabled: true,
            depth: u32::from(parent.is_some()),
            parent,
            ..Default::default()
        }
    }

    fn line(words: &[(&str, Rect)]) -> OcrLine {
        let words: Vec<OcrWord> = words
            .iter()
            .map(|(t, r)| OcrWord {
                text: (*t).into(),
                rect: *r,
            })
            .collect();
        OcrLine {
            text: words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            rect: words.iter().fold(Rect::default(), |a, w| a.union(&w.rect)),
            words,
            engine: "ar-SA".into(),
            rtl: true,
        }
    }

    /// Arabic Calc menu: the tree says left to right, the screen shows right to left.
    pub(crate) fn mirrored_calc() -> (Vec<UiNode>, Vec<OcrLine>) {
        let names = ["ملف", "تحرير", "عرض", "إدراج", "تنسيق"];
        let mut nodes = vec![node(
            "Window",
            "Calc",
            Rect::from_xywh(0, 0, 1920, 1040),
            None,
        )];
        nodes.push(node(
            "TitleBar",
            "",
            Rect::from_xywh(0, 0, 1920, 30),
            Some(0),
        ));
        nodes.push(node(
            "Button",
            "إغلاق",
            Rect::from_xywh(1874, 0, 46, 30),
            Some(1),
        ));
        let mut words = Vec::new();
        for (k, n) in names.iter().enumerate() {
            let x = 10 + k as i32 * 60;
            nodes.push(node("MenuItem", n, Rect::from_xywh(x, 35, 50, 20), Some(0)));
            // Drawn mirrored across the window: 1920 - x - 50.
            words.push((*n, Rect::from_xywh(1920 - x - 50 + 5, 38, 25, 14)));
        }
        // Bold: an icon, no text; reported at x=300, drawn near x=1620.
        nodes.push(node(
            "Button",
            "غامق",
            Rect::from_xywh(290, 70, 24, 24),
            Some(0),
        ));
        // OCR often splits a menu bar into several lines.
        let ocr = words.iter().map(|w| line(&[*w])).collect();
        (nodes, ocr)
    }

    #[test]
    fn detects_and_fixes_mirrored_geometry() {
        let w = win(false);
        let (mut nodes, ocr) = mirrored_calc();
        let (verdict, votes) = check(&w, &nodes, &ocr);
        assert_eq!(votes.mirrored, 5);
        let Verdict::Mirrored { axis } = verdict else {
            panic!("{verdict:?}")
        };
        // The window's centre, although the text sits off-centre in its boxes.
        assert_eq!(axis, 960.0);
        apply(&w, &mut nodes, &ocr, axis);
        // Bold moves to the right side, near x=1620.
        let bold = nodes.iter().find(|n| n.name == "غامق").unwrap();
        assert!((bold.rect.left - 1606).abs() <= 6, "{:?}", bold.rect);
        // The title bar's close button is drawn by Windows: unchanged.
        let close = nodes.iter().find(|n| n.name == "إغلاق").unwrap();
        assert_eq!(close.rect, Rect::from_xywh(1874, 0, 46, 30));
        // After the fix, the menu items sit on their text.
        let (again, votes) = check(&w, &nodes, &ocr);
        assert_eq!(again, Verdict::Trusted);
        assert_eq!(votes.direct, 5);
    }

    /// Writer's Page Style window in Arabic, by the numbers. The margin "Left:" reports the
    /// place where the list "Right and left" is drawn.
    #[test]
    fn a_field_is_not_left_on_the_control_that_holds_its_name() {
        let w = win(false);
        let (mut nodes, mut ocr) = mirrored_calc();
        let left_label = nodes.len();
        nodes.push(node(
            "Text",
            "يسار:",
            Rect::new(698, 473, 755, 495),
            Some(0),
        ));
        nodes.push(node(
            "Spinner",
            "يسار:",
            Rect::new(761, 473, 867, 495),
            Some(0),
        ));
        nodes.push(node(
            "Edit",
            "تخطيط الصفحة:",
            Rect::new(1113, 473, 1289, 496),
            Some(0),
        ));
        // Calc's Insert Function: the field reports the place of its own label.
        nodes.push(node(
            "Text",
            "نتيجة الدالة:",
            Rect::new(844, 247, 918, 269),
            Some(0),
        ));
        nodes.push(node(
            "Edit",
            "نتيجة الدالة:",
            Rect::new(923, 247, 1076, 269),
            Some(0),
        ));
        ocr.push(line(&[
            ("نتيجة", Rect::new(1045, 251, 1074, 265)),
            ("الدالة:", Rect::new(1006, 251, 1042, 265)),
        ]));
        // A field with a list around it, as LibreOffice nests them: no other control.
        nodes.push(node(
            "ComboBox",
            "Find",
            Rect::new(400, 200, 600, 224),
            Some(0),
        ));
        nodes.push(node(
            "Edit",
            "Find",
            Rect::new(402, 201, 580, 223),
            Some(left_label + 5),
        ));
        ocr.push(line(&[
            ("يمين", Rect::new(775, 480, 805, 493)),
            ("و", Rect::new(768, 480, 773, 493)),
            ("يسار", Rect::new(747, 480, 765, 493)),
        ]));
        ocr.push(line(&[("Find", Rect::new(410, 204, 440, 220))]));
        let (_, votes) = check(&w, &nodes, &ocr);
        assert!(votes.direct >= 3, "the word fooled the count: {votes:?}");
        apply(&w, &mut nodes, &ocr, 960.0);
        let at = |i: usize| nodes[left_label + i].rect;
        assert_eq!(at(0), Rect::new(1165, 473, 1222, 495));
        assert_eq!(at(1), Rect::new(1053, 473, 1159, 495));
        assert_eq!(at(2), Rect::new(631, 473, 807, 496));
        assert_eq!(at(3), Rect::new(1002, 247, 1076, 269));
        assert_eq!(at(4), Rect::new(844, 247, 997, 269));
        // Text where they say, and nothing else there: these stay.
        assert_eq!(at(5), Rect::new(400, 200, 600, 224));
        assert_eq!(at(6), Rect::new(402, 201, 580, 223));
    }

    #[test]
    fn native_arabic_app_is_trusted() {
        // Notepad in Arabic: the tree already reports the drawn positions.
        let w = win(true);
        let (mut nodes, ocr) = mirrored_calc();
        let axis = 960.0;
        for n in nodes.iter_mut().skip(3) {
            n.rect = mirror(&n.rect, axis);
        }
        let (verdict, votes) = check(&w, &nodes, &ocr);
        assert_eq!(verdict, Verdict::Trusted);
        assert_eq!(votes.mirrored, 0);
    }

    #[test]
    fn rtl_window_without_evidence_is_unverified() {
        let w = win(true);
        let (nodes, _) = mirrored_calc();
        let (verdict, _) = check(&w, &nodes, &[]);
        assert_eq!(verdict, Verdict::Unverified);
        // A left-to-right window without evidence keeps today's behaviour.
        let (verdict, _) = check(&win(false), &nodes, &[]);
        assert_eq!(verdict, Verdict::Trusted);
    }

    #[test]
    fn mixed_evidence_is_unverified() {
        let w = win(false);
        let (mut nodes, mut ocr) = mirrored_calc();
        // Three more items whose text is exactly where the tree says.
        for (k, n) in ["Sheet", "Data", "Tools"].iter().enumerate() {
            let r = Rect::from_xywh(400 + k as i32 * 80, 35, 60, 20);
            nodes.push(node("MenuItem", n, r, Some(0)));
            ocr.push(line(&[(n, Rect::from_xywh(r.left + 5, 38, 50, 14))]));
        }
        let (verdict, votes) = check(&w, &nodes, &ocr);
        assert_eq!(
            votes,
            Votes {
                direct: 3,
                mirrored: 5
            }
        );
        assert_eq!(verdict, Verdict::Unverified);
    }

    #[test]
    fn a_small_dialog_goes_by_the_rest_of_the_app() {
        let window = |process_id, handle, class: &str| WindowInfo {
            handle,
            process_id,
            class_name: class.into(),
            ..win(false)
        };
        let of = |direct, mirrored| Votes { direct, mirrored };
        let dialog = window(6201, 6202, "SALSUBFRAME");
        assert_eq!(from_the_app(&dialog, of(1, 1)), None, "nothing known yet");

        let main = window(6201, 6203, "SALFRAME");
        let mirrored = Verdict::Mirrored { axis: 960.0 };
        remember(&main, mirrored, of(0, 11));
        assert_eq!(from_the_app(&dialog, of(1, 1)), Some(mirrored));
        assert_eq!(from_the_app(&dialog, of(0, 0)), Some(mirrored));
        // Its own text says otherwise.
        assert_eq!(from_the_app(&dialog, of(1, 0)), None);
        assert_eq!(from_the_app(&dialog, of(3, 3)), None);
        // Another app, and a dialog drawn by Windows.
        let other = window(6204, 6202, "SALSUBFRAME");
        assert_eq!(from_the_app(&other, of(0, 0)), None);
        assert_eq!(from_the_app(&window(6201, 6205, "#32770"), of(0, 0)), None);
        // What was only assumed proves nothing about a third window.
        let first = window(6206, 6207, "SALFRAME");
        remember(&first, mirrored, of(0, 1));
        assert!(known_mirrored(6207) && !known_for_sure(6207));
        assert_eq!(
            from_the_app(&window(6206, 6208, "SALSUBFRAME"), of(0, 0)),
            None
        );
        // Two windows that disagree.
        remember(&window(6201, 6209, "SALFRAME"), Verdict::Trusted, of(5, 0));
        assert_eq!(from_the_app(&dialog, of(0, 0)), None);
    }

    /// Calc's Find and Replace in Arabic with its options open, by the numbers, `moved` to
    /// the side. It opens 8 px left of the main window's middle.
    fn off_centre_dialog(moved: i32) -> (WindowInfo, Vec<UiNode>, Vec<OcrLine>, Vec<Rect>) {
        let window = WindowInfo {
            handle: 4343,
            title: "جد واستبدل".into(),
            class_name: "SALSUBFRAME".into(),
            owner_title: "LibreOffice Calc".into(),
            owner_rect: Some(Rect::new(0, 0, 1920, 1032)),
            rect: Rect::new(649 + moved, 300, 1255 + moved, 770),
            ..win(false)
        };
        // Where the controls are drawn.
        let places = [
            ("ابحث عن الكل", Rect::new(1132, 486, 1236, 516)),
            ("ابحث عن السابق", Rect::new(1016, 486, 1120, 516)),
            ("استبدل", Rect::new(784, 486, 888, 516)),
            ("استبدل الكل", Rect::new(668, 486, 772, 516)),
            ("أغلق", Rect::new(663, 726, 748, 756)),
        ];
        let mut nodes = vec![node("Window", "جد واستبدل", window.rect, None)];
        let mut ocr = Vec::new();
        let mut drawn = Vec::new();
        for (name, at) in places {
            let r = Rect::new(at.left + moved, at.top, at.right + moved, at.bottom);
            nodes.push(node("Button", name, mirror(&r, 960.0), Some(0)));
            drawn.push(r);
            let mut right = r.right - 20;
            let words: Vec<_> = name
                .split(' ')
                .map(|w| {
                    right -= 24;
                    (w, Rect::new(right, r.top + 10, right + 20, r.top + 22))
                })
                .collect();
            ocr.push(line(&words));
        }
        (window, nodes, ocr, drawn)
    }

    #[test]
    fn a_small_window_is_turned_around_the_middle_of_its_main_window() {
        for moved in [0, 60, -100] {
            let (w, mut nodes, ocr, drawn) = off_centre_dialog(moved);
            let (verdict, votes) = check(&w, &nodes, &ocr);
            assert_eq!(verdict, Verdict::Mirrored { axis: 960.0 }, "{votes:?}");
            apply(&w, &mut nodes, &ocr, 960.0);
            let found: Vec<_> = nodes[1..].iter().map(|n| n.rect).collect();
            assert_eq!(found, drawn, "moved by {moved}");
        }
    }

    #[test]
    fn controls_hidden_by_moving_a_small_window_are_shown() {
        // Moved 100 to the left, LibreOffice hides Replace All: it reports the button to
        // the right of the window. A control hidden inside the window stays hidden.
        let (w, mut nodes, ocr, drawn) = off_centre_dialog(-100);
        nodes[4].offscreen = true;
        let inside = Rect::new(900, 340, 1000, 360);
        nodes.push(node("Button", "مخفي", inside, Some(0)));
        // On Close once turned, and outside the window even then.
        nodes.push(node("Button", "تحت", mirror(&drawn[4], 960.0), Some(0)));
        nodes.push(node(
            "Button",
            "بعيد",
            Rect::new(1700, 340, 1800, 360),
            Some(0),
        ));
        for n in &mut nodes[6..] {
            n.offscreen = true;
        }
        let told: Vec<_> = nodes.iter().map(|n| n.rect).collect();
        apply(&w, &mut nodes, &ocr, 960.0);
        let turned = nodes.clone();
        show_turned_into_view(&w, &mut nodes, &told);
        let hidden: Vec<_> = (0..nodes.len()).filter(|&i| nodes[i].offscreen).collect();
        assert_eq!(hidden, [6, 7, 8]);
        assert_eq!(nodes[4].rect, drawn[3]);
        // A main window hides nothing this way.
        let mut nodes = turned.clone();
        let main = WindowInfo {
            owner_title: String::new(),
            owner_rect: None,
            ..w
        };
        show_turned_into_view(&main, &mut nodes, &told);
        assert_eq!(nodes, turned);
    }

    #[test]
    fn rows_scrolled_out_of_a_list_do_not_lie_on_the_buttons_below() {
        // Writer's Attributes window as measured: the list ends at 771, and LibreOffice
        // calls the rows down to 845 shown. Two of them lie on OK.
        let row = |name, top| {
            let r = Rect::new(702, top, 983, top + 19);
            node("CheckBox", name, r, Some(1))
        };
        let before = vec![
            node("Window", "Attributes", Rect::new(693, 502, 1011, 832), None),
            node("List", "", Rect::new(702, 541, 1002, 771), Some(0)),
            row("Position", 541),
            row("Rotation", 750),
            row("Shadow", 769),
            row("Spacing", 788),
            row("Strikethrough", 807),
            node("Button", "OK", Rect::new(821, 788, 906, 818), Some(0)),
        ];
        let hidden = |class: &str| {
            let w = WindowInfo {
                class_name: class.into(),
                ..win(false)
            };
            let mut nodes = before.clone();
            hide_scrolled_rows(&w, &mut nodes);
            let hidden = (0..nodes.len()).filter(|&i| nodes[i].offscreen);
            hidden.collect::<Vec<_>>()
        };
        assert_eq!(hidden("SALSUBFRAME"), [4, 5, 6]);
        assert_eq!(hidden("Notepad"), [0; 0]);
    }

    #[test]
    fn a_small_window_moved_after_the_check_keeps_its_line() {
        let (mut w, nodes, ocr, _) = off_centre_dialog(0);
        let (verdict, votes) = check(&w, &nodes, &ocr);
        remember(&w, verdict, votes);
        w.rect = Rect::new(709, 300, 1315, 770);
        assert_eq!(recall(&w), Some(Verdict::Mirrored { axis: 960.0 }));
        // The main window moved too.
        w.owner_rect = Some(Rect::new(100, 0, 1500, 900));
        assert_eq!(recall(&w), Some(Verdict::Mirrored { axis: 800.0 }));
        w.owner_rect = None;
        assert_eq!(recall(&w), Some(Verdict::Unverified));
    }

    #[test]
    fn a_small_window_whose_line_is_not_known_is_not_used() {
        // No main window to go by.
        let (mut w, nodes, ocr, _) = off_centre_dialog(0);
        w.owner_rect = None;
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Unverified);
        w.handle = 4344;
        w.process_id = 4345;
        let main = WindowInfo {
            handle: 4346,
            process_id: 4345,
            ..win(false)
        };
        let mirrored = Verdict::Mirrored { axis: 960.0 };
        let votes = Votes {
            direct: 0,
            mirrored: 9,
        };
        remember(&main, mirrored, votes);
        assert_eq!(from_the_app(&w, Votes::default()), None);
        w.owner_rect = Some(main.rect);
        assert_eq!(from_the_app(&w, Votes::default()), Some(mirrored));
        // The text says another line: the boxes are turned around its own middle.
        let (w, mut nodes, ocr, drawn) = off_centre_dialog(60);
        for (n, r) in nodes[1..].iter_mut().zip(&drawn) {
            n.rect = mirror(r, w.rect.center().0);
        }
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Unverified);
        assert!(
            !line_fits(&w, &nodes, &ocr),
            "so the rest of the app can't settle it"
        );
    }

    /// Calc's Protect Sheet: mostly English in an Arabic LibreOffice.
    #[test]
    fn a_small_window_that_is_half_english_is_not_simply_trusted() {
        let (mut w, nodes, ocr, _) = off_centre_dialog(60);
        w.process_id = 4350;
        w.handle = 4351;
        let english = line(&[("Select", Rect::new(1000, 600, 1040, 612))]);
        let one = [english.clone(), ocr[4].clone()];
        assert!(!looks_rtl(&w, &one));
        assert_eq!(check(&w, &nodes[..1], &one).0, Verdict::Unverified);
        assert_eq!(check(&w, &nodes[..1], &[english]).0, Verdict::Trusted);
    }

    /// Calc's question before deleting a sheet, by the numbers: Arabic buttons, no Arabic read.
    #[test]
    fn arabic_names_are_enough_to_doubt_a_small_window() {
        let w = WindowInfo {
            handle: 4371,
            process_id: 4370,
            class_name: "SALSUBFRAME".into(),
            owner_title: "LibreOffice Calc".into(),
            owner_rect: Some(Rect::new(0, 0, 1920, 1032)),
            rect: Rect::new(796, 443, 1122, 581),
            ..win(false)
        };
        let question = "Are you sure you want to delete the selected sheet?";
        let mut nodes = vec![node("Window", "التأكيد", w.rect, None)];
        for (kind, name, r) in [
            ("Edit", question, Rect::new(846, 479, 1116, 495)),
            ("Button", "نعم", Rect::new(935, 540, 1020, 570)),
            ("Button", "لا", Rect::new(1026, 540, 1111, 570)),
        ] {
            nodes.push(node(kind, name, r, Some(0)));
        }
        let ocr = [
            line(&[("usi-Lll", Rect::new(806, 450, 836, 464))]),
            line(&[(question, Rect::new(802, 483, 1072, 496))]),
            line(&[("concz", Rect::new(808, 541, 983, 570))]),
        ];
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Unverified);
        for n in &mut nodes[2..] {
            n.name = "OK".into();
        }
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Trusted);
    }

    #[test]
    fn chance_words_do_not_make_a_small_window_of_a_mirrored_app_trusted() {
        let (mut w, mut nodes, ocr, drawn) = off_centre_dialog(0);
        w.process_id = 4360;
        w.handle = 4361;
        for (n, r) in nodes[1..].iter_mut().zip(&drawn) {
            n.rect = *r;
        }
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Trusted);
        let main = WindowInfo {
            handle: 4362,
            process_id: 4360,
            ..win(false)
        };
        let votes = Votes {
            direct: 0,
            mirrored: 9,
        };
        remember(&main, Verdict::Mirrored { axis: 960.0 }, votes);
        assert_eq!(check(&w, &nodes, &ocr).0, Verdict::Unverified);
    }

    #[test]
    fn a_word_that_lies_right_by_chance_leaves_no_box_behind() {
        let (w, mut nodes, mut ocr, drawn) = off_centre_dialog(0);
        // A button's name also reads where its box is reported.
        let told = nodes[5].rect;
        ocr.push(line(&[("أغلق", told)]));
        apply(&w, &mut nodes, &ocr, 960.0);
        assert_eq!(nodes[5].rect, drawn[4]);
    }

    #[test]
    fn arabic_text_in_an_english_app_is_not_rtl() {
        let w = win(false);
        let ocr = vec![
            line(&[("File", Rect::from_xywh(0, 0, 30, 14))]),
            line(&[("Edit", Rect::from_xywh(40, 0, 30, 14))]),
            line(&[("مرحبا", Rect::from_xywh(0, 100, 50, 14))]),
        ];
        assert!(!looks_rtl(&w, &ocr));
        let (_, arabic) = mirrored_calc();
        assert!(looks_rtl(&w, &arabic));
    }

    #[test]
    fn cache_follows_a_moved_window() {
        let mut w = win(false);
        w.handle = 4242;
        remember(&w, Verdict::Mirrored { axis: 960.0 }, Votes::default());
        w.rect = Rect::from_xywh(100, 0, 1920, 1040);
        assert_eq!(recall(&w), Some(Verdict::Mirrored { axis: 1060.0 }));
        w.process_id = 6;
        assert_eq!(recall(&w), None);
    }
}
