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
//!    A box whose name is really its content (Calc's Name Box calls itself
//!    "A1") is named by its tooltip instead and keeps the content as its value.
//!    An unnamed control borrows its tooltip or a named text or image inside it.
//! 3. Unnamed boxes take the label beside them: on the left for a left-to-right
//!    label, on the right for an Arabic one, or just above.
//! 4. OCR lines inside (or mostly over) a small control or a text box join that
//!    control. Dropped as noise: the window title, misreads of a control's name
//!    right next to it ("Surn" by "Sum"), and numbers lined up as row or column
//!    headers. The rest become text candidates of their own.
//! 5. Password fields keep their label but lose any value or OCR text.
//! 6. Numbered in reading order: rows top to bottom, then left to right, or right
//!    to left for an Arabic window.
//!
//! The actionable-role list and the container-title rule are ported from OpenClicky
//! (`AccessibleElementLocator.ActionableRoles`, `ChildContainerTitles`),
//! Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors, MIT.

use super::popups::{TABLE_SIZES, TABLE_SIZES_RTL};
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

/// Boxes that show a value, which some apps also report as their name.
const VALUE_BOXES: &[&str] = &["ComboBox", "Edit", "Spinner"];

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

/// LibreOffice Writer's sidebar puts the same "More Options" button in every section, and
/// the section's title is a tick box on the same row, not a group around it. Without that
/// title nothing tells the buttons apart.
fn name_sections(work: &mut [Work], scale: f64) {
    let is_button = |c: &Candidate| is_one_of(&c.control_type, &["Button", "SplitButton"]);
    let titles: Vec<(Rect, String)> = work
        .iter()
        .filter(|w| w.c.control_type == "CheckBox" && !w.c.name.is_empty())
        .map(|w| (w.c.rect, w.c.name.clone()))
        .collect();
    let same = |a: &Candidate, b: &Candidate| {
        a.control_type == b.control_type
            && same_text(&a.name, &b.name)
            && a.containers == b.containers
    };
    let shared: Vec<usize> = (0..work.len())
        .filter(|&i| is_button(&work[i].c) && !work[i].c.name.is_empty())
        .filter(|&i| (0..work.len()).any(|j| j != i && same(&work[i].c, &work[j].c)))
        .collect();
    let reach = (400.0 * scale).round() as i32;
    for i in shared {
        let r = work[i].c.rect;
        let title = titles
            .iter()
            .filter(|(t, _)| {
                let overlap = r.bottom.min(t.bottom) - r.top.max(t.top);
                overlap * 2 >= r.height().min(t.height())
            })
            .map(|(t, name)| ((t.left - r.right).max(r.left - t.right), name))
            .filter(|(gap, _)| (0..=reach).contains(gap))
            .min_by_key(|(gap, _)| *gap);
        if let Some((_, name)) = title {
            push_unique(&mut work[i].c.nearby_text, name.clone());
        }
    }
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

    // Children of each node, for borrowing a child's name.
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        if let Some(p) = n.parent
            && p < i
        {
            children[p].push(i);
        }
    }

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
        let mut name = text::clean(&n.name, 120);
        let mut raw_value = n.value.clone();
        // A box whose "name" is really its content (Calc's Name Box says "A1",
        // the font box says "Liberation Sans"): that is its value, not its role.
        if is_one_of(t, VALUE_BOXES)
            && !name.is_empty()
            && (raw_value.as_deref().is_some_and(|v| same_text(v, &name))
                || text::is_cell_reference(&name))
        {
            raw_value.get_or_insert_with(|| name.clone());
            name.clear();
        }
        if name.is_empty() && is_actionable(t) {
            name = role_name(nodes, &children, i, raw_value.as_deref());
        }
        let collapsed = collapsed_roots.contains(&i);
        let size_grid =
            t == "Custom" && matches!(n.value.as_deref(), Some(TABLE_SIZES | TABLE_SIZES_RTL));
        let actionable = is_actionable(t) || size_grid;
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
            raw_value
                .as_deref()
                .map(|v| text::clean(v, 60))
                .filter(|v| !v.is_empty() && text::normalize(v) != text::normalize(&name))
        };
        // Writer's lists come as a list with a text box in it, and the text box is kept
        // below. Left at that, a list of ready-made entries looks like a box to type in.
        let choose_only = window.app_module() == "writer"
            && t == "Edit"
            && n.read_only
            && n.parent
                .is_some_and(|p| nodes[p].control_type == "ComboBox");
        let mut c = Candidate {
            id: 0,
            source: Source::Uia,
            control_type: t.to_owned(),
            name: name.clone(),
            nearby_text: Vec::new(),
            containers: containers[i].clone(),
            ocr_text: None,
            value,
            choose_only,
            automation_id: n.automation_id.clone(),
            rect,
            enabled: n.enabled,
            actionable: actionable || collapsed,
            masked: n.is_password,
            script: String::new(),
        };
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
            holder: collapsed || size_grid || is_one_of(t, TEXT_HOLDERS),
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
    let rulers = ruler_lines(ocr, scale);
    let title_band = win.top + (48.0 * scale) as i32;
    let near = (12.0 * scale) as i32;
    let uia_count = work.len();
    for (li, line) in ocr.iter().enumerate() {
        let rect = line.rect.intersection(&win);
        if rect.is_empty() || masked.iter().any(|m| rect.fraction_inside(m) > 0.3) {
            continue;
        }
        let line_text = text::clean(&line.text, 120);
        let meaningful = line_text.chars().filter(|c| c.is_alphanumeric()).count();
        if meaningful == 0 || rulers.contains(&li) {
            continue; // nothing readable, or row/column numbers
        }
        // The window title is already known.
        if rect.top < title_band && text::similar(&line_text, &window.title) {
            continue;
        }
        let can_host = |w: &Work| {
            let small = (w.c.rect.area() as f64) < win_area * opts.absorb_area_share;
            let document_ok = w.c.control_type != "Document" || !thin_tree;
            (small || w.holder) && document_ok
        };
        // Inside a control, or mostly overlapping one (OCR boxes run a few pixels off).
        let host = smallest_containing(&work, &rect, 0.6, |w, _| can_host(w)).or_else(|| {
            work.iter()
                .enumerate()
                .filter(|(_, w)| can_host(w) && w.node.is_some())
                .map(|(j, w)| (j, rect.fraction_inside(&w.c.rect)))
                .filter(|(_, f)| *f >= 0.3)
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(j, _)| j)
        });
        // Or a misread of a control's name right next to it.
        let twin = || {
            work[..uia_count].iter().any(|w| {
                !w.c.name.is_empty()
                    && gap(&w.c.rect, &rect) <= near
                    && text::similar(&line_text, &w.c.name)
            })
        };
        if host.is_none() && twin() {
            continue;
        }
        if let Some(h) = host {
            let c = &mut work[h].c;
            if c.name.is_empty() {
                c.name = line_text;
            } else if !text::similar(&line_text, &c.name)
                && !c
                    .value
                    .as_deref()
                    .is_some_and(|v| text::similar(&line_text, v))
            {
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
                choose_only: false,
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

    // Buttons that share a name take the title of the section they sit in. Only Writer:
    // elsewhere a tick box on the row can be a list entry, not a title.
    if window.app_module() == "writer" {
        name_sections(&mut work, scale);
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

    // 5. Cap. An unnamed cell or row says nothing a model could pick it by (tables
    // on web pages are full of them), so those go first.
    let blank = |c: &Candidate| {
        matches!(c.control_type.as_str(), "DataItem" | "ListItem")
            && c.name.is_empty()
            && c.value.is_none()
            && c.ocr_text.is_none()
            && !c.masked
    };
    let mut dropped_by_cap = 0;
    if work.len() > opts.max_candidates {
        let mut order: Vec<usize> = (0..work.len()).collect();
        order.sort_by_key(|&i| {
            (
                blank(&work[i].c),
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

/// A name for an unnamed element: its tooltip text (help text or description),
/// else the name of a text-like child within two levels. Never its own value.
fn role_name(nodes: &[UiNode], children: &[Vec<usize>], i: usize, value: Option<&str>) -> String {
    let n = &nodes[i];
    let not_value = |s: &str| {
        !s.trim().is_empty()
            && !value.is_some_and(|v| same_text(v, s))
            && !text::is_cell_reference(s)
    };
    for s in [&n.help_text, &n.description] {
        if not_value(s) {
            return text::clean(s, 120);
        }
    }
    let mut frontier: Vec<usize> = children[i].clone();
    for _ in 0..2 {
        let mut next = Vec::new();
        for &c in &frontier {
            let child = &nodes[c];
            if matches!(child.control_type.as_str(), "Text" | "Image" | "Edit")
                && !child.is_password
                && not_value(&child.name)
            {
                return text::clean(&child.name, 120);
            }
            next.extend(children[c].iter().copied());
        }
        frontier = next;
    }
    String::new()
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

/// Pixels between two rectangles (0 when they touch or overlap).
fn gap(a: &Rect, b: &Rect) -> i32 {
    let dx = (a.left - b.right).max(b.left - a.right).max(0);
    let dy = (a.top - b.bottom).max(b.top - a.bottom).max(0);
    dx.max(dy)
}

/// OCR lines that are numbers lined up with two or more other numbers in a
/// column or row: spreadsheet row and column headers, rulers, line numbers.
fn ruler_lines(ocr: &[OcrLine], scale: f64) -> std::collections::HashSet<usize> {
    let numeric: Vec<usize> = (0..ocr.len())
        .filter(|&i| text::is_number_only(&ocr[i].text) && ocr[i].text.trim().len() <= 5)
        .collect();
    let tol = (6.0 * scale).round() as i32;
    let mut out = std::collections::HashSet::new();
    for &i in &numeric {
        let a = &ocr[i].rect;
        let aligned = numeric
            .iter()
            .filter(|&&j| j != i)
            .filter(|&&j| {
                let b = &ocr[j].rect;
                let column = (a.right - b.right).abs() <= tol || (a.left - b.left).abs() <= tol;
                let row = (a.top - b.top).abs() <= tol && (a.bottom - b.bottom).abs() <= tol;
                column || row
            })
            .count();
        if aligned >= 2 {
            out.insert(i);
        }
    }
    out
}

fn same_text(a: &str, b: &str) -> bool {
    text::normalize(a) == text::normalize(b)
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
pub(crate) mod tests {
    use super::*;
    use crate::see::types::OcrWord;

    pub(crate) fn window(rtl: bool) -> WindowInfo {
        WindowInfo {
            handle: 1,
            process_id: 42,
            process_name: "test.exe".into(),
            title: "Test".into(),
            class_name: "TestWindow".into(),
            owner_title: String::new(),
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
            ocr("Appiy", Rect::from_xywh(220, 15, 50, 18)), // misread of the name: ignored
            ocr("Ctrl+A", Rect::from_xywh(220, 25, 50, 10)), // differs: kept as ocr_text
            ocr("Welcome back", Rect::from_xywh(10, 400, 200, 20)), // free text
            ocr("|", Rect::from_xywh(500, 500, 2, 20)),     // noise
        ];
        let b = build(&window(false), &nodes, &lines, &Options::default());
        assert_eq!(names(&b), vec!["Cancel", "OK", "Apply", "Welcome back"]);
        assert_eq!(b.candidates[1].ocr_text, None);
        assert_eq!(b.candidates[2].ocr_text.as_deref(), Some("Ctrl+A"));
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

    fn window_of(process: &str, title: &str) -> WindowInfo {
        WindowInfo {
            process_name: process.into(),
            title: title.into(),
            ..window(false)
        }
    }

    /// A side panel: each row is a tick box and a button, `(tick, button)`.
    fn panel(rows: &[(&str, &str)], tick_x: i32, button_x: i32) -> Vec<UiNode> {
        let whole = Rect::from_xywh(0, 0, 1000, 800);
        let mut nodes = vec![
            node("Window", "Letter", whole, 0, None),
            node("Group", "Page", whole, 1, Some(0)),
        ];
        for (y, (tick, button)) in (100..).step_by(60).zip(rows) {
            let at = |x, w| Rect::from_xywh(x, y, w, 20);
            nodes.push(node("CheckBox", tick, at(tick_x, 60), 2, Some(1)));
            nodes.push(node("Button", button, at(button_x, 20), 2, Some(1)));
        }
        nodes
    }

    fn near(window: &WindowInfo, nodes: &[UiNode], name: &str) -> Vec<Vec<String>> {
        build(window, nodes, &[], &Options::default())
            .candidates
            .iter()
            .filter(|c| c.control_type == "Button" && c.name == name)
            .map(|c| c.nearby_text.clone())
            .collect()
    }

    #[test]
    fn section_titles_tell_writers_identical_buttons_apart() {
        let writer = window_of("soffice.bin", "Untitled 1 — LibreOffice Writer");
        let mut nodes = panel(
            &[
                ("Format", "More Options"),
                ("Styles", "More Options"),
                // Only one of these, so its name says enough.
                ("Mirrored", "Preview"),
            ],
            720,
            960,
        );
        // The same name twice, with no title beside it.
        for x in [720, 760] {
            let at = Rect::from_xywh(x, 500, 20, 20);
            nodes.push(node("Button", "Increase", at, 2, Some(1)));
        }
        let none = Vec::<String>::new;
        assert_eq!(
            near(&writer, &nodes, "More Options"),
            [["Format"], ["Styles"]]
        );
        assert_eq!(near(&writer, &nodes, "Preview"), [none()]);
        assert_eq!(near(&writer, &nodes, "Increase"), [none(), none()]);
    }

    #[test]
    fn section_titles_are_read_right_to_left_in_arabic() {
        // Arabic puts the title on the right of its button.
        let writer = window_of("soffice.bin", "بدون عنوان 1 — LibreOffice Writer");
        let rows = [("التنسيق", "خيارات أكثر"), ("الطُرُز", "خيارات أكثر")];
        assert_eq!(
            near(&writer, &panel(&rows, 200, 40), "خيارات أكثر"),
            [["التنسيق"], ["الطُرُز"]]
        );
    }

    #[test]
    fn a_list_you_can_only_choose_from_is_told_apart_in_writer() {
        let list = |name: &str, x: i32, read_only: bool| {
            let at = Rect::from_xywh(x, 100, 150, 20);
            let inside = UiNode {
                read_only,
                value: Some("Normal".into()),
                ..node("Edit", name, at, 2, None)
            };
            [node("ComboBox", name, at, 1, Some(0)), inside]
        };
        let mut nodes = vec![node(
            "Window",
            "Letter",
            Rect::from_xywh(0, 0, 1000, 800),
            0,
            None,
        )];
        for (name, x, read_only) in [("Margins:", 100, true), ("Font Name", 400, false)] {
            let [list, mut inside] = list(name, x, read_only);
            inside.parent = Some(nodes.len());
            nodes.extend([list, inside]);
        }
        // Read-only text that isn't in a list.
        nodes.push(UiNode {
            read_only: true,
            ..node(
                "Edit",
                "Path",
                Rect::from_xywh(700, 100, 150, 20),
                1,
                Some(0),
            )
        });
        let chosen = |title: &str| -> Vec<String> {
            build(
                &window_of("soffice.bin", title),
                &nodes,
                &[],
                &Options::default(),
            )
            .candidates
            .into_iter()
            .filter(|c| c.choose_only)
            .map(|c| c.name)
            .collect()
        };
        assert_eq!(chosen("Untitled 1 — LibreOffice Writer"), ["Margins:"]);
        assert!(chosen("Budget — LibreOffice Calc").is_empty());
    }

    #[test]
    fn section_titles_are_only_for_writer() {
        // A list with a tick box and the same button on every row, as in a mail list.
        let nodes = panel(&[("Format", "More"), ("Styles", "More")], 720, 960);
        for (process, title) in [
            ("soffice.bin", "Budget — LibreOffice Calc"),
            ("mail.exe", "Inbox"),
            ("chrome.exe", "Tasks - Google Chrome"),
            ("chrome.exe", "LibreOffice Writer - Google Chrome"),
        ] {
            assert_eq!(
                near(&window_of(process, title), &nodes, "More"),
                [Vec::<String>::new(), Vec::new()],
                "{title}"
            );
        }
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

    /// The three weak spots from the first PC check on LibreOffice Calc 26.8.
    #[test]
    fn calc_ocr_junk_value_names_and_unnamed_controls() {
        let mut w = window(false);
        w.title = "numbers.fods — LibreOffice Calc".into();
        let mut nodes = vec![
            node(
                "Window",
                &w.title,
                Rect::from_xywh(0, 0, 1000, 800),
                0,
                None,
            ),
            node(
                "MenuItem",
                "File",
                Rect::from_xywh(10, 35, 30, 16),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Sum",
                Rect::from_xywh(190, 140, 20, 20),
                1,
                Some(0),
            ),
            // Name Box: named after its value, tooltip in the help text.
            node(
                "ComboBox",
                "A1",
                Rect::from_xywh(5, 140, 140, 22),
                1,
                Some(0),
            ),
            // Font name box: named after its value, tooltip in the description.
            node(
                "ComboBox",
                "Liberation Sans",
                Rect::from_xywh(5, 100, 170, 22),
                1,
                Some(0),
            ),
            // Icon button with no name, but a named image inside.
            node("Button", "", Rect::from_xywh(300, 60, 24, 24), 1, Some(0)),
            node(
                "Image",
                "Insert Chart",
                Rect::from_xywh(302, 62, 20, 20),
                2,
                Some(5),
            ),
            node(
                "Table",
                "Sheet1",
                Rect::from_xywh(37, 180, 900, 560),
                1,
                Some(0),
            ),
        ];
        nodes[3].value = Some("A1".into());
        nodes[3].help_text = "Name Box".into();
        nodes[4].value = Some("Liberation Sans".into());
        nodes[4].description = "Font Name".into();
        let mut lines = vec![
            ocr(
                "mbers.fods — LibreOffice Calc",
                Rect::from_xywh(380, 4, 240, 16),
            ),
            ocr("File", Rect::from_xywh(16, 44, 30, 14)),
            ocr("Surn", Rect::from_xywh(214, 144, 30, 14)),
            ocr("Page 1 of 1", Rect::from_xywh(40, 770, 80, 14)),
        ];
        for r in 10..20 {
            lines.push(ocr(
                &r.to_string(),
                Rect::from_xywh(8, 180 + (r - 9) * 17, 20, 14),
            ));
        }
        let b = build(&w, &nodes, &lines, &Options::default());

        // 1. OCR junk is gone: no title, no twin of "File" or "Sum", no row numbers.
        let ocr_only: Vec<_> = b
            .candidates
            .iter()
            .filter(|c| c.source == Source::Ocr)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(ocr_only, vec!["Page 1 of 1"]);

        // 2. Boxes are named by role, with their content as the value.
        let name_box = b
            .candidates
            .iter()
            .find(|c| c.rect.top == 140 && c.rect.left == 5);
        let name_box = name_box.unwrap();
        assert_eq!(name_box.name, "Name Box");
        assert_eq!(name_box.value.as_deref(), Some("A1"));
        let font = b.candidates.iter().find(|c| c.rect.top == 100).unwrap();
        assert_eq!(font.name, "Font Name");
        assert_eq!(font.value.as_deref(), Some("Liberation Sans"));

        // 3. The unnamed icon button borrows its image's name.
        let chart = b.candidates.iter().find(|c| c.rect.left == 300).unwrap();
        assert_eq!(chart.name, "Insert Chart");
    }

    #[test]
    fn name_box_without_tooltip_keeps_value_not_name() {
        let mut nodes = vec![
            node("Window", "Calc", Rect::from_xywh(0, 0, 1000, 800), 0, None),
            node(
                "ComboBox",
                "B7",
                Rect::from_xywh(5, 140, 140, 22),
                1,
                Some(0),
            ),
        ];
        nodes[1].value = None;
        let b = build(&window(false), &nodes, &[], &Options::default());
        assert_eq!(b.candidates[0].name, "");
        assert_eq!(b.candidates[0].value.as_deref(), Some("B7"));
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
    fn cap_drops_unnamed_cells_before_anything_with_words() {
        let mut nodes = vec![node(
            "Window",
            "Test",
            Rect::from_xywh(0, 0, 1000, 800),
            0,
            None,
        )];
        for i in 0..6 {
            nodes.push(node(
                "DataItem",
                "",
                Rect::from_xywh(10, 10 + i * 40, 100, 30),
                1,
                Some(0),
            ));
        }
        nodes.push(node(
            "Hyperlink",
            "Releases",
            Rect::from_xywh(10, 400, 100, 30),
            1,
            Some(0),
        ));
        let lines = [ocr("Latest", Rect::from_xywh(500, 400, 80, 20))];
        let opts = Options {
            max_candidates: 3,
            ..Options::default()
        };
        let b = build(&window(false), &nodes, &lines, &opts);
        assert_eq!(b.dropped_by_cap, 5);
        let kept = names(&b);
        assert!(kept.contains(&"Releases".to_string()), "{kept:?}");
        assert!(kept.contains(&"Latest".to_string()), "{kept:?}");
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
