//! Open menus.
//!
//! A menu is its own small window, outside the picture of the app window and often
//! past its edge. This puts the open ones into the picture, and makes the tree's
//! menu rows match them.
//!
//! LibreOffice in Arabic mirrors its boxes (see [`super::geometry`]), but a submenu
//! is not even at the mirror image: it is reported as if it had opened on the other
//! side. Its rows have the right height, so each open menu is matched to its window
//! by height and width, and takes its place from side to side from that window.

use super::types::{Image, Rect, UiNode};

/// A menu or drop-down window belonging to the window being read.
#[derive(Debug, Clone)]
pub struct Popup {
    pub rect: Rect,
    /// `None` when it could not be captured.
    pub image: Option<Image>,
}

/// Largest difference between a menu's rows and its window, at 100% scale.
const EDGE_SLACK: f64 = 10.0;
const WIDTH_SLACK: f64 = 24.0;

/// Whether each node is a menu's content: under a `Menu` or an opened `MenuItem`.
fn in_menu(nodes: &[UiNode]) -> Vec<bool> {
    under(nodes, |t| matches!(t, "Menu" | "MenuItem"))
}

/// Whether each node is under an opened `MenuItem`, as LibreOffice nests its menus.
pub fn under_menu_item(nodes: &[UiNode]) -> Vec<bool> {
    under(nodes, |t| t == "MenuItem")
}

fn under(nodes: &[UiNode], is: impl Fn(&str) -> bool) -> Vec<bool> {
    let mut out = vec![false; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        out[i] = n
            .parent
            .filter(|&p| p < i)
            .is_some_and(|p| out[p] || is(&nodes[p].control_type));
    }
    out
}

/// The window's picture with its open menus drawn on top, and the areas of the menus
/// drawn. `popups` are in front-to-back order.
pub fn compose(window: Rect, image: Image, popups: &[Popup]) -> (Image, Vec<Rect>) {
    let shown: Vec<_> = popups
        .iter()
        .filter_map(|p| Some((p.rect, p.image.as_ref().filter(|i| i.is_valid())?)))
        .collect();
    if shown.is_empty() || !image.is_valid() {
        return (image, Vec::new());
    }
    let view = shown.iter().fold(window, |a, (r, _)| a.union(r));
    let mut out = Image::filled(
        view.width() as u32,
        view.height() as u32,
        [128, 128, 128, 255],
    );
    paste(&mut out, view, window, &image);
    for (rect, img) in shown.iter().rev() {
        paste(&mut out, view, *rect, img);
    }
    (out, shown.into_iter().map(|(r, _)| r).collect())
}

fn paste(out: &mut Image, view: Rect, at: Rect, img: &Image) {
    let x0 = (at.left - view.left).max(0) as usize;
    let y0 = (at.top - view.top).max(0) as usize;
    let w = (img.width as usize).min((out.width as usize).saturating_sub(x0));
    let h = (img.height as usize).min((out.height as usize).saturating_sub(y0));
    let (from, to) = (img.width as usize * 4, out.width as usize * 4);
    for y in 0..h {
        let d = (y0 + y) * to + x0 * 4;
        out.bgra[d..d + w * 4].copy_from_slice(&img.bgra[y * from..y * from + w * 4]);
    }
}

/// Matches each open LibreOffice menu to its window. In a `mirrored` window the rows
/// move onto it, and a menu with no window of its own is hidden, because its place
/// is not known. Rows past the edge of the app window are reported as off screen
/// although the menu shows them, so they count too. The row under the mouse, reported as `Custom`, becomes a menu item
/// like the others.
pub fn place(nodes: &mut [UiNode], popups: &[Popup], scale: f64, mirrored: bool) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let mut menus: Vec<Vec<usize>> = (1..nodes.len())
        .filter(|&parent| nodes[parent].control_type == "MenuItem")
        .map(|parent| {
            (parent + 1..nodes.len())
                .filter(|&i| {
                    nodes[i].parent == Some(parent)
                        && !nodes[i].rect.is_empty()
                        && nodes[i].control_type != "Text"
                })
                .collect()
        })
        .filter(|rows: &Vec<usize>| !rows.is_empty())
        .collect();
    // Menus with a row in view choose their window first. One with none is either
    // closed, or open entirely past the window's edge.
    menus.sort_by_key(|rows| rows.iter().all(|&i| nodes[i].offscreen));

    let mut taken = vec![false; popups.len()];
    for rows in menus {
        let menu = rows
            .iter()
            .fold(Rect::default(), |a, &i| a.union(&nodes[i].rect));
        let found = popups
            .iter()
            .enumerate()
            .filter(|(k, _)| !taken[*k])
            .filter_map(|(k, p)| {
                let edges = (menu.top - p.rect.top).abs() + (menu.bottom - p.rect.bottom).abs();
                let width = (menu.width() - p.rect.width()).abs();
                let fits = f64::from((menu.top - p.rect.top).abs()) <= EDGE_SLACK * scale
                    && f64::from((menu.bottom - p.rect.bottom).abs()) <= EDGE_SLACK * scale
                    && f64::from(width) <= WIDTH_SLACK * scale
                    // A mirrored menu's own side-to-side place says nothing.
                    && (mirrored
                        || f64::from((menu.left - p.rect.left).abs()) <= WIDTH_SLACK * scale);
                fits.then_some((edges + width, k))
            })
            .min();
        let Some((_, k)) = found else {
            if mirrored {
                for i in rows {
                    nodes[i].offscreen = true;
                    nodes[i].rect = Rect::default();
                }
            }
            continue;
        };
        taken[k] = true;
        let popup = popups[k].rect;
        let margin = (popup.width() - menu.width()) / 2;
        for i in rows {
            let n = &mut nodes[i];
            n.offscreen = false;
            if n.control_type == "Custom" && !n.name.trim().is_empty() {
                n.control_type = "MenuItem".into();
            }
            if mirrored {
                let left = popup.left + margin + (menu.right - n.rect.right);
                n.rect = Rect::from_xywh(left, n.rect.top, n.rect.width(), n.rect.height());
            }
        }
    }
}

/// Shows the rows of a list that opened under a button, such as Calc's Select Function.
/// LibreOffice in Arabic reports them as off screen. Rows that fill an open window from
/// top to bottom and from side to side are the ones in it.
pub fn show_button_lists(nodes: &mut [UiNode], popups: &[Popup], scale: f64) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let in_menu = under_menu_item(nodes);
    for parent in 0..nodes.len() {
        let rows: Vec<usize> = (parent + 1..nodes.len())
            .filter(|&i| {
                nodes[i].parent == Some(parent)
                    && nodes[i].control_type == "MenuItem"
                    && !nodes[i].rect.is_empty()
                    && !in_menu[i]
            })
            .collect();
        if rows.len() < 2 || !rows.iter().all(|&i| nodes[i].offscreen) {
            continue;
        }
        let list = rows
            .iter()
            .fold(Rect::default(), |a, &i| a.union(&nodes[i].rect));
        let Some(popup) = popups.iter().find(|p| {
            let near = |a: i32, b: i32, slack: f64| f64::from((a - b).abs()) <= slack * scale;
            near(list.top, p.rect.top, EDGE_SLACK)
                && near(list.bottom, p.rect.bottom, EDGE_SLACK)
                && near(list.left, p.rect.left, EDGE_SLACK)
                && near(list.right, p.rect.right, EDGE_SLACK)
        }) else {
            continue;
        };
        for (i, n) in nodes.iter_mut().enumerate().skip(1) {
            if rows.contains(&i) {
                n.offscreen = false;
            } else if !n.is_password && holds(popup, &n.rect) {
                n.offscreen = true;
            }
        }
    }
}

/// The lists open under a combo box, each with its rows. A closed one has none.
pub fn open_lists(nodes: &[UiNode]) -> Vec<Vec<usize>> {
    (1..nodes.len())
        .filter(|&i| {
            let combo = nodes[i].parent.map(|p| nodes[p].control_type.as_str());
            nodes[i].control_type == "List" && combo == Some("ComboBox")
        })
        .map(|list| {
            let within = descendants(nodes, list);
            let rows = (list + 1..nodes.len()).filter(|&i| within[i]);
            std::iter::once(list).chain(rows).collect()
        })
        .collect()
}

/// Puts the open `lists` of a small mirrored LibreOffice window where they are drawn. A
/// list is a window of its own, opened from the small one, so it is mirrored around the
/// middle of that one (`centre`) and not around the line of the other controls. `told`
/// holds the boxes as reported. What a list covers is hidden, and so are its rows that are
/// scrolled out of view, and a list that fits no open window.
pub fn place_lists(
    nodes: &mut [UiNode],
    told: &[Rect],
    lists: &[Vec<usize>],
    popups: &[Popup],
    centre: f64,
    scale: f64,
) {
    let slack = EDGE_SLACK * if scale > 0.0 { scale } else { 1.0 };
    let near = |a: i32, b: i32| f64::from((a - b).abs()) <= slack;
    for list in lists {
        let drawn = super::geometry::mirror(&told[list[0]], centre);
        let popup = popups.iter().find(|p| {
            near(drawn.left, p.rect.left)
                && near(drawn.right, p.rect.right)
                && near(drawn.top, p.rect.top)
                && near(drawn.bottom, p.rect.bottom)
        });
        for &i in list {
            nodes[i].rect = super::geometry::mirror(&told[i], centre);
            nodes[i].offscreen = !popup.is_some_and(|p| holds(p, &nodes[i].rect));
        }
        let Some(popup) = popup else { continue };
        for (i, n) in nodes.iter_mut().enumerate().skip(1) {
            if !list.contains(&i) && !n.is_password && holds(popup, &n.rect) {
                n.offscreen = true;
            }
        }
    }
}

/// Hides controls that an open menu covers. Only for popups known to hold a menu:
/// in any other drop-down the content cannot be told from what is behind it.
pub fn hide_covered(nodes: &mut [UiNode], popups: &[Popup]) {
    let menu = in_menu(nodes);
    for p in popups {
        let rows = (0..nodes.len())
            .filter(|&i| {
                menu[i]
                    && !nodes[i].offscreen
                    && nodes[i].control_type == "MenuItem"
                    && holds(p, &nodes[i].rect)
            })
            .count();
        if rows < 2 {
            continue;
        }
        for i in 1..nodes.len() {
            // Password boxes stay, so they are always painted over.
            if !menu[i] && !nodes[i].is_password && holds(p, &nodes[i].rect) {
                nodes[i].offscreen = true;
            }
        }
    }
}

/// The window class of a LibreOffice drop-down, such as the one under a toolbar button.
const DROP_DOWN_CLASS: &str = "SALTMPSUBFRAME";

/// Writer's Table button opens a grid of this many squares to pick a size from.
const GRID_COLUMNS: i32 = 10;
const GRID_ROWS: i32 = 15;

/// What the grid says about itself in the list of controls. The models read it, and the
/// brain finds the square to press by it (`point/size_grid.py`).
pub const TABLE_SIZES: &str = "sizes: 10 columns x 15 rows";
/// In Arabic the first column is on the right.
pub const TABLE_SIZES_RTL: &str = "sizes: 10 columns x 15 rows, from right";

/// Hides what an open LibreOffice drop-down covers, and its second copy: in Arabic it is
/// listed under its button as well, and the copy under its own pane is off screen.
pub fn hide_behind_drop_downs(nodes: &mut [UiNode], popups: &[Popup]) {
    for popup in popups {
        let Some((root, within)) = drop_down_in(nodes, popup) else {
            continue;
        };
        // It is in a window that shows, whatever the app says about its content.
        let shows = |i: usize| within[i] && !nodes[i].offscreen && !has_children(nodes, i);
        if !(0..nodes.len()).any(shows) {
            for i in 1..nodes.len() {
                if within[i] && !nodes[i].rect.is_empty() {
                    nodes[i].offscreen = false;
                }
            }
        }
        for i in 1..nodes.len() {
            if i != root && !within[i] && !nodes[i].is_password && holds(popup, &nodes[i].rect) {
                nodes[i].offscreen = true;
            }
        }
    }
}

/// Names the grid of squares under Writer's Table button. LibreOffice reports it as one
/// box with no name and no squares, so it is known by its shape: 10 by 15 equal squares.
pub fn name_table_grid(nodes: &mut [UiNode], popups: &[Popup]) {
    for popup in popups {
        let Some((root, within)) = drop_down_in(nodes, popup) else {
            continue;
        };
        let grid = (1..nodes.len()).find(|&i| {
            within[i]
                && nodes[i].control_type == "Custom"
                && nodes[i].name.trim().is_empty()
                && !has_children(nodes, i)
                && is_table_grid(&nodes[i].rect)
        });
        if let Some(i) = grid {
            let name = nodes[root].name.clone();
            let rtl = name.chars().any(is_rtl);
            nodes[i].value = Some(if rtl { TABLE_SIZES_RTL } else { TABLE_SIZES }.into());
            nodes[i].name = name;
            // The boxes around it have the same name, and no square to press.
            let mut around = nodes[i].parent;
            while let Some(b) = around.filter(|b| *b == root || within[*b]) {
                nodes[b].offscreen = true;
                around = nodes[b].parent;
            }
        }
    }
}

/// A letter of a language written from right to left (Hebrew and Arabic blocks).
fn is_rtl(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

fn is_table_grid(r: &Rect) -> bool {
    let side = r.width() / GRID_COLUMNS;
    // One line more than the squares, and a pixel either way for rounding.
    side >= 10
        && (r.width() - side * GRID_COLUMNS) <= 3
        && (r.height() - side * GRID_ROWS).abs() <= 3
}

fn descendants(nodes: &[UiNode], root: usize) -> Vec<bool> {
    let mut out = vec![false; nodes.len()];
    for i in root + 1..nodes.len() {
        out[i] = nodes[i].parent.is_some_and(|p| p == root || out[p]);
    }
    out
}

fn has_children(nodes: &[UiNode], i: usize) -> bool {
    nodes.iter().any(|n| n.parent == Some(i))
}

/// The drop-down that `popup` shows: its root and what is under it. The root is a pane of
/// its own, or a box under the button that opened it. Of two copies, the one on screen.
fn drop_down_in(nodes: &[UiNode], popup: &Popup) -> Option<(usize, Vec<bool>)> {
    let opener = |i: usize| matches!(nodes[i].control_type.as_str(), "Button" | "SplitButton");
    let mut found = None;
    for root in 1..nodes.len() {
        let n = &nodes[root];
        let pane = n.control_type == "Pane" && n.class_name == DROP_DOWN_CLASS;
        if !pane && !(n.control_type == "Custom" && n.parent.is_some_and(opener)) {
            continue;
        }
        let within = descendants(nodes, root);
        // Only what it holds counts: in Arabic its own box can be on the wrong side.
        let ends: Vec<usize> = (0..nodes.len())
            .filter(|&i| within[i] && !nodes[i].rect.is_empty() && !has_children(nodes, i))
            .collect();
        if ends.is_empty() || !ends.iter().all(|&i| holds(popup, &nodes[i].rect)) {
            continue;
        }
        if ends.iter().any(|&i| !nodes[i].offscreen) {
            return Some((root, within));
        }
        found.get_or_insert((root, within));
    }
    found
}

fn holds(p: &Popup, r: &Rect) -> bool {
    let (x, y) = r.center();
    !r.is_empty()
        && x >= f64::from(p.rect.left)
        && x < f64::from(p.rect.right)
        && y >= f64::from(p.rect.top)
        && y < f64::from(p.rect.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::see::candidates;

    fn node(t: &str, name: &str, r: Rect, parent: Option<usize>) -> UiNode {
        UiNode {
            control_type: t.into(),
            name: name.into(),
            rect: r,
            enabled: true,
            parent,
            ..Default::default()
        }
    }

    fn popup(l: i32, t: i32, r: i32, b: i32) -> Popup {
        Popup {
            rect: Rect::new(l, t, r, b),
            image: None,
        }
    }

    /// Arabic Calc as measured: window (0,0)-(1360,1000), Format menu and its Text
    /// submenu open. The menu bar item is already flipped; the rows are as reported.
    fn arabic_calc() -> (Vec<UiNode>, Vec<Popup>) {
        let nodes = vec![
            node("Window", "Calc", Rect::new(0, 0, 1360, 1000), None),
            node("MenuItem", "تنسيق", Rect::new(1139, 30, 1186, 52), Some(0)),
            node("MenuItem", "نص", Rect::new(177, 55, 376, 77), Some(1)),
            node("MenuItem", "تجميع", Rect::new(177, 651, 376, 673), Some(1)),
            node("Custom", "غامق", Rect::new(1185, 54, 1374, 76), Some(2)),
            node(
                "MenuItem",
                "كاتاكانا",
                Rect::new(1185, 518, 1374, 540),
                Some(2),
            ),
            node(
                "Button",
                "Covered",
                Rect::new(1000, 100, 1024, 124),
                Some(0),
            ),
            node("Button", "Clear", Rect::new(100, 100, 124, 124), Some(0)),
        ];
        // Front to back: the submenu, then the menu.
        let popups = vec![popup(795, 52, 986, 544), popup(984, 53, 1185, 677)];
        (nodes, popups)
    }

    /// Calc's Sort in Arabic, moved 60 px to the right with its first list open, as measured.
    #[test]
    fn an_open_list_goes_by_the_window_it_was_opened_from() {
        let told = vec![
            node("Window", "فرز", Rect::new(607, 226, 1112, 726), None),
            node("ComboBox", "عمود", Rect::new(713, 300, 905, 323), Some(0)),
            node("List", "عمود", Rect::new(833, 322, 1025, 443), Some(1)),
            node("ListItem", "الشهر", Rect::new(833, 339, 1025, 356), Some(2)),
            node("ListItem", "الدخل", Rect::new(833, 356, 1025, 373), Some(2)),
            // Scrolled out of view.
            node("ListItem", "آخر", Rect::new(833, 492, 1025, 509), Some(2)),
            // The second column's field, behind the list.
            node("ComboBox", "عمود", Rect::new(713, 372, 905, 395), Some(0)),
            node("Edit", "عمود", Rect::new(713, 372, 905, 395), Some(6)),
            node("Button", "حسنا", Rect::new(803, 682, 888, 712), Some(0)),
        ];
        let boxes: Vec<Rect> = told.iter().map(|n| n.rect).collect();
        let lists = open_lists(&told);
        assert_eq!(lists, [vec![2, 3, 4, 5]]);
        let place = |popups: &[Popup]| {
            let mut nodes = told.clone();
            for n in nodes.iter_mut().skip(1) {
                n.rect = crate::see::geometry::mirror(&n.rect, 800.0);
            }
            place_lists(&mut nodes, &boxes, &lists, popups, 859.5, 1.0);
            nodes
        };
        let nodes = place(&[popup(694, 322, 886, 443)]);
        assert_eq!(nodes[1].rect, Rect::new(695, 300, 887, 323));
        assert_eq!(nodes[3].rect, Rect::new(694, 339, 886, 356));
        assert_eq!(nodes[4].rect, Rect::new(694, 356, 886, 373));
        let hidden: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].offscreen).collect();
        assert_eq!(hidden, [5, 6, 7], "a row out of view and the covered field");
        // No open window fits the list: its rows aren't used.
        let nodes = place(&[]);
        let hidden: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].offscreen).collect();
        assert_eq!(hidden, [2, 3, 4, 5]);
    }

    /// Arabic Calc as measured, with the list under Select Function open. The boxes are
    /// already flipped; the rows are reported as off screen.
    #[test]
    fn a_list_under_a_button_is_read() {
        let calc = || {
            let mut nodes = vec![
                node("Window", "Calc", Rect::new(0, 0, 1920, 1032), None),
                node(
                    "Button",
                    "اختر دالة",
                    Rect::new(1712, 128, 1738, 152),
                    Some(0),
                ),
                node("DataItem", "B3", Rect::new(1640, 200, 1700, 220), Some(0)),
            ];
            for k in 0..11 {
                let top = 154 + k * 22;
                let r = Rect::new(1632, top, 1736, top + 22);
                nodes.push(node("MenuItem", &format!("دالة {k}"), r, Some(1)));
                nodes.last_mut().unwrap().offscreen = true;
            }
            nodes
        };
        let shown = |nodes: &[UiNode]| nodes[3..].iter().filter(|n| !n.offscreen).count();

        let mut nodes = calc();
        show_button_lists(&mut nodes, &[popup(1632, 152, 1738, 400)], 1.0);
        assert_eq!(shown(&nodes), 11);
        assert!(nodes[2].offscreen, "covered by the list");
        assert!(!nodes[1].offscreen);
        // No such window is open, or it is another one.
        for popups in [
            vec![],
            vec![popup(182, 152, 288, 400)],
            vec![popup(1632, 152, 1738, 300)],
        ] {
            let mut nodes = calc();
            show_button_lists(&mut nodes, &popups, 1.0);
            assert_eq!(shown(&nodes), 0);
            assert!(!nodes[2].offscreen);
        }
    }

    #[test]
    fn arabic_menus_move_onto_their_windows() {
        let (mut nodes, popups) = arabic_calc();
        place(&mut nodes, &popups, 1.0, true);
        assert_eq!(nodes[2].rect, Rect::new(985, 55, 1184, 77));
        assert_eq!(nodes[3].rect, Rect::new(985, 651, 1184, 673));
        assert_eq!(nodes[4].rect, Rect::new(796, 54, 985, 76));
        assert_eq!(nodes[5].rect, Rect::new(796, 518, 985, 540));
        // The highlighted row is a menu item like the others.
        assert_eq!(nodes[4].control_type, "MenuItem");
        hide_covered(&mut nodes, &popups);
        assert!(nodes[6].offscreen);
        assert!(!nodes[7].offscreen && !nodes[4].offscreen);
    }

    #[test]
    fn rows_past_the_windows_edge_are_kept() {
        // A window 500 px high: the lower rows show in the menu, but are reported off
        // screen, and the submenu opened entirely past the edge.
        for hidden in [vec![3, 5], vec![3, 4, 5]] {
            let (mut nodes, popups) = arabic_calc();
            for i in hidden {
                nodes[i].offscreen = true;
            }
            place(&mut nodes, &popups, 1.0, true);
            assert_eq!(nodes[3].rect, Rect::new(985, 651, 1184, 673));
            assert_eq!(nodes[5].rect, Rect::new(796, 518, 985, 540));
            assert!(nodes[2..=5].iter().all(|n| !n.offscreen));
        }
    }

    #[test]
    fn a_closed_menu_does_not_take_an_open_ones_window() {
        let (mut nodes, popups) = arabic_calc();
        // Closed, earlier in the tree, and reported in the same place.
        let mut all = nodes[..2].to_vec();
        all.push(node(
            "MenuItem",
            "ملف",
            Rect::new(1190, 30, 1230, 52),
            Some(0),
        ));
        for y in [55, 651] {
            let mut row = node("MenuItem", "مغلق", Rect::new(177, y, 376, y + 22), Some(2));
            row.offscreen = true;
            all.push(row);
        }
        all[1].name = "closed first".into();
        let format = all.len();
        all.push(nodes[1].clone());
        for mut n in nodes.drain(2..4) {
            n.parent = Some(format);
            all.push(n);
        }
        place(&mut all, &popups[1..], 1.0, true);
        assert!(all[3].offscreen && all[4].offscreen);
        assert_eq!(all[format + 1].rect, Rect::new(985, 55, 1184, 77));
    }

    #[test]
    fn a_mirrored_menu_without_its_window_is_hidden() {
        let (mut nodes, popups) = arabic_calc();
        place(&mut nodes, &popups[1..], 1.0, true);
        assert!(!nodes[3].offscreen);
        assert!(nodes[4].offscreen && nodes[5].offscreen);
    }

    #[test]
    fn english_menus_stay_where_they_are() {
        let mut nodes = vec![
            node("Window", "Calc", Rect::new(0, 0, 1360, 1000), None),
            node("MenuItem", "Format", Rect::new(166, 30, 213, 52), Some(0)),
            node("MenuItem", "Text", Rect::new(166, 55, 389, 77), Some(1)),
            node("MenuItem", "Group", Rect::new(166, 651, 389, 673), Some(1)),
        ];
        let before = nodes.clone();
        place(&mut nodes, &[popup(164, 53, 389, 677)], 1.0, false);
        assert_eq!(nodes, before);
    }

    #[test]
    fn a_closed_english_menu_is_not_opened_by_a_list_of_the_same_size() {
        let mut row = node("MenuItem", "Closed", Rect::new(166, 55, 389, 77), Some(1));
        row.offscreen = true;
        let mut nodes = vec![
            node("Window", "Calc", Rect::new(0, 0, 1360, 1000), None),
            node("MenuItem", "File", Rect::new(166, 30, 213, 52), Some(0)),
            row,
        ];
        let before = nodes.clone();
        place(&mut nodes, &[popup(600, 53, 825, 81)], 1.0, false);
        assert_eq!(nodes, before);
        // Where the menu says it is, the same window is the menu's.
        place(&mut nodes, &[popup(164, 53, 389, 81)], 1.0, false);
        assert!(!nodes[2].offscreen);
    }

    #[test]
    fn a_popup_without_a_menu_hides_nothing() {
        let mut nodes = vec![
            node("Window", "Calc", Rect::new(0, 0, 1360, 1000), None),
            node("ListItem", "Arial", Rect::new(100, 100, 200, 120), Some(0)),
        ];
        hide_covered(&mut nodes, &[popup(90, 90, 300, 400)]);
        assert!(!nodes[1].offscreen);
    }

    #[test]
    fn menus_are_drawn_over_the_window_and_past_its_edge() {
        let px = |i: &Image, x: usize, y: usize| i.bgra[(y * i.width as usize + x) * 4];
        let window = Rect::new(100, 100, 110, 110);
        let back = Popup {
            rect: Rect::new(108, 104, 114, 108),
            image: Some(Image::filled(6, 4, [20, 0, 0, 255])),
        };
        let front = Popup {
            rect: Rect::new(112, 104, 116, 106),
            image: Some(Image::filled(4, 2, [30, 0, 0, 255])),
        };
        let img = Image::filled(10, 10, [10, 0, 0, 255]);
        let (out, drawn) = compose(window, img.clone(), &[front, back]);
        assert_eq!(
            drawn,
            [Rect::new(112, 104, 116, 106), Rect::new(108, 104, 114, 108)]
        );
        assert!(out.is_valid());
        assert_eq!((out.width, out.height), (16, 10));
        assert_eq!(px(&out, 0, 0), 10);
        assert_eq!(px(&out, 9, 5), 20); // the menu covers the window
        assert_eq!(px(&out, 12, 4), 30); // the front menu covers the one behind
        assert_eq!(px(&out, 15, 0), 128); // nothing there: plain grey

        // No captured menu: the picture is untouched.
        let (same, drawn) = compose(window, img.clone(), &[popup(0, 0, 50, 50)]);
        assert!(drawn.is_empty());
        assert!(same == img);
    }

    /// Writer's Table button pressed, as measured at 100% scale: the grid's window, a
    /// toolbar button behind it and one beside it.
    fn table_grid(pane: &str, more: &str, x: i32, pane_rect: Rect) -> (Vec<UiNode>, Vec<Popup>) {
        let at = |t, name, r, parent| node(t, name, r, parent);
        let inner = Rect::new(x + 6, 111, x + 157, 373);
        let mut nodes = vec![
            at("Window", "Letter", Rect::new(0, 0, 1920, 1032), None),
            at("Pane", pane, pane_rect, Some(0)),
            at("Custom", pane, inner, Some(1)),
            at("Custom", "", inner, Some(2)),
            at("Custom", "", Rect::new(x + 6, 111, x + 157, 337), Some(3)),
            at("Button", more, Rect::new(x + 6, 343, x + 157, 373), Some(3)),
            at(
                "Button",
                "Subscript",
                Rect::new(x + 40, 112, x + 64, 136),
                Some(0),
            ),
            at(
                "Button",
                "Bold",
                Rect::new(x + 300, 112, x + 324, 136),
                Some(0),
            ),
        ];
        nodes[1].class_name = DROP_DOWN_CLASS.into();
        (nodes, vec![popup(x, 82, x + 163, 379)])
    }

    #[test]
    fn the_table_buttons_grid_gets_a_name_and_hides_what_is_behind_it() {
        let english = table_grid("Table", "More Options", 613, Rect::new(613, 82, 776, 379));
        // In Arabic the pane is reported on the other side of the window.
        let arabic = table_grid("جدول", "خيارات أكثر", 1143, Rect::new(614, 82, 777, 379));
        for ((mut nodes, popups), sizes) in [(english, TABLE_SIZES), (arabic, TABLE_SIZES_RTL)] {
            hide_behind_drop_downs(&mut nodes, &popups);
            name_table_grid(&mut nodes, &popups);
            assert_eq!(nodes[4].name, nodes[1].name);
            assert_eq!(nodes[4].value.as_deref(), Some(sizes));
            assert!(nodes[3].name.is_empty());
            let hidden: Vec<_> = (0..nodes.len()).filter(|&i| nodes[i].offscreen).collect();
            assert_eq!(hidden, [1, 2, 3, 6]); // around the grid, and Subscript behind it
            // In the list the models get, the grid is the only one with its name.
            for n in &mut nodes[1..] {
                n.depth = 1;
            }
            let mut window = candidates::tests::window(false);
            window.rect = nodes[0].rect;
            let list = candidates::build(&window, &nodes, &[], &Default::default()).candidates;
            let named: Vec<_> = list.iter().filter(|c| c.name == nodes[1].name).collect();
            assert_eq!(named.len(), 1);
            assert_eq!(named[0].rect, nodes[4].rect);
            assert_eq!(list.len(), 3);
        }
    }

    #[test]
    fn a_grid_listed_twice_is_listed_once() {
        for (pane_off, button_off) in [(true, false), (true, true), (false, true)] {
            let at = Rect::new(614, 82, 777, 379);
            let (mut nodes, popups) = table_grid("جدول", "خيارات أكثر", 1143, at);
            // The copy under the Table button, as LibreOffice lists it in Arabic.
            let copy: Vec<UiNode> = nodes[2..6].to_vec();
            nodes.push(node(
                "SplitButton",
                "جدول",
                Rect::new(1263, 48, 1307, 83),
                Some(0),
            ));
            for (k, mut n) in copy.into_iter().enumerate() {
                n.parent = Some([8, 9, 10, 10][k]);
                n.offscreen = button_off;
                nodes.push(n);
            }
            for n in &mut nodes[1..6] {
                n.offscreen = pane_off;
            }
            hide_behind_drop_downs(&mut nodes, &popups);
            name_table_grid(&mut nodes, &popups);
            let shown = |name: &str| {
                nodes
                    .iter()
                    .filter(|n| !n.offscreen && n.name == name)
                    .map(|n| n.control_type.as_str())
                    .collect::<Vec<_>>()
            };
            assert_eq!(shown("خيارات أكثر"), ["Button"]);
            let mut tables = shown("جدول");
            tables.sort_unstable();
            assert_eq!(tables, ["Custom", "SplitButton"]);
            assert!(shown("Subscript").is_empty());
        }
    }

    #[test]
    fn other_drop_downs_get_no_table_grid() {
        let (mut nodes, popups) = table_grid("Borders", "More", 613, Rect::new(613, 82, 776, 379));
        nodes[4].rect = Rect::new(619, 111, 770, 230);
        let before = nodes.clone();
        name_table_grid(&mut nodes, &popups);
        assert_eq!(nodes, before);
        // Nor one whose window was not found.
        let (mut nodes, _) = table_grid("Table", "More", 613, Rect::new(613, 82, 776, 379));
        let before = nodes.clone();
        name_table_grid(&mut nodes, &[]);
        hide_behind_drop_downs(&mut nodes, &[]);
        assert_eq!(nodes, before);
    }
}
