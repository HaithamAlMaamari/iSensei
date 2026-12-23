//! Is the control the brain chose still where it was? Pure functions, tested anywhere.
//!
//! Models take seconds. In that time the user may move the window, scroll, switch
//! apps or close a dialog. Pointing at where a control used to be is a wrong point,
//! which is worse than no point, so the rectangle is checked again just before the
//! pointer flies.

use crate::see::types::{Candidate, Rect, Snapshot, Source, UiNode, WindowInfo};

/// What the brain chose, as the flow knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub name: String,
    pub control_type: String,
    /// Physical screen pixels, from the first read.
    pub rect: Rect,
    /// Where it came from, when it was a numbered candidate.
    pub source: Option<Source>,
}

impl Chosen {
    pub fn from_candidate(c: &Candidate) -> Self {
        Self {
            name: c.name.clone(),
            control_type: c.control_type.clone(),
            rect: c.rect,
            source: Some(c.source),
        }
    }
}

/// Result of the check.
#[derive(Debug, Clone, PartialEq)]
pub enum Recheck {
    /// Still there. The rectangle may have moved with its window; use this one.
    Here(Rect),
    /// Not safe to point. The reason is a short code for the UI and bug reports.
    Changed(&'static str),
}

/// Smallest overlap with the old rectangle for a control found again by name and type.
const SAME_NAME_IOU: f64 = 0.5;
/// Overlap needed when the name differs (the name may have come from OCR).
const SAME_PLACE_IOU: f64 = 0.8;
/// Window size change (pixels) that still counts as "the same layout".
const SIZE_SLACK: i32 = 2;

/// Checks `chosen` against a fresh read of the same window.
///
/// - `before`: the window as first read, with the `menus` open over it then.
/// - `after`: a fresh read of that window (accessibility tree only is enough).
/// - `foreground`: the app window in front now, when it could be told.
pub fn recheck(
    before: &WindowInfo,
    menus: &[Rect],
    chosen: &Chosen,
    after: &Snapshot,
    foreground: Option<u64>,
) -> Recheck {
    let Some(now) = after.window.as_ref() else {
        return Recheck::Changed("window_gone");
    };
    if now.handle != before.handle {
        return Recheck::Changed("window_gone");
    }
    if now.minimized {
        return Recheck::Changed("minimized");
    }
    if foreground.is_some_and(|h| h != before.handle) {
        return Recheck::Changed("not_in_front");
    }

    let dx = now.rect.left - before.rect.left;
    let dy = now.rect.top - before.rect.top;
    let same_size = (now.rect.width() - before.rect.width()).abs() <= SIZE_SLACK
        && (now.rect.height() - before.rect.height()).abs() <= SIZE_SLACK;
    // Where the control should be now if only the window moved.
    let expected = shift(chosen.rect, dx, dy);

    // Prefer the accessibility tree: it says where the control really is now.
    let view = after.view();
    if let Some(found) = find_again(chosen, &expected, &after.nodes, &view) {
        return inside_window(found, &view);
    }

    let tree_read = after.nodes.len() > 1;
    let from_tree = chosen.source == Some(Source::Uia);
    if from_tree && tree_read {
        // The tree was read and the control is not in it any more.
        return Recheck::Changed("control_gone");
    }
    // Text in a menu that has closed, or now behind one that has opened.
    let was_in = menus.iter().map(|m| shift(*m, dx, dy));
    let menu_over = |r: Rect| expected.fraction_inside(&r) >= 0.5;
    if was_in.clone().any(menu_over) != after.menus.iter().copied().any(menu_over) {
        return Recheck::Changed("control_gone");
    }
    // Text-only targets (OCR) or no tree now: trust the window geometry alone,
    // and only when the layout cannot have reflowed.
    if same_size {
        inside_window(expected, &view)
    } else {
        Recheck::Changed("window_resized")
    }
}

fn shift(r: Rect, dx: i32, dy: i32) -> Rect {
    Rect::new(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy)
}

fn inside_window(r: Rect, window: &Rect) -> Recheck {
    let clipped = r.intersection(window);
    if r.is_empty() || clipped.is_empty() || r.fraction_inside(window) < 0.5 {
        Recheck::Changed("off_window")
    } else {
        Recheck::Here(clipped)
    }
}

pub(super) fn same_text(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// The node that is the chosen control now: same type and same name near the
/// expected place, or same type almost exactly in the expected place.
fn find_again(chosen: &Chosen, expected: &Rect, nodes: &[UiNode], window: &Rect) -> Option<Rect> {
    let mut best: Option<(f64, Rect)> = None;
    for n in nodes.iter().skip(1) {
        if n.offscreen || n.control_type != chosen.control_type {
            continue;
        }
        let r = n.rect.intersection(window);
        if r.is_empty() {
            continue;
        }
        let iou = r.iou(expected);
        let ok = if same_text(&n.name, &chosen.name) {
            iou >= SAME_NAME_IOU
        } else {
            iou >= SAME_PLACE_IOU
        };
        if ok && best.is_none_or(|(b, _)| iou > b) {
            best = Some((iou, r));
        }
    }
    best.map(|(_, r)| r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::see::types::{Status, Timings};

    fn window(x: i32, y: i32, w: i32, h: i32) -> WindowInfo {
        WindowInfo {
            handle: 7,
            process_id: 1,
            process_name: "scalc.exe".into(),
            title: "Untitled 1 - LibreOffice Calc".into(),
            class_name: "SALFRAME".into(),
            owner_title: String::new(),
            owner_rect: None,
            rect: Rect::from_xywh(x, y, w, h),
            scale: 1.0,
            rtl_layout: false,
            minimized: false,
            elevated_above_us: Some(false),
        }
    }

    fn node(t: &str, name: &str, r: Rect) -> UiNode {
        UiNode {
            control_type: t.into(),
            name: name.into(),
            rect: r,
            enabled: true,
            depth: 1,
            parent: Some(0),
            ..Default::default()
        }
    }

    fn snap(w: WindowInfo, nodes: Vec<UiNode>) -> Snapshot {
        let mut all = vec![node("Window", "Calc", w.rect)];
        all.extend(nodes);
        Snapshot {
            platform: "fake",
            status: Status::Ok,
            window: Some(w),
            menus: vec![],
            image: None,
            nodes: all,
            ocr_lines: vec![],
            candidates: vec![],
            warnings: vec![],
            ocr_languages: vec![],
            as_told: None,
            timings: Timings::default(),
        }
    }

    fn bold() -> Chosen {
        Chosen {
            name: "Bold".into(),
            control_type: "Button".into(),
            rect: Rect::from_xywh(150, 110, 30, 30),
            source: Some(Source::Uia),
        }
    }

    #[test]
    fn unchanged_window_points_at_same_rect() {
        let w = window(100, 100, 400, 300);
        let after = snap(w.clone(), vec![node("Button", "Bold", bold().rect)]);
        assert_eq!(
            recheck(&w, &[], &bold(), &after, Some(7)),
            Recheck::Here(bold().rect)
        );
    }

    #[test]
    fn a_menu_closing_past_the_edge_does_not_shift_the_point() {
        // The menu stuck out 40 px to the left and has closed since. Undo now sits
        // beside Bold; the window itself has not moved.
        let w = window(100, 100, 400, 300);
        let menu = [Rect::from_xywh(60, 120, 200, 150)];
        let undo = Rect::from_xywh(190, 110, 30, 30);
        let after = snap(
            w.clone(),
            vec![
                node("Button", "Undo", undo),
                node("Button", "Bold", bold().rect),
            ],
        );
        assert_eq!(
            recheck(&w, &menu, &bold(), &after, Some(7)),
            Recheck::Here(bold().rect)
        );
    }

    #[test]
    fn menu_text_needs_its_menu_still_open() {
        let w = window(100, 100, 400, 300);
        let menu = [Rect::from_xywh(60, 120, 200, 150)];
        // Past the window's edge, so only inside it while the menu is open.
        let row = Chosen {
            name: "Save as".into(),
            control_type: "Text".into(),
            rect: Rect::from_xywh(65, 150, 60, 20),
            source: Some(Source::Ocr),
        };
        let mut after = snap(w.clone(), vec![node("Button", "Bold", bold().rect)]);
        assert_eq!(
            recheck(&w, &menu, &row, &after, Some(7)),
            Recheck::Changed("control_gone")
        );
        after.menus = menu.to_vec();
        assert_eq!(
            recheck(&w, &menu, &row, &after, Some(7)),
            Recheck::Here(row.rect)
        );
        // Text beside the menu does not depend on it.
        let label = Chosen {
            rect: Rect::from_xywh(400, 300, 60, 20),
            ..row
        };
        after.menus.clear();
        assert_eq!(
            recheck(&w, &menu, &label, &after, Some(7)),
            Recheck::Here(label.rect)
        );
    }

    #[test]
    fn moved_window_follows_the_control() {
        let w = window(100, 100, 400, 300);
        let moved = window(300, 150, 400, 300);
        let now = Rect::from_xywh(350, 160, 30, 30);
        let after = snap(moved, vec![node("Button", "Bold", now)]);
        assert_eq!(
            recheck(&w, &[], &bold(), &after, Some(7)),
            Recheck::Here(now)
        );
    }

    #[test]
    fn control_gone_from_tree_is_not_pointed_at() {
        let w = window(100, 100, 400, 300);
        let after = snap(
            w.clone(),
            vec![node("Button", "Italic", Rect::from_xywh(400, 110, 30, 30))],
        );
        assert_eq!(
            recheck(&w, &[], &bold(), &after, Some(7)),
            Recheck::Changed("control_gone")
        );
    }

    #[test]
    fn same_place_other_name_still_counts() {
        // Name came from OCR; the tree has the button unnamed in the same place.
        let w = window(100, 100, 400, 300);
        let after = snap(w.clone(), vec![node("Button", "", bold().rect)]);
        assert_eq!(
            recheck(&w, &[], &bold(), &after, None),
            Recheck::Here(bold().rect)
        );
    }

    #[test]
    fn other_app_in_front_or_closed_or_minimised() {
        let w = window(100, 100, 400, 300);
        let after = snap(w.clone(), vec![node("Button", "Bold", bold().rect)]);
        assert_eq!(
            recheck(&w, &[], &bold(), &after, Some(99)),
            Recheck::Changed("not_in_front")
        );
        let mut gone = after.clone();
        gone.window = None;
        assert_eq!(
            recheck(&w, &[], &bold(), &gone, Some(7)),
            Recheck::Changed("window_gone")
        );
        let mut min = after.clone();
        min.window.as_mut().unwrap().minimized = true;
        assert_eq!(
            recheck(&w, &[], &bold(), &min, Some(7)),
            Recheck::Changed("minimized")
        );
    }

    #[test]
    fn text_target_uses_window_geometry() {
        let w = window(100, 100, 400, 300);
        let sheet = Chosen {
            name: "Sheet1".into(),
            control_type: "Text".into(),
            rect: Rect::from_xywh(110, 380, 30, 12),
            source: Some(Source::Ocr),
        };
        let moved = snap(window(120, 100, 400, 300), vec![]);
        assert_eq!(
            recheck(&w, &[], &sheet, &moved, Some(7)),
            Recheck::Here(Rect::from_xywh(130, 380, 30, 12))
        );
        let resized = snap(window(100, 100, 300, 300), vec![]);
        assert_eq!(
            recheck(&w, &[], &sheet, &resized, Some(7)),
            Recheck::Changed("window_resized")
        );
    }

    #[test]
    fn control_scrolled_out_of_window_is_refused() {
        let w = window(100, 100, 400, 300);
        let chosen = Chosen {
            source: Some(Source::Ocr),
            ..bold()
        };
        // Tree unreadable now and the target would sit outside the window.
        let mut c = chosen.clone();
        c.rect = Rect::from_xywh(90, 90, 8, 8);
        let after = snap(w.clone(), vec![]);
        assert_eq!(
            recheck(&w, &[], &c, &after, Some(7)),
            Recheck::Changed("off_window")
        );
    }
}
