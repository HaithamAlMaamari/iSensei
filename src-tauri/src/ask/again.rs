//! Finds the control a guide points at again while the person scrolls, switches tabs or
//! moves the window. Pure functions over the accessibility tree, tested anywhere.
//!
//! A list that scrolls by one row puts another row exactly where the chosen one was. So
//! the control must keep its own name, and when several share that name ("Buy" on every
//! product) the controls around it must have moved along with it.

use super::recheck::{Chosen, same_text};
use crate::see::types::{Rect, Snapshot, UiNode, WindowInfo};

/// How many controls around the chosen one tell how far the page moved.
const NEIGHBOURS: usize = 4;
/// Places this close (pixels) are the same.
const SLACK: i32 = 2;
/// Smallest overlap with where the control should be now.
const SAME_PLACE: f64 = 0.5;
/// Types that hold others or belong to the window: they stay put when a page scrolls.
const HOLDERS: &[&str] = &["Window", "Pane", "Document", "Group", "List", "ScrollBar"];

/// A control with a name no other control of its type had.
#[derive(Debug, Clone, PartialEq)]
struct Named {
    control_type: String,
    name: String,
    rect: Rect,
}

/// What was around the control when the guide pointed at it. Kept in memory only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Around {
    /// The app itself gives the control the name we know it by (it was not read from the
    /// picture or from a label beside it).
    pub own_name: bool,
    /// Other controls had the same name and type.
    pub twins: bool,
    /// The window answered with its controls, not only its picture.
    pub answered: bool,
    /// Nearest first.
    named: Vec<Named>,
    /// Text in the field, when it is one.
    pub value: Option<String>,
    /// It is a password field: whether something was typed in it can't be told.
    pub is_password: bool,
}

/// Where the control is in a fresh read of its window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    At(Rect),
    /// Not there. `scrolled`: what was around it is still there, further up or down.
    Gone {
        scrolled: bool,
    },
}

impl Around {
    pub fn new(chosen: &Chosen, nodes: &[UiNode]) -> Self {
        let same = matching(nodes, &chosen.control_type, &chosen.name);
        let own = same
            .iter()
            .find(|n| n.rect.iou(&chosen.rect) >= SAME_PLACE)
            .copied();
        let mut named: Vec<Named> = nodes
            .iter()
            .filter(|n| {
                usable(n)
                    && !same_text(&n.name, &chosen.name)
                    && matching(nodes, &n.control_type, &n.name).len() == 1
            })
            .map(|n| Named {
                control_type: n.control_type.clone(),
                name: n.name.clone(),
                rect: n.rect,
            })
            .collect();
        let (cx, cy) = chosen.rect.center();
        let far = |r: &Rect| {
            let (x, y) = r.center();
            (x - cx).hypot(y - cy)
        };
        named.sort_by(|a, b| far(&a.rect).total_cmp(&far(&b.rect)));
        Self {
            own_name: own.is_some(),
            twins: same.len() > 1,
            answered: nodes.len() > 1,
            named,
            value: value_at(chosen, nodes),
            is_password: nodes.iter().any(|n| {
                n.is_password
                    && n.control_type == chosen.control_type
                    && n.rect.iou(&chosen.rect) >= SAME_PLACE
            }),
        }
    }

    /// Looks for the control in `after`. `None` when its own name is not known, or the window
    /// can't be read now, so only its place can tell.
    pub fn find(
        &self,
        chosen: &Chosen,
        before: &WindowInfo,
        window: &WindowInfo,
        after: &Snapshot,
    ) -> Option<Place> {
        if self.unanswered(after) {
            return None;
        }
        let (moved, seen) = self.moved(&after.nodes);
        let with_window = (
            window.rect.left - before.rect.left,
            window.rect.top - before.rect.top,
        );
        let scrolled = moved.is_some_and(|m| !near(m, with_window));
        let gone = Some(Place::Gone { scrolled });
        if !self.own_name {
            return if scrolled { gone } else { None };
        }
        // Another page can have a control of the same name.
        let same_page = window.title == before.title;
        let view = after.view();
        let same: Vec<Rect> = matching(&after.nodes, &chosen.control_type, &chosen.name)
            .iter()
            .map(|n| n.rect.intersection(&view))
            .filter(|r| !r.is_empty())
            .collect();
        let at = |(dx, dy): (i32, i32)| {
            let r = &chosen.rect;
            let expected = Rect::new(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy);
            same.iter()
                .map(|r| (r.iou(&expected), *r))
                .filter(|(iou, _)| *iou >= SAME_PLACE)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, r)| Place::At(r))
        };
        // The only one of its name, still in its place: whatever happened around it.
        if !self.twins
            && same_page
            && let Some(found) = at(with_window)
        {
            return Some(found);
        }
        if let Some(m) = moved
            && (same_page || !scrolled)
            && let Some(found) = at(m)
        {
            return Some(found);
        }
        // Nothing around it has a name: its place is all there is.
        if self.named.is_empty()
            && let Some(found) = at(with_window)
        {
            return Some(found);
        }
        // The page was laid out anew. Only one that nothing can be mistaken for.
        if let [only] = same[..]
            && same_page
            && !self.twins
            && (seen || self.named.is_empty())
            && (only.width() - chosen.rect.width()).abs() <= SLACK
            && (only.height() - chosen.rect.height()).abs() <= SLACK
        {
            return Some(Place::At(only));
        }
        gone
    }

    /// What is at `rect` in `after` still has the control's own name. Another row that a
    /// scroll brought to the same place does not, and among several of that name what is
    /// around it must not have moved.
    pub fn is_still_at(
        &self,
        rect: &Rect,
        chosen: &Chosen,
        before: &WindowInfo,
        window: &WindowInfo,
        after: &Snapshot,
    ) -> bool {
        if !self.own_name || self.unanswered(after) {
            return true; // its place is all there is to go by
        }
        let named = matching(&after.nodes, &chosen.control_type, &chosen.name)
            .iter()
            .any(|n| n.rect.intersection(&after.view()).iou(rect) >= SAME_PLACE);
        let scrolled = || {
            let with_window = shift(&before.rect, &window.rect);
            let (moved, _) = self.moved(&after.nodes);
            moved.is_some_and(|m| !near(m, with_window))
        };
        named && !(self.twins && scrolled())
    }

    /// The window answered before and does not now, so nothing can be told from this read.
    pub fn unanswered(&self, after: &Snapshot) -> bool {
        self.answered && after.nodes.len() <= 1
    }

    /// This control was somewhere else when the guide pointed, so the page has scrolled
    /// under the pointer since.
    pub fn was_elsewhere(&self, node: &UiNode) -> bool {
        self.named.iter().any(|n| {
            n.control_type == node.control_type
                && same_text(&n.name, &node.name)
                && !near(shift(&n.rect, &node.rect), (0, 0))
        })
    }

    /// How far most of the nearest controls have moved, when most agree, and whether any
    /// of them is still there.
    fn moved(&self, nodes: &[UiNode]) -> (Option<(i32, i32)>, bool) {
        let shifts: Vec<(i32, i32)> = self
            .named
            .iter()
            .take(NEIGHBOURS)
            .filter_map(
                |n| match matching(nodes, &n.control_type, &n.name).as_slice() {
                    [one] => Some(shift(&n.rect, &one.rect)),
                    _ => None,
                },
            )
            .collect();
        let most = shifts
            .iter()
            .map(|s| (shifts.iter().filter(|o| near(**o, *s)).count(), *s))
            .max_by_key(|(votes, _)| *votes)
            .filter(|(votes, _)| votes * 2 > shifts.len())
            .map(|(_, s)| s);
        (most, !shifts.is_empty())
    }
}

/// Text in the chosen field, as the app reports it. Empty and none are the same.
pub fn value_at(chosen: &Chosen, nodes: &[UiNode]) -> Option<String> {
    nodes
        .iter()
        .filter(|n| n.control_type == chosen.control_type && !n.is_password)
        .find(|n| n.rect.iou(&chosen.rect) >= SAME_PLACE)
        .and_then(|n| n.value.clone())
        .filter(|v| !v.is_empty())
}

fn usable(n: &UiNode) -> bool {
    !n.offscreen
        && !n.rect.is_empty()
        && !n.name.trim().is_empty()
        && !HOLDERS.contains(&n.control_type.as_str())
}

fn matching<'a>(nodes: &'a [UiNode], control_type: &str, name: &str) -> Vec<&'a UiNode> {
    nodes
        .iter()
        .filter(|n| !n.offscreen && n.control_type == control_type && same_text(&n.name, name))
        .collect()
}

fn shift(from: &Rect, to: &Rect) -> (i32, i32) {
    (to.left - from.left, to.top - from.top)
}

fn near(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() <= SLACK && (a.1 - b.1).abs() <= SLACK
}
