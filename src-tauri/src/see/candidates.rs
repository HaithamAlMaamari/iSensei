//! Builds the numbered candidate list ("set of marks") the pointing step picks from.
//!
//! Inputs are plain: accessibility nodes and OCR lines for one window. The rules,
//! in order:
//! 1. Accessibility elements first (locator order: UI Automation, then text).
//!    Keep controls a person can act on, plus named labels, images and headers.
//!    Drop offscreen, tiny and structural elements, and labels that only repeat
//!    their own button's caption.
//! 2. Huge grids and lists (a spreadsheet's cells) become one candidate for the
//!    grid, so the list stays short enough for a model to read.
//! 3. Unnamed boxes take the label beside them: on the left for a left-to-right
//!    label, on the right for an Arabic one, or just above.
//! 4. OCR lines inside a small control or a text box join that control; the rest
//!    become text candidates of their own.
//! 5. Password fields keep their label but lose any value or OCR text.
//! 6. Numbered in reading order: rows top to bottom, then left to right, or right
//!    to left for an Arabic window.
//!
//! The actionable-role list and the container-title rule are ported from OpenClicky
//! (`AccessibleElementLocator.ActionableRoles`, `ChildContainerTitles`),
//! Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors, MIT.

use super::text;
use super::types::{Candidate, OcrLine, Rect, Source, UiNode, WindowInfo};

/// Control types a person can click, pick or type into.
pub const ACTIONABLE: &[&str] = &[
    "Button",
    "Hyperlink",
    "MenuItem",
    "SplitButton",
    "CheckBox",
    "RadioButton",
    "ComboBox",
    "Edit",
    "Document",
    "TreeItem",
    "TabItem",
    "ListItem",
    "DataItem",
    "Slider",
    "Spinner",
    "HeaderItem",
];

/// Named but not clickable; still worth pointing at ("the Font section").
const INFORMATIVE: &[&str] = &["Text", "Image", "Header", "StatusBar", "ProgressBar"];

/// Regions: kept only when named and not too big.
const REGIONS: &[&str] = &["Group", "ToolBar", "Pane", "List", "Tree", "Tab", "MenuBar"];

/// Containers of many items that collapse into one candidate when huge.
const ITEM_CONTAINERS: &[&str] = &[
    "DataGrid", "Table", "List", "Tree", "Document", "Pane", "Custom",
];
const ITEMS: &[&str] = &["DataItem", "ListItem", "TreeItem", "Custom", "Edit", "Text"];

/// Text-holding controls that absorb the OCR lines inside them.
const TEXT_HOLDERS: &[&str] = &["Edit", "Document"];

pub const MAX_CONTAINER_TITLES: usize = 3;

#[derive(Debug, Clone)]
pub struct Options {
    /// Hard cap on candidates; lowest-value ones are dropped first.
    pub max_candidates: usize,
    /// A container with more visible items than this collapses to one candidate.
    pub collapse_items_over: usize,
    /// Controls smaller than this share of the window absorb OCR lines inside them.
    pub absorb_area_share: f64,
    /// Fewer actionable accessibility candidates than this means a thin tree.
    pub thin_tree_below: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_candidates: 200,
            collapse_items_over: 60,
            absorb_area_share: 0.08,
            thin_tree_below: 3,
        }
    }
}

/// The candidate list plus what the builder noticed.
#[derive(Debug, Clone, Default)]
pub struct Built {
    pub candidates: Vec<Candidate>,
    /// The accessibility tree gave too little; candidates lean on OCR.
    pub thin_tree: bool,
    /// Number of accessibility elements folded into a collapsed grid or list.
    pub collapsed_items: usize,
    /// Candidates dropped by the cap.
    pub dropped_by_cap: usize,
}

fn is_one_of(t: &str, list: &[&str]) -> bool {
    list.contains(&t)
}

pub fn is_actionable(control_type: &str) -> bool {
    is_one_of(control_type, ACTIONABLE)
}

/// Names of the captioned, non-actionable groups each node sits in, nearest first.
/// The window itself (depth 0) is left out: its title is already known.
pub fn container_titles(nodes: &[UiNode]) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let titles = match node.parent {
            Some(p) if p < i => {
                let parent = &nodes[p];
                let inherited = out[p].clone();
                let caption = text::clean(&parent.name, 60);
                if parent.depth == 0 || caption.is_empty() || is_actionable(&parent.control_type) {
                    inherited
                } else {
                    std::iter::once(caption)
                        .chain(inherited)
                        .take(MAX_CONTAINER_TITLES)
                        .collect()
                }
            }
            _ => Vec::new(),
        };
        out.push(titles);
    }
    out
}

struct Work {
    c: Candidate,
    node: Option<usize>,
    /// Absorbs OCR lines and items (text box or collapsed grid).
    holder: bool,
    priority: u8,
}

/// Builds the candidate list for one window.
pub fn build(window: &WindowInfo, nodes: &[UiNode], ocr: &[OcrLine], opts: &Options) -> Built {
    let win = window.rect;
    let win_area = win.area().max(1) as f64;
    let scale = if window.scale > 0.0 {
        window.scale
    } else {
        1.0
    };
    let min_side = (4.0 * scale).round() as i32;
    let containers = container_titles(nodes);

    // Containers with too many items collapse into one candidate.
    let mut item_children = vec![0usize; nodes.len()];
    for n in nodes {
        if let Some(p) = n.parent
            && p < nodes.len()
            && is_one_of(&n.control_type, ITEMS)
            && !n.offscreen
        {
            item_children[p] += 1;
        }
    }
    let collapsed_roots: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| {
            n.depth > 0
                && is_one_of(&n.control_type, ITEM_CONTAINERS)
                && item_children[*i] > opts.collapse_items_over
        })
        .map(|(i, _)| i)
        .collect();
    // Everything below a collapsed container is folded into it.
    let mut under_root: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        if let Some(p) = n.parent
            && p < i
        {
            under_root[i] = if collapsed_roots.contains(&p) {
                Some(p)
            } else {
                under_root[p]
            };
        }
    }
    let collapsed_items = under_root.iter().filter(|r| r.is_some()).count();

    // 1-2. Accessibility candidates.
    let mut work: Vec<Work> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.depth == 0 || n.offscreen || under_root[i].is_some() {
            continue;
        }
        let rect = n.rect.intersection(&win);
        if rect.width() < min_side || rect.height() < min_side {
            continue;
        }
        let t = n.control_type.as_str();
        let name = text::clean(&n.name, 120);
        let collapsed = collapsed_roots.contains(&i);
        let actionable = is_actionable(t);
        let keep = collapsed
            || actionable
            || (is_one_of(t, INFORMATIVE) && !name.is_empty())
            || (is_one_of(t, REGIONS)
                && !name.is_empty()
                && (rect.area() as f64) < win_area * 0.25)
            || (t == "Custom" && !name.is_empty() && n.keyboard_focusable);
        if !keep {
            continue;
        }
        let value = if n.is_password || t == "Document" {
            None
        } else {
            n.value
                .as_deref()
                .map(|v| text::clean(v, 60))
                .filter(|v| !v.is_empty() && text::normalize(v) != text::normalize(&name))
        };
        let mut c = Candidate {
            id: 0,
            source: Source::Uia,
            control_type: t.to_owned(),
            name: name.clone(),
            nearby_text: Vec::new(),
            containers: containers[i].clone(),
            ocr_text: None,
            value,
            automation_id: n.automation_id.clone(),
            rect,
            enabled: n.enabled,
            actionable: actionable || collapsed,
            masked: n.is_password,
            script: String::new(),
        };
        if c.name.is_empty() && !n.help_text.is_empty() {
            c.name = text::clean(&n.help_text, 120);
        }
        if collapsed {
            c.nearby_text
                .push(format!("{} items, not listed one by one", item_children[i]));
        }
        let priority = if actionable || collapsed {
            3
        } else if is_one_of(t, INFORMATIVE) {
            2
        } else {
            1
        };
        work.push(Work {
            holder: collapsed || is_one_of(t, TEXT_HOLDERS),
            c,
            node: Some(i),
            priority,
        });
    }

    // Labels that just repeat the control they sit on: fold into that control.
    let mut drop = vec![false; work.len()];
    for li in 0..work.len() {
        if work[li].c.actionable {
            continue;
        }
        let label = work[li].c.rect;
        let best = smallest_containing(&work, &label, 0.8, |w, j| j != li && w.c.actionable);
        if let Some(ci) = best {
            let label_name = work[li].c.name.clone();
            let target = &mut work[ci].c;
            if target.name.is_empty() {
                target.name = label_name;
            } else if !same_text(&target.name, &label_name) && !label_name.is_empty() {
                push_unique(&mut target.nearby_text, label_name);
            }
            drop[li] = true;
        }
    }
    // Near-identical boxes (a split button and its inner button): keep one.
    for a in 0..work.len() {
        if drop[a] {
            continue;
        }
        for b in (a + 1)..work.len() {
            if drop[b] {
                continue;
            }
            let (ca, cb) = (&work[a].c, &work[b].c);
            if ca.rect.iou(&cb.rect) >= 0.9
                && (same_text(&ca.name, &cb.name) || ca.name.is_empty() || cb.name.is_empty())
            {
                // Keep the actionable one; on a tie keep the deeper (later) one.
                let keep_b = cb.actionable || !ca.actionable;
                let (keep, lose) = if keep_b { (b, a) } else { (a, b) };
                if work[keep].c.name.is_empty() {
                    work[keep].c.name = work[lose].c.name.clone();
                }
                drop[lose] = true;
                if lose == a {
                    break;
                }
            }
        }
    }
    let mut work: Vec<Work> = work
        .into_iter()
        .zip(drop)
        .filter(|(_, d)| !d)
        .map(|(w, _)| w)
        .collect();

    let thin_tree = work
        .iter()
        .filter(|w| w.c.actionable && w.c.control_type != "Document" && !is_collapsed(w))
        .count()
        < opts.thin_tree_below;

    // 4. OCR lines.
    let masked: Vec<Rect> = work
        .iter()
        .filter(|w| w.c.masked)
        .map(|w| w.c.rect)
        .collect();
    for line in ocr {
        let rect = line.rect.intersection(&win);
        if rect.is_empty() || masked.iter().any(|m| rect.fraction_inside(m) > 0.3) {
            continue;
        }
        let line_text = text::clean(&line.text, 120);
        let meaningful = line_text.chars().filter(|c| c.is_alphanumeric()).count();
        if meaningful == 0 {
            continue;
        }
        let host = smallest_containing(&work, &rect, 0.6, |w, _| {
            let small = (w.c.rect.area() as f64) < win_area * opts.absorb_area_share;
            let document_ok = w.c.control_type != "Document" || !thin_tree;
            (small || w.holder) && document_ok
        });
        if let Some(h) = host {
            let c = &mut work[h].c;
            if c.name.is_empty() {
                c.name = line_text;
            } else if !contains_text(&c.name, &line_text) {
                let joined = match c.ocr_text.take() {
                    Some(prev) => format!("{prev} | {line_text}"),
                    None => line_text,
                };
                c.ocr_text = Some(text::clean(&joined, 160));
            }
            continue;
        }
        if meaningful < 2 && line_text.chars().count() < 2 {
            continue; // stray glyph
        }
        work.push(Work {
            c: Candidate {
                id: 0,
                source: Source::Ocr,
                control_type: "Text".into(),
                name: line_text,
                nearby_text: Vec::new(),
                containers: Vec::new(),
                ocr_text: None,
                value: None,
                automation_id: String::new(),
                rect,
                enabled: true,
                actionable: false,
                masked: false,
                script: String::new(),
            },
            node: None,
            holder: false,
            priority: 0,
        });
    }

    // 3. Unnamed boxes take the label beside them.
    let labels: Vec<(Rect, String)> = work
        .iter()
        .filter(|w| !w.c.actionable && !w.c.name.is_empty() && w.c.control_type == "Text")
        .map(|w| (w.c.rect, w.c.name.clone()))
        .collect();
    for w in work.iter_mut() {
        let wants_label = w.c.actionable
            && (w.c.name.is_empty()
                || matches!(
                    w.c.control_type.as_str(),
                    "Edit" | "ComboBox" | "Spinner" | "Slider"
                ));
        if !wants_label || w.holder && w.c.control_type != "Edit" {
            continue;
        }
        if let Some(label) = nearest_label(&w.c.rect, &labels, scale)
            && !same_text(&label, &w.c.name)
        {
            if w.c.name.is_empty() {
                w.c.name = label;
            } else {
                push_unique(&mut w.c.nearby_text, label);
            }
        }
    }

    // Masking, script.
    for w in work.iter_mut() {
        if w.c.masked {
            w.c.ocr_text = None;
            w.c.value = None;
        }
        w.c.script = text::script(&w.c.name).to_owned();
    }

    // Drop nameless, non-actionable leftovers.
    work.retain(|w| w.c.actionable || !w.c.name.is_empty());

    // 5. Cap.
    let mut dropped_by_cap = 0;
    if work.len() > opts.max_candidates {
        let mut order: Vec<usize> = (0..work.len()).collect();
        order.sort_by_key(|&i| {
            (
                std::cmp::Reverse(work[i].priority),
                work[i].node.is_none(),
                i,
            )
        });
        let keep: std::collections::HashSet<usize> =
            order.into_iter().take(opts.max_candidates).collect();
        dropped_by_cap = work.len() - keep.len();
        let mut i = 0;
        work.retain(|_| {
            let k = keep.contains(&i);
            i += 1;
            k
        });
    }

    // 6. Reading order and numbering.
    let rtl = window.rtl_layout || {
        let names: String = work
            .iter()
            .map(|w| w.c.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        text::direction(&names) == Some(text::Dir::Rtl)
    };
    let mut candidates: Vec<Candidate> = work.into_iter().map(|w| w.c).collect();
    order_for_reading(&mut candidates, rtl, scale);
    for (i, c) in candidates.iter_mut().enumerate() {
        c.id = i as u32 + 1;
    }

    Built {
        candidates,
        thin_tree,
        collapsed_items,
        dropped_by_cap,
    }
}

fn is_collapsed(w: &Work) -> bool {
    w.holder && !is_one_of(&w.c.control_type, TEXT_HOLDERS)
}

fn smallest_containing(
    work: &[Work],
    inner: &Rect,
    min_inside: f64,
    accept: impl Fn(&Work, usize) -> bool,
) -> Option<usize> {
    work.iter()
        .enumerate()
        .filter(|(j, w)| accept(w, *j) && inner.fraction_inside(&w.c.rect) >= min_inside)
        .min_by_key(|(_, w)| w.c.rect.area())
        .map(|(j, _)| j)
}

fn same_text(a: &str, b: &str) -> bool {
    text::normalize(a) == text::normalize(b)
}

fn contains_text(hay: &str, needle: &str) -> bool {
    let (h, n) = (text::normalize(hay), text::normalize(needle));
    !n.is_empty() && h.contains(&n)
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !item.is_empty() && !list.iter().any(|x| same_text(x, &item)) {
        list.push(item);
    }
}

/// The label for a box: same row on the label's leading side (left for a
/// left-to-right label, right for an Arabic one), or just above. Nearest wins.
fn nearest_label(target: &Rect, labels: &[(Rect, String)], scale: f64) -> Option<String> {
    let h = f64::from(target.height().max(1));
    let side_limit = (160.0 * scale).max(3.0 * h);
    let above_limit = 1.5 * h + 10.0 * scale;
    let align_slack = 24.0 * scale;
    let mut best: Option<(f64, &String)> = None;
    for (r, name) in labels {
        if target.fraction_inside(r) > 0.5 || r.fraction_inside(target) > 0.5 {
            continue;
        }
        let rtl = text::direction(name) == Some(text::Dir::Rtl);
        let v_overlap = f64::from((r.bottom.min(target.bottom) - r.top.max(target.top)).max(0));
        let min_h = f64::from(r.height().min(target.height()).max(1));
        let mut gap: Option<f64> = None;
        if v_overlap >= 0.5 * min_h {
            let g = if rtl {
                f64::from(r.left - target.right)
            } else {
                f64::from(target.left - r.right)
            };
            if g >= -4.0 && g <= side_limit {
                gap = Some(g.max(0.0));
            }
        }
        if gap.is_none() {
            let g = f64::from(target.top - r.bottom);
            let aligned = if rtl {
                f64::from((r.right - target.right).abs()) <= align_slack
            } else {
                f64::from((r.left - target.left).abs()) <= align_slack
            };
            if g >= -4.0 && g <= above_limit && aligned {
                // Above counts a little worse than beside.
                gap = Some(g.max(0.0) + 8.0 * scale);
            }
        }
        if let Some(g) = gap
            && best.as_ref().is_none_or(|(bg, _)| g < *bg)
        {
            best = Some((g, name));
        }
    }
    best.map(|(_, n)| n.clone())
}

/// Rows top to bottom, then left to right (right to left when `rtl`).
pub fn order_for_reading(cands: &mut [Candidate], rtl: bool, scale: f64) {
    cands.sort_by(|a, b| {
        a.rect
            .center()
            .1
            .partial_cmp(&b.rect.center().1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let tolerance = 8.0 * scale;
    let mut row = 0u32;
    let mut row_y = f64::NEG_INFINITY;
    let mut rows: Vec<u32> = Vec::with_capacity(cands.len());
    for c in cands.iter() {
        let y = c.rect.center().1;
        let half = f64::from(c.rect.height()) / 2.0;
        if y - row_y > tolerance.max(half.min(tolerance * 2.0)) {
            row += 1;
            row_y = y;
        }
        rows.push(row);
    }
    let mut keyed: Vec<(u32, i32, Candidate)> = cands
        .iter()
        .cloned()
        .zip(rows)
        .map(|(c, r)| {
            let x = if rtl { -c.rect.right } else { c.rect.left };
            (r, x, c)
        })
        .collect();
    keyed.sort_by_key(|(r, x, _)| (*r, *x));
    for (slot, (_, _, c)) in cands.iter_mut().zip(keyed) {
        *slot = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::see::types::OcrWord;

    pub(crate) fn window(rtl: bool) -> WindowInfo {
        WindowInfo {
            handle: 1,
            process_id: 42,
            process_name: "test.exe".into(),
            title: "Test".into(),
            class_name: "TestWindow".into(),
            rect: Rect::from_xywh(0, 0, 1000, 800),
            scale: 1.0,
            rtl_layout: rtl,
            minimized: false,
            elevated_above_us: Some(false),
        }
    }

    fn node(t: &str, name: &str, rect: Rect, depth: u32, parent: Option<usize>) -> UiNode {
        UiNode {
            control_type: t.into(),
            name: name.into(),
            rect,
            enabled: true,
            depth,
            parent,
            ..Default::default()
        }
    }

    fn ocr(text_: &str, rect: Rect) -> OcrLine {
        OcrLine {
            text: text_.into(),
            rect,
            words: vec![OcrWord {
                text: text_.into(),
                rect,
            }],
            engine: "en-US".into(),
            rtl: false,
        }
    }

    fn names(b: &Built) -> Vec<String> {
        b.candidates.iter().map(|c| c.name.clone()).collect()
    }

    #[test]
    fn keeps_controls_drops_structure_and_numbers_in_reading_order() {
        let nodes = vec![
            node("Window", "Test", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node("Pane", "", Rect::from_xywh(0, 0, 1000, 100), 1, Some(0)),
            node(
                "Button",
                "Save",
                Rect::from_xywh(100, 10, 60, 30),
                2,
                Some(1),
            ),
            node(
                "Button",
                "Open",
                Rect::from_xywh(10, 12, 60, 30),
                2,
                Some(1),
            ),
            node("Text", "Save", Rect::from_xywh(110, 15, 40, 20), 3, Some(2)),
            node(
                "Button",
                "Offscreen",
                Rect::from_xywh(10, 50, 60, 30),
                2,
                Some(1),
            ),
            node("Button", "Tiny", Rect::from_xywh(10, 90, 2, 2), 2, Some(1)),
            node(
                "Edit",
                "Search",
                Rect::from_xywh(10, 200, 300, 30),
                1,
                Some(0),
            ),
        ];
        let mut nodes = nodes;
        nodes[5].offscreen = true;
        let b = build(&window(false), &nodes, &[], &Options::default());
        assert_eq!(names(&b), vec!["Open", "Save", "Search"]);
        assert_eq!(
            b.candidates.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(!b.thin_tree);
    }

    #[test]
    fn arabic_window_numbers_right_to_left() {
        let nodes = vec![
            node(
                "Window",
                "اختبار",
                Rect::from_xywh(0, 0, 1000, 800),
                0,
                None,
            ),
            node(
                "Button",
                "فتح",
                Rect::from_xywh(900, 10, 60, 30),
                1,
                Some(0),
            ),
            node(
                "Button",
                "حفظ",
                Rect::from_xywh(800, 10, 60, 30),
                1,
                Some(0),
            ),
            node(
                "Button",
                "طباعة",
                Rect::from_xywh(700, 12, 60, 30),
                1,
                Some(0),
            ),
        ];
        let b = build(&window(true), &nodes, &[], &Options::default());
        assert_eq!(names(&b), vec!["فتح", "حفظ", "طباعة"]);
    }

    #[test]
    fn unnamed_boxes_take_their_label_ltr_and_rtl() {
        let nodes = vec![
            node("Window", "Form", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "Text",
                "Font size",
                Rect::from_xywh(10, 100, 80, 20),
                1,
                Some(0),
            ),
            node(
                "ComboBox",
                "",
                Rect::from_xywh(100, 97, 120, 26),
                1,
                Some(0),
            ),
            node(
                "Text",
                "حجم الخط",
                Rect::from_xywh(900, 200, 80, 20),
                1,
                Some(0),
            ),
            node(
                "ComboBox",
                "",
                Rect::from_xywh(760, 197, 120, 26),
                1,
                Some(0),
            ),
            node("Text", "Name", Rect::from_xywh(10, 300, 60, 20), 1, Some(0)),
            node("Edit", "", Rect::from_xywh(10, 325, 300, 26), 1, Some(0)),
        ];
        let b = build(&window(false), &nodes, &[], &Options::default());
        let combo_en = b.candidates.iter().find(|c| c.rect.left == 100).unwrap();
        assert_eq!(combo_en.name, "Font size");
        let combo_ar = b.candidates.iter().find(|c| c.rect.left == 760).unwrap();
        assert_eq!(combo_ar.name, "حجم الخط");
        assert_eq!(combo_ar.script, "ar");
        let edit = b
            .candidates
            .iter()
            .find(|c| c.control_type == "Edit")
            .unwrap();
        assert_eq!(edit.name, "Name");
    }

    #[test]
    fn password_fields_are_masked() {
        let mut nodes = vec![
            node("Window", "Login", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "Edit",
                "Password",
                Rect::from_xywh(100, 100, 200, 30),
                1,
                Some(0),
            ),
        ];
        nodes[1].is_password = true;
        nodes[1].value = Some("hunter2".into());
        let lines = vec![ocr("hunter2", Rect::from_xywh(105, 105, 60, 20))];
        let b = build(&window(false), &nodes, &lines, &Options::default());
        assert_eq!(b.candidates.len(), 1);
        let c = &b.candidates[0];
        assert!(c.masked);
        assert_eq!(c.name, "Password");
        assert!(c.value.is_none() && c.ocr_text.is_none());
        let json = serde_json::to_string(&b.candidates).unwrap();
        assert!(!json.contains("hunter2"));
    }

    #[test]
    fn ocr_lines_join_small_controls_or_stand_alone() {
        let nodes = vec![
            node("Window", "App", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node("Button", "", Rect::from_xywh(10, 10, 80, 30), 1, Some(0)),
            node("Button", "OK", Rect::from_xywh(110, 10, 80, 30), 1, Some(0)),
            node(
                "Button",
                "Apply",
                Rect::from_xywh(210, 10, 80, 30),
                1,
                Some(0),
            ),
        ];
        let lines = vec![
            ocr("Cancel", Rect::from_xywh(20, 15, 50, 18)), // names the unnamed button
            ocr("OK", Rect::from_xywh(130, 15, 20, 18)),    // repeats the name: ignored
            ocr("Appiy", Rect::from_xywh(220, 15, 50, 18)), // differs: kept as ocr_text
            ocr("Welcome back", Rect::from_xywh(10, 400, 200, 20)), // free text
            ocr("|", Rect::from_xywh(500, 500, 2, 20)),     // noise
        ];
        let b = build(&window(false), &nodes, &lines, &Options::default());
        assert_eq!(names(&b), vec!["Cancel", "OK", "Apply", "Welcome back"]);
        assert_eq!(b.candidates[1].ocr_text, None);
        assert_eq!(b.candidates[2].ocr_text.as_deref(), Some("Appiy"));
        assert_eq!(b.candidates[3].source, Source::Ocr);
    }

    #[test]
    fn thin_tree_falls_back_to_text() {
        let nodes = vec![
            node(
                "Window",
                "Electron",
                Rect::from_xywh(0, 0, 1000, 800),
                0,
                None,
            ),
            node("Document", "", Rect::from_xywh(0, 0, 1000, 800), 1, Some(0)),
        ];
        let lines = vec![
            ocr("Settings", Rect::from_xywh(10, 10, 80, 20)),
            ocr("Sign in", Rect::from_xywh(900, 10, 60, 20)),
        ];
        let b = build(&window(false), &nodes, &lines, &Options::default());
        assert!(b.thin_tree);
        assert!(names(&b).contains(&"Settings".to_string()));
        assert!(names(&b).contains(&"Sign in".to_string()));
    }

    #[test]
    fn huge_grid_collapses_to_one_candidate() {
        let mut nodes = vec![
            node("Window", "Calc", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "Table",
                "Sheet1",
                Rect::from_xywh(0, 100, 1000, 700),
                1,
                Some(0),
            ),
        ];
        for r in 0..20 {
            for c in 0..10 {
                nodes.push(node(
                    "DataItem",
                    &format!("{}{}", (b'A' + c as u8) as char, r + 1),
                    Rect::from_xywh(c * 100, 100 + r * 20, 100, 20),
                    2,
                    Some(1),
                ));
            }
        }
        nodes.push(node(
            "Button",
            "Sum",
            Rect::from_xywh(10, 10, 30, 30),
            1,
            Some(0),
        ));
        let lines = vec![ocr("1234", Rect::from_xywh(5, 102, 40, 16))];
        let b = build(&window(false), &nodes, &lines, &Options::default());
        assert_eq!(names(&b), vec!["Sum", "Sheet1"]);
        assert_eq!(b.collapsed_items, 200);
        assert_eq!(b.candidates[1].ocr_text.as_deref(), Some("1234"));
        assert!(b.candidates[1].nearby_text[0].starts_with("200 items"));
    }

    #[test]
    fn container_titles_tell_identical_buttons_apart() {
        let nodes = vec![
            node("Window", "Mail", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "Group",
                "Inbox row",
                Rect::from_xywh(0, 0, 500, 40),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Delete",
                Rect::from_xywh(400, 5, 60, 30),
                2,
                Some(1),
            ),
            node(
                "Group",
                "Sent row",
                Rect::from_xywh(0, 50, 500, 40),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Delete",
                Rect::from_xywh(400, 55, 60, 30),
                2,
                Some(1 + 2),
            ),
        ];
        let b = build(&window(false), &nodes, &[], &Options::default());
        let deletes: Vec<_> = b
            .candidates
            .iter()
            .filter(|c| c.name == "Delete")
            .map(|c| c.containers.clone())
            .collect();
        assert_eq!(
            deletes,
            vec![vec!["Inbox row".to_string()], vec!["Sent row".to_string()]]
        );
    }

    #[test]
    fn split_button_twins_become_one() {
        let nodes = vec![
            node("Window", "App", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "SplitButton",
                "Borders",
                Rect::from_xywh(10, 10, 40, 30),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Borders",
                Rect::from_xywh(10, 10, 40, 30),
                2,
                Some(1),
            ),
        ];
        let b = build(&window(false), &nodes, &[], &Options::default());
        assert_eq!(b.candidates.len(), 1);
    }

    #[test]
    fn cap_drops_free_text_first() {
        let mut nodes = vec![node(
            "Window",
            "App",
            Rect::from_xywh(0, 0, 1000, 800),
            0,
            None,
        )];
        for i in 0..5 {
            nodes.push(node(
                "Button",
                &format!("B{i}"),
                Rect::from_xywh(i * 100, 10, 60, 30),
                1,
                Some(0),
            ));
        }
        let lines: Vec<_> = (0..10)
            .map(|i| {
                ocr(
                    &format!("line {i}"),
                    Rect::from_xywh(10, 100 + i * 30, 100, 20),
                )
            })
            .collect();
        let opts = Options {
            max_candidates: 8,
            ..Options::default()
        };
        let b = build(&window(false), &nodes, &lines, &opts);
        assert_eq!(b.candidates.len(), 8);
        assert_eq!(b.dropped_by_cap, 7);
        assert_eq!(
            b.candidates
                .iter()
                .filter(|c| c.source == Source::Uia)
                .count(),
            5
        );
    }
}
