//! The order in which a window's accessibility tree is read, and where to stop.
//!
//! Plain Rust over the [`Element`] trait, so the limits are tested on every OS.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::platform::{SeeError, WalkLimits};
use super::types::UiNode;

/// One element of an app's accessibility tree.
pub trait Element: Sized {
    fn node(&self, depth: u32, parent: Option<usize>) -> UiNode;

    /// Its children one by one, so reading can stop at a limit.
    fn children(&self) -> impl Iterator<Item = Self>;

    /// Its children that are on screen, asked for at once. `None` when the app can't
    /// answer that.
    fn shown_children(&self) -> Option<Vec<Self>>;

    /// Its children that are scrolled away or hidden, asked for at once.
    fn hidden_children(&self) -> Vec<Self>;
}

/// Web pages nest their controls deeper than apps do.
const WEB_DEPTH: u32 = 40;

/// Time for looking inside hidden page elements, after everything else is read.
const HIDDEN_BUDGET: Duration = Duration::from_millis(700);

/// Reads the tree breadth first, parents before children.
///
/// With `web`, whatever is inside a page (`Document`) and scrolled out of view is
/// left for last: a long article has thousands of such elements, and they would use
/// up the limits before the part on screen is reached. They are still looked into,
/// for a short time, because a page may hang a visible pop-up or a bar that stays in
/// place under an element that is itself out of view. Only what is visible is kept.
pub fn walk<E: Element>(root: E, limits: &WalkLimits, web: bool) -> Vec<UiNode> {
    let deadline = Instant::now() + Duration::from_millis(limits.budget_ms);
    let max_depth = if web {
        limits.max_depth.max(WEB_DEPTH)
    } else {
        limits.max_depth
    };
    let mut nodes = vec![root.node(0, None)];
    let mut in_page = vec![false];
    let mut queue = VecDeque::from([(root, 0usize, 0u32)]);
    // Page elements whose hidden children have not been looked into, with the nearest
    // kept element above them.
    let mut later: VecDeque<(E, usize, u32)> = VecDeque::new();
    let mut hidden_deadline = None;
    loop {
        let Some((el, index, depth)) = queue.pop_front() else {
            // Everything visible is read. Look under one more hidden element.
            let until = *hidden_deadline
                .get_or_insert_with(|| deadline.min(Instant::now() + HIDDEN_BUDGET));
            let Some((el, index, depth)) = later.pop_front() else {
                break;
            };
            if nodes.len() >= limits.max_nodes || Instant::now() > until {
                break;
            }
            if depth >= max_depth {
                continue;
            }
            for hidden in el.hidden_children() {
                if Instant::now() > until {
                    break;
                }
                for c in hidden.shown_children().unwrap_or_default() {
                    if nodes.len() >= limits.max_nodes {
                        break;
                    }
                    nodes.push(c.node(depth + 2, Some(index)));
                    in_page.push(true);
                    queue.push_back((c, nodes.len() - 1, depth + 2));
                }
                later.push_back((hidden, index, depth + 1));
            }
            continue;
        };
        if depth >= max_depth || nodes.len() >= limits.max_nodes || Instant::now() > deadline {
            continue;
        }
        // Do not descend into hidden, empty subtrees. Paint's open menus sit under a
        // `Window` that says it is hidden and empty, so those are looked into.
        let n = &nodes[index];
        if index > 0 && n.offscreen && n.rect.is_empty() && n.control_type != "Window" {
            continue;
        }
        let page = web && (in_page[index] || n.control_type == "Document");
        let full =
            |nodes: &Vec<UiNode>| nodes.len() >= limits.max_nodes || Instant::now() > deadline;
        if page && let Some(shown) = el.shown_children() {
            for c in shown.into_iter().take(limits.max_children_per_node) {
                if full(&nodes) {
                    break;
                }
                nodes.push(c.node(depth + 1, Some(index)));
                in_page.push(true);
                queue.push_back((c, nodes.len() - 1, depth + 1));
            }
            later.push_back((el, index, depth));
            continue;
        }
        for c in el.children().take(limits.max_children_per_node) {
            if full(&nodes) {
                break;
            }
            nodes.push(c.node(depth + 1, Some(index)));
            in_page.push(page);
            queue.push_back((c, nodes.len() - 1, depth + 1));
        }
    }
    nodes
}

/// Whether anything inside a web page was read. A browser builds its page's tree only
/// once something asks for it, so the first read after it starts has the toolbar alone.
pub fn has_page(nodes: &[UiNode]) -> bool {
    nodes.iter().any(|n| {
        n.parent
            .and_then(|p| nodes.get(p))
            .is_some_and(|p| p.control_type == "Document")
    })
}

/// Whether a window gave any control of its own: a named one outside the title bar,
/// which Windows itself adds. LibreOffice builds its tree only once something asks for
/// it, so the first read after it starts can have the title bar alone.
pub fn has_controls(nodes: &[UiNode]) -> bool {
    let in_title_bar = |mut at: usize| {
        while let Some(up) = nodes[at].parent {
            if nodes[at].control_type == "TitleBar" {
                return true;
            }
            at = up;
        }
        false
    };
    nodes.iter().enumerate().skip(1).any(|(i, n)| {
        !n.name.trim().is_empty()
            && !matches!(n.control_type.as_str(), "Pane" | "Window")
            && !in_title_bar(i)
    })
}

/// Reads a window again, `wait` apart and at most `tries` times more, until it is
/// `ready`. The last read counts, ready or not.
pub fn read_until(
    ready: impl Fn(&[UiNode]) -> bool,
    tries: u32,
    wait: Duration,
    mut read: impl FnMut() -> Result<Vec<UiNode>, SeeError>,
) -> Result<Vec<UiNode>, SeeError> {
    let mut nodes = read()?;
    for _ in 0..tries {
        if ready(&nodes) {
            break;
        }
        std::thread::sleep(wait);
        nodes = read()?;
    }
    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::see::types::Rect;

    #[derive(Clone)]
    struct Fake {
        control_type: &'static str,
        name: String,
        shown: bool,
        empty: bool,
        children: Vec<Fake>,
    }

    fn el(control_type: &'static str, name: &str, children: Vec<Fake>) -> Fake {
        Fake {
            control_type,
            name: name.into(),
            shown: true,
            empty: false,
            children,
        }
    }

    impl Fake {
        fn hidden(mut self) -> Fake {
            self.shown = false;
            self
        }
        fn empty(mut self) -> Fake {
            self.empty = true;
            self
        }
    }

    impl Element for Fake {
        fn node(&self, depth: u32, parent: Option<usize>) -> UiNode {
            UiNode {
                control_type: self.control_type.into(),
                name: self.name.clone(),
                rect: if self.empty {
                    Rect::default()
                } else {
                    Rect::from_xywh(0, 0, 10, 10)
                },
                offscreen: !self.shown,
                depth,
                parent,
                ..Default::default()
            }
        }
        fn children(&self) -> impl Iterator<Item = Self> {
            self.children.clone().into_iter()
        }
        fn shown_children(&self) -> Option<Vec<Self>> {
            Some(self.children.iter().filter(|c| c.shown).cloned().collect())
        }
        fn hidden_children(&self) -> Vec<Self> {
            self.children.iter().filter(|c| !c.shown).cloned().collect()
        }
    }

    fn names(nodes: &[UiNode]) -> Vec<&str> {
        nodes.iter().map(|n| n.name.as_str()).collect()
    }

    fn paragraphs(n: usize) -> Vec<Fake> {
        (0..n)
            .map(|i| el("Text", &format!("p{i}"), vec![]).hidden())
            .collect()
    }

    #[test]
    fn a_long_page_does_not_use_up_the_limits() {
        let mut body = paragraphs(5000);
        body.push(el("Hyperlink", "See also", vec![]));
        let page = el("Document", "Article", vec![el("Group", "body", body)]);
        let window = el("Window", "Browser", vec![page]);
        let limits = WalkLimits::default();
        let read = walk(window.clone(), &limits, true);
        assert_eq!(names(&read), ["Browser", "Article", "body", "See also"]);
        // Read as an app, the same tree stops before the link.
        let read = walk(window, &limits, false);
        assert!(!names(&read).contains(&"See also"));
    }

    #[test]
    fn a_visible_pop_up_under_a_hidden_element_is_found() {
        let dialog = el("Group", "dialog", vec![el("Button", "Accept", vec![])]);
        // Two hidden elements deep.
        let holder = el(
            "Group",
            "outer",
            vec![el("Group", "inner", vec![dialog]).hidden()],
        );
        let page = el("Document", "Shop", vec![holder.hidden()]);
        let read = walk(
            el("Window", "Browser", vec![page]),
            &WalkLimits::default(),
            true,
        );
        assert_eq!(names(&read), ["Browser", "Shop", "dialog", "Accept"]);
        assert_eq!(read[2].parent, Some(1));
        assert_eq!(read[3].parent, Some(2));
    }

    #[test]
    fn hidden_empty_parts_are_skipped_but_not_paints_menu() {
        let menu = |t| el(t, "Pop-up", vec![el("MenuItem", "Save as", vec![])]);
        let host = |t| el("Window", "Paint", vec![menu(t).hidden().empty()]);
        let limits = WalkLimits::default();
        let read = walk(host("Window"), &limits, false);
        assert_eq!(names(&read), ["Paint", "Pop-up", "Save as"]);
        let read = walk(host("Pane"), &limits, false);
        assert_eq!(names(&read), ["Paint", "Pop-up"]);
    }

    #[test]
    fn a_page_counts_once_it_has_content() {
        let limits = WalkLimits::default();
        let bar = || el("ToolBar", "bar", vec![el("Button", "Back", vec![])]);
        let read = |parts| walk(el("Window", "Browser", parts), &limits, true);
        assert!(!has_page(&read(vec![bar()])));
        assert!(!has_page(&read(vec![bar(), el("Document", "", vec![])])));
        let page = el("Document", "Shop", vec![el("Button", "Buy", vec![])]);
        assert!(has_page(&read(vec![bar(), page])));
    }

    /// A LibreOffice window before it has built its tree: what Windows adds, no more.
    fn bare() -> Vec<Fake> {
        let system = el("MenuItem", "System", vec![]);
        let bar = vec![
            el("MenuBar", "System", vec![system]),
            el("Button", "Close", vec![]),
        ];
        vec![el("TitleBar", "Untitled 1", bar), el("Pane", "", vec![])]
    }

    fn app(parts: Vec<Fake>) -> Vec<UiNode> {
        let window = el("Window", "Untitled 1", parts);
        walk(window, &WalkLimits::default(), false)
    }

    #[test]
    fn a_title_bar_alone_is_not_a_window_with_controls() {
        assert!(!has_controls(&app(vec![])));
        assert!(!has_controls(&app(bare())));
        let mut full = bare();
        let menu = el("MenuItem", "File", vec![]);
        full.push(el("Pane", "", vec![el("MenuBar", "", vec![menu])]));
        assert!(has_controls(&app(full)));
        // A small dialog has few, and counts.
        let mut small = bare();
        small.push(el("Button", "OK", vec![]));
        assert!(has_controls(&app(small)));
    }

    #[test]
    fn a_window_is_read_again_until_it_has_controls() {
        let mut full = bare();
        full.push(el("Button", "Table", vec![]));
        // Reads made, and whether the button was there, when it comes with read `at`.
        let run = |at: u32| {
            let mut reads = 0;
            let got = read_until(has_controls, 3, Duration::ZERO, || {
                reads += 1;
                Ok(app(if reads >= at { full.clone() } else { bare() }))
            });
            (reads, has_controls(&got.unwrap()))
        };
        assert_eq!(run(1), (1, true));
        assert_eq!(run(2), (2, true));
        assert_eq!(run(4), (4, true));
        assert_eq!(run(9), (4, false));
    }

    #[test]
    fn a_window_that_closes_meanwhile_is_an_error() {
        let mut reads = 0;
        let got = read_until(has_controls, 3, Duration::ZERO, || {
            reads += 1;
            if reads == 1 {
                Ok(app(bare()))
            } else {
                Err(SeeError::WindowGone)
            }
        });
        assert!(matches!(got, Err(SeeError::WindowGone)));
    }

    #[test]
    fn limits_hold() {
        let window = el(
            "Window",
            "App",
            (0..50).map(|_| el("Button", "b", vec![])).collect(),
        );
        let limits = WalkLimits {
            max_nodes: 10,
            ..WalkLimits::default()
        };
        assert_eq!(walk(window.clone(), &limits, false).len(), 10);
        let limits = WalkLimits {
            max_children_per_node: 5,
            ..WalkLimits::default()
        };
        assert_eq!(walk(window, &limits, false).len(), 6);
    }
}
