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

/// Hides controls that an open menu covers. Only for popups known to hold a menu:
/// in any other drop-down the content cannot be told from what is behind it.
pub fn hide_covered(nodes: &mut [UiNode], popups: &[Popup]) {
    let menu = in_menu(nodes);
    let inside = |n: &UiNode, p: &Popup| {
        let (x, y) = n.rect.center();
        !n.rect.is_empty()
            && x >= f64::from(p.rect.left)
            && x < f64::from(p.rect.right)
            && y >= f64::from(p.rect.top)
            && y < f64::from(p.rect.bottom)
    };
    for p in popups {
        let rows = (0..nodes.len())
            .filter(|&i| {
                menu[i]
                    && !nodes[i].offscreen
                    && nodes[i].control_type == "MenuItem"
                    && inside(&nodes[i], p)
            })
            .count();
        if rows < 2 {
            continue;
        }
        for i in 1..nodes.len() {
            // Password boxes stay, so they are always painted over.
            if !menu[i] && !nodes[i].is_password && inside(&nodes[i], p) {
                nodes[i].offscreen = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
