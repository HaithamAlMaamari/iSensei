//! Is the control the brain chose really what the person would press? Pure functions
//! over one question to the OS ("what is at this spot?"), tested anywhere.
//!
//! The accessibility tree also lists controls behind a pop-up or an open list on a web
//! page. Pointing at one of those is a wrong point: the press would land on whatever
//! covers it. So, just before the pointer flies, the spot itself is checked.

use std::time::{Duration, Instant};

use super::flow::ScreenPoint;
use super::recheck::{Chosen, same_text};
use crate::see::is_browser;
use crate::see::platform::{PointedElement, SeeError};
use crate::see::types::{Rect, Source, UiNode, WindowInfo};

/// What was found at the control's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OnTop {
    /// The control is there. Point here: its centre, or a part of it that shows.
    Clear(ScreenPoint),
    /// Something else would take the press.
    Covered,
    /// iSensei's own question box is over it. Check again once the box is hidden.
    BehindUs(ScreenPoint),
}

/// Where the control is, as the re-check before pointing found it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub rect: Rect,
    /// The part of it to press, in a control that is many in one: a square of a grid.
    pub part: Option<Rect>,
    /// The app window that holds it.
    pub window: u64,
    /// It is in an open menu or drop-down, which is a window of its own.
    pub in_menu: bool,
    /// A browser window: its page is one OS window, so covers inside it only show in
    /// what is at the spot.
    pub web: bool,
    /// The window's frame, and how tall its title strip is, in pixels.
    pub frame: Rect,
    pub title_height: i32,
}

impl Place {
    /// `menus`: the menus and drop-downs open over the window.
    pub fn new(rect: Rect, window: &WindowInfo, menus: &[Rect]) -> Self {
        Self {
            rect,
            part: None,
            window: window.handle,
            in_menu: menus.iter().any(|m| rect.fraction_inside(m) >= 0.5),
            web: is_browser(&window.process_name),
            frame: window.rect,
            title_height: (TITLE_HEIGHT * window.scale).round() as i32,
        }
    }
}

/// Height of a browser's tab strip, with its window buttons, before scaling.
const TITLE_HEIGHT: f64 = 40.0;

/// A browser's first answer about a spot can be a rough one (the pane around it, or a
/// control hidden behind the real one) while it works out the right one, within about a
/// tenth of a second. So it is asked until two answers in a row agree.
const ANSWER_REST: Duration = Duration::from_millis(120);
const MAX_ANSWERS: usize = 5;
/// Longest the whole check may go on. A browser that hangs gets no pointer.
const MAX_CHECK: Duration = Duration::from_secs(3);

/// Controls that hold others: their name says nothing about what is at the spot.
const HOLDERS: &[&str] = &["Document", "Window", "Pane", "Group", "List"];

/// Looks at the control's centre, then at its quarter points: a link that wraps over
/// two lines, or a control partly covered, may not have itself at its centre.
pub fn on_top(
    chosen: &Chosen,
    place: &Place,
    own_process: u32,
    element_at: impl Fn(i32, i32) -> Result<Option<PointedElement>, SeeError>,
) -> OnTop {
    let (cx, cy) = place.part.unwrap_or(place.rect).center();
    let centre = ScreenPoint { x: cx, y: cy };
    // Words read from the picture were visible in it, and say nothing about which
    // element they belong to. Only another window can be told apart from them.
    let from_tree = chosen.source == Some(Source::Uia);
    let mut behind_us = false;
    let started = Instant::now();
    // One square is the answer, so there is no other spot to try.
    let tries = if place.part.is_some() { 1 } else { 5 };
    for (x, y) in spots(&place.part.unwrap_or(place.rect))
        .into_iter()
        .take(tries)
    {
        if started.elapsed() >= MAX_CHECK {
            break;
        }
        let look = || element_at(x.round() as i32, y.round() as i32);
        let answer = if place.web && from_tree {
            settled(look)
        } else {
            look()
        };
        let at = match answer {
            Ok(Some(el)) => el,
            // Nothing told. A page needs an answer to be sure; an app does not.
            Ok(None) | Err(_) if place.web && from_tree => continue,
            Ok(None) | Err(_) => return OnTop::Clear(centre),
        };
        if at.process_id == own_process {
            behind_us = true;
            continue;
        }
        let same_window = at.window == place.window || place.in_menu;
        let clear = if place.web && from_tree {
            is_control(chosen, place, &at, same_window) || is_window_button(place, &at)
        } else {
            same_window || is_control(chosen, place, &at, false)
        };
        if clear {
            return OnTop::Clear(ScreenPoint { x, y });
        }
    }
    if behind_us {
        OnTop::BehindUs(centre)
    } else {
        OnTop::Covered
    }
}

/// Controls that take the press for themselves, also inside a bigger control.
const TAKES_PRESS: &[&str] = &[
    "Button",
    "CheckBox",
    "ComboBox",
    "Edit",
    "Hyperlink",
    "MenuItem",
    "RadioButton",
    "SplitButton",
];
/// Boxes made of smaller controls that belong to them.
const MADE_OF_PARTS: &[&str] = &["ComboBox", "Edit", "Spinner"];

/// `at`, inside the control, does something of its own when pressed, such as "Remove" in
/// a row. Not the arrow of a drop-down, nor a link that fills the row.
pub(super) fn has_own_press(chosen: &Chosen, at: &UiNode) -> bool {
    let share = at.rect.area() as f64 / chosen.rect.area().max(1) as f64;
    TAKES_PRESS.contains(&at.control_type.as_str())
        && !MADE_OF_PARTS.contains(&chosen.control_type.as_str())
        && !(share >= 0.5
            && [chosen.control_type.as_str(), "Hyperlink"].contains(&at.control_type.as_str()))
}

/// `at` lies inside the control's box. Is it a part of the control (its text, its
/// icon), or something small on top of a big one, such as a pop-up over a product card?
fn is_part(chosen: &Chosen, rect: &Rect, at: &PointedElement, shown: &Rect) -> bool {
    let share = shown.area() as f64 / rect.area().max(1) as f64;
    let inside_it = at.containers.iter().any(|c| same_text(c, &chosen.name));
    let kind = at.node.control_type.as_str();
    if MADE_OF_PARTS.contains(&chosen.control_type.as_str()) {
        // Its own buttons are inside it. Text can be what is typed in it, so only a big
        // field needs more to tell it from a pop-up's.
        // The box to type in of a drop-down or number box can have no name.
        let own_box = kind == "Edit" && at.node.name.trim().is_empty() && share >= 0.5;
        let other = TAKES_PRESS.contains(&kind) && kind != chosen.control_type && !own_box;
        return inside_it || !other && (share >= 0.25 || rect.height() <= BIG_CONTROL);
    }
    let named_after = !at.node.name.trim().is_empty()
        && chosen
            .name
            .to_lowercase()
            .contains(&at.node.name.trim().to_lowercase());
    let small = rect.height() <= BIG_CONTROL && rect.width() <= WIDE_CONTROL;
    if kind == "Text" && !small && !at.node.name.trim().is_empty() {
        return inside_it || named_after; // of any size: a pop-up's can be as wide
    }
    if share >= 0.5 {
        return true;
    }
    if TAKES_PRESS.contains(&kind) {
        // A link in a row is the row; a button on a card is not the card.
        return kind == "Hyperlink" && inside_it;
    }
    inside_it || named_after || share >= 0.25 || small
}

/// Taller controls than this (pixels) can have something else lying over a part of them.
const BIG_CONTROL: i32 = 64;
/// So can wider ones, such as a row of a table.
const WIDE_CONTROL: i32 = 320;

/// A styled check box or radio button: the page draws its label over the real one.
fn is_its_label(chosen: &Chosen, rect: &Rect, at: &PointedElement) -> bool {
    let el = &at.node;
    matches!(chosen.control_type.as_str(), "CheckBox" | "RadioButton")
        && matches!(el.control_type.as_str(), "Text" | "Group" | "Image")
        && (el.name.trim().is_empty() || same_text(&el.name, &chosen.name))
        && rect.fraction_inside(&el.rect) >= 0.9
        && el.rect.height() <= rect.height() * 3
}

type Answer = Result<Option<PointedElement>, SeeError>;

/// The browser's answer once it stops changing, or its last one.
fn settled(look: impl Fn() -> Answer) -> Answer {
    let same = |a: &Answer, b: &Answer| match (a, b) {
        (Ok(Some(a)), Ok(Some(b))) => {
            a.window == b.window
                && a.node.control_type == b.node.control_type
                && a.node.name == b.node.name
                && a.node.rect == b.node.rect
        }
        (Ok(None), Ok(None)) => true,
        _ => false,
    };
    let mut last = look();
    for _ in 1..MAX_ANSWERS {
        if last.is_err() {
            break; // it hangs or can't tell; asking again only takes longer
        }
        std::thread::sleep(ANSWER_REST);
        let next = look();
        let done = same(&last, &next);
        last = next;
        if done {
            break;
        }
    }
    last
}

/// Minimize, Restore and Close of a browser: it always answers there with one nameless
/// pane as big as the window.
fn is_window_button(place: &Place, at: &PointedElement) -> bool {
    at.window == place.window
        && at.node.control_type == "Pane"
        && at.node.name.trim().is_empty()
        && place.frame.fraction_inside(&at.node.rect) >= 0.95
        && place.rect.bottom <= place.frame.top + place.title_height
}

/// The spots to look at, best first.
fn spots(r: &Rect) -> [(f64, f64); 5] {
    let (w, h) = (f64::from(r.width()), f64::from(r.height()));
    let at = |fx: f64, fy: f64| (f64::from(r.left) + w * fx, f64::from(r.top) + h * fy);
    [
        r.center(),
        at(0.25, 0.25),
        at(0.75, 0.25),
        at(0.25, 0.75),
        at(0.75, 0.75),
    ]
}

/// What is at the spot is the control, a part of it, or the control its label is on.
fn is_control(chosen: &Chosen, place: &Place, at: &PointedElement, same_window: bool) -> bool {
    let (el, rect) = (&at.node, &place.rect);
    if same_text(&el.name, &chosen.name) && !HOLDERS.contains(&el.control_type.as_str()) {
        return el.rect.iou(rect) >= 0.5 || rect.fraction_inside(&el.rect) >= 0.9;
    }
    if same_window {
        // Its icon or text, or the control itself under another name. A picture can run
        // past the window's edge, where the control's box ends.
        let shown = if place.in_menu {
            el.rect
        } else {
            el.rect.intersection(&place.frame)
        };
        shown.fraction_inside(rect) >= 0.8 && is_part(chosen, rect, at, &shown)
            || is_its_label(chosen, rect, at)
    } else {
        el.control_type == chosen.control_type && el.rect.iou(rect) >= 0.8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: u64 = 7;
    const US: u32 = 1;

    fn el(t: &str, name: &str, rect: Rect) -> PointedElement {
        PointedElement {
            node: UiNode {
                control_type: t.into(),
                name: name.into(),
                rect,
                ..Default::default()
            },
            containers: vec![],
            window: APP,
            process_id: 50,
        }
    }

    fn cart() -> Chosen {
        Chosen {
            name: "Add to cart".into(),
            control_type: "Button".into(),
            rect: Rect::new(49, 362, 161, 404),
            source: Some(Source::Uia),
        }
    }

    fn place(web: bool) -> Place {
        Place {
            rect: cart().rect,
            part: None,
            window: APP,
            in_menu: false,
            web,
            frame: Rect::new(0, 0, 1920, 1032),
            title_height: 40,
        }
    }

    fn check(chosen: &Chosen, place: &Place, at: PointedElement) -> OnTop {
        on_top(chosen, place, US, |_, _| Ok(Some(at.clone())))
    }

    #[test]
    fn a_button_in_the_open_is_pointed_at_in_its_centre() {
        let at = el("Button", "Add to cart", cart().rect);
        let centre = ScreenPoint { x: 105.0, y: 383.0 };
        assert_eq!(check(&cart(), &place(true), at), OnTop::Clear(centre));
        // Or its label or icon.
        let label = el("Text", "", Rect::new(65, 370, 145, 396));
        assert_eq!(check(&cart(), &place(true), label), OnTop::Clear(centre));
    }

    #[test]
    fn one_square_of_a_grid_is_pointed_at_and_no_other_spot() {
        let square = Rect::new(60, 370, 75, 385);
        let place = Place {
            part: Some(square),
            in_menu: true,
            ..place(false)
        };
        let at = el("Custom", "", cart().rect);
        let there = ScreenPoint { x: 67.5, y: 377.5 };
        assert_eq!(check(&cart(), &place, at.clone()), OnTop::Clear(there));
        let covered = Place {
            in_menu: false,
            ..place
        };
        let other = PointedElement { window: 99, ..at };
        assert_eq!(check(&cart(), &covered, other), OnTop::Covered);
    }

    #[test]
    fn a_button_under_an_open_list_or_a_page_pop_up_is_covered() {
        let row = el("ListItem", "Newest first", Rect::new(33, 367, 333, 416));
        assert_eq!(check(&cart(), &place(true), row), OnTop::Covered);
        // Dimmed behind a pop-up: the page itself answers.
        let page = el("Document", "Add to cart", Rect::new(0, 87, 1920, 1032));
        assert_eq!(check(&cart(), &place(true), page), OnTop::Covered);
    }

    #[test]
    fn the_same_name_on_another_product_does_not_count() {
        let other = el("Button", "Add to cart", Rect::new(423, 362, 535, 404));
        assert_eq!(check(&cart(), &place(true), other), OnTop::Covered);
    }

    #[test]
    fn a_partly_covered_button_is_pointed_at_where_it_shows() {
        let found = on_top(&cart(), &place(true), US, |x, _| {
            Ok(Some(if x < 100 {
                el("Button", "Add to cart", cart().rect)
            } else {
                el("Group", "Cookies", Rect::new(90, 257, 1335, 567))
            }))
        });
        assert_eq!(found, OnTop::Clear(ScreenPoint { x: 77.0, y: 372.5 }));
    }

    #[test]
    fn behind_the_question_box_is_told_apart() {
        let mut ours = el("Edit", "", Rect::new(0, 300, 560, 520));
        ours.process_id = US;
        assert!(matches!(
            check(&cart(), &place(true), ours),
            OnTop::BehindUs(_)
        ));
    }

    #[test]
    fn a_page_that_does_not_answer_is_not_pointed_at_but_an_app_is() {
        let none = |web| on_top(&cart(), &place(web), US, |_, _| Ok(None));
        assert_eq!(none(true), OnTop::Covered);
        assert!(matches!(none(false), OnTop::Clear(_)));
        let failed = |web| on_top(&cart(), &place(web), US, |_, _| Err(SeeError::NotSupported));
        assert_eq!(failed(true), OnTop::Covered);
        assert!(matches!(failed(false), OnTop::Clear(_)));
    }

    #[test]
    fn in_an_app_only_another_window_covers() {
        // Some apps answer with a box that is off, so the element is not compared.
        let odd = el("ToolBar", "Formatting", Rect::new(0, 0, 900, 40));
        assert!(matches!(
            check(&cart(), &place(false), odd.clone()),
            OnTop::Clear(_)
        ));
        let dialog = PointedElement { window: 8, ..odd };
        assert_eq!(
            check(&cart(), &place(false), dialog.clone()),
            OnTop::Covered
        );
        // A control in an open menu is in the menu's own window.
        let menu = Place {
            in_menu: true,
            ..place(false)
        };
        assert!(matches!(check(&cart(), &menu, dialog), OnTop::Clear(_)));
        // A floating bar of the app that holds the control itself.
        let mut bar = el("Button", "Add to cart", cart().rect);
        bar.window = 8;
        assert!(matches!(
            check(&cart(), &place(false), bar),
            OnTop::Clear(_)
        ));
    }

    #[test]
    fn words_read_from_the_picture_are_only_checked_for_other_windows() {
        let words = Chosen {
            source: Some(Source::Ocr),
            control_type: "Text".into(),
            ..cart()
        };
        let page = el("Document", "Map", Rect::new(0, 87, 1920, 1032));
        assert!(matches!(check(&words, &place(true), page), OnTop::Clear(_)));
    }

    #[test]
    fn a_browsers_first_rough_answer_is_not_trusted() {
        // A hidden button first says it is on top itself, then the pop-up answers.
        let asked = std::cell::Cell::new(0);
        let found = on_top(&cart(), &place(true), US, |_, _| {
            asked.set(asked.get() + 1);
            Ok(Some(if asked.get() == 1 {
                el("Button", "Add to cart", cart().rect)
            } else {
                el("Window", "Cookies", Rect::new(20, 257, 1335, 567))
            }))
        });
        assert_eq!(found, OnTop::Covered);

        // And the other way round: a pane first, then the button. Point at its centre.
        let asked = std::cell::Cell::new(0);
        let found = on_top(&cart(), &place(true), US, |_, _| {
            asked.set(asked.get() + 1);
            Ok(Some(match asked.get() {
                1 => el("Pane", "", Rect::new(0, 0, 1920, 1032)),
                2 => el("Group", "", Rect::new(0, 87, 1920, 1032)),
                _ => el("Button", "Add to cart", cart().rect),
            }))
        });
        assert_eq!(found, OnTop::Clear(ScreenPoint { x: 105.0, y: 383.0 }));
    }

    #[test]
    fn a_browsers_own_window_buttons_are_clear() {
        let close = Chosen {
            name: "Close".into(),
            rect: Rect::new(1874, 0, 1920, 40),
            ..cart()
        };
        let at = Place {
            rect: close.rect,
            ..place(true)
        };
        let pane = el("Pane", "", Rect::new(0, 0, 1920, 1032));
        assert!(matches!(check(&close, &at, pane.clone()), OnTop::Clear(_)));
        // The same answer lower down, over the page, says nothing good.
        assert_eq!(check(&cart(), &place(true), pane), OnTop::Covered);
    }

    #[test]
    fn a_link_whose_picture_runs_past_the_window_is_clear() {
        let link = Chosen {
            name: String::new(),
            control_type: "Hyperlink".into(),
            rect: Rect::new(1167, 987, 1426, 1032),
            source: Some(Source::Uia),
        };
        let at = Place {
            rect: link.rect,
            ..place(true)
        };
        let picture = el("Image", "", Rect::new(1170, 990, 1423, 1173));
        assert!(matches!(check(&link, &at, picture), OnTop::Clear(_)));
    }

    #[test]
    fn something_small_over_a_big_card_is_not_the_card() {
        let card = Chosen {
            name: "Clay pot".into(),
            control_type: "Hyperlink".into(),
            rect: Rect::new(100, 100, 500, 600),
            source: Some(Source::Uia),
        };
        let at = Place {
            rect: card.rect,
            ..place(true)
        };
        let button = el("Button", "Accept all", Rect::new(250, 330, 350, 370));
        assert_eq!(check(&card, &at, button.clone()), OnTop::Covered);
        let line = el("Text", "We use cookies", Rect::new(200, 340, 400, 360));
        assert_eq!(check(&card, &at, line.clone()), OnTop::Covered);
        // The card's own words are the card; its own button is not.
        let own = |e: PointedElement| PointedElement {
            containers: vec!["Clay pot".into()],
            ..e
        };
        assert!(matches!(check(&card, &at, own(line)), OnTop::Clear(_)));
        assert_eq!(check(&card, &at, own(button)), OnTop::Covered);
    }

    #[test]
    fn a_pop_up_over_a_field_or_a_wide_row_is_not_part_of_it() {
        let over = |t: &str, name: &str, control: (&str, Rect), at: Rect, inside: &[&str]| {
            let chosen = Chosen {
                control_type: control.0.into(),
                name: "Message".into(),
                rect: control.1,
                source: Some(Source::Uia),
            };
            let mut place = place(true);
            place.rect = control.1;
            let mut el = el(t, name, at);
            el.containers = inside.iter().map(|c| (*c).to_owned()).collect();
            matches!(check(&chosen, &place, el), OnTop::Clear(_))
        };
        let field = ("Edit", Rect::new(100, 100, 400, 140));
        let area = ("Edit", Rect::new(100, 100, 700, 400));
        let row = ("ListItem", Rect::new(100, 100, 900, 150));
        let button = Rect::new(200, 105, 300, 135);
        let words = Rect::new(300, 110, 420, 130);
        assert!(!over("Button", "Accept", field, button, &[]));
        assert!(!over("Button", "Accept", area, button, &["Cookies"]));
        assert!(!over("Text", "We use cookies", area, words, &["Cookies"]));
        assert!(!over("Text", "We use cookies", row, words, &["Cookies"]));
        let wide_words = Rect::new(150, 105, 700, 145);
        assert!(!over(
            "Text",
            "We use cookies",
            row,
            wide_words,
            &["Cookies"]
        ));
        // Their own parts.
        assert!(over("Button", "Clear", field, button, &["Message"]));
        assert!(over("Text", "Hello", field, words, &[]));
        assert!(over("Text", "Hello", area, words, &["Message"]));
        let list = ("ComboBox", Rect::new(100, 100, 400, 140));
        let typed = Rect::new(104, 104, 360, 136);
        assert!(over("Edit", "", list, typed, &["Country"])); // named by a label beside it
        assert!(!over("Edit", "Email", list, typed, &["Sign up"]));
        assert!(over("Text", "From Ali", row, words, &["Message"]));
    }

    #[test]
    fn a_styled_check_box_under_its_label_is_clear() {
        let agree = Chosen {
            name: "I agree".into(),
            control_type: "CheckBox".into(),
            rect: Rect::new(100, 300, 120, 320),
            source: Some(Source::Uia),
        };
        let at = Place {
            rect: agree.rect,
            ..place(true)
        };
        let label = el("Group", "", Rect::new(96, 296, 300, 324));
        assert!(matches!(check(&agree, &at, label), OnTop::Clear(_)));
        let pop_up = el("Group", "", Rect::new(20, 100, 900, 700));
        assert_eq!(check(&agree, &at, pop_up), OnTop::Covered);
    }

    #[test]
    fn a_browser_that_fails_is_asked_once_per_spot() {
        let asked = std::cell::Cell::new(0);
        let found = on_top(&cart(), &place(true), US, |_, _| {
            asked.set(asked.get() + 1);
            Err(SeeError::Os("timed out".into()))
        });
        assert_eq!((found, asked.get()), (OnTop::Covered, 5));
    }
}
