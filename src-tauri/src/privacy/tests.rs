use std::path::{Path, PathBuf};

use super::*;
use crate::see::ocr::RawLine;
use crate::see::platform::{Captured, SeeError, Target, WalkLimits, WindowReader};
use crate::see::popups::Popup;
use crate::see::types::{Image, OcrLine, OcrWord, Status, Timings, UiNode};
use crate::see::{ReadOptions, read_window};

const GREY: [u8; 4] = [128, 128, 128, 255];

fn win(process: &str, title: &str) -> WindowInfo {
    WindowInfo {
        handle: 1,
        process_id: 2,
        process_name: process.into(),
        title: title.into(),
        class_name: "X".into(),
        owner_title: String::new(),
        owner_rect: None,
        rect: Rect::from_xywh(100, 100, 400, 300),
        scale: 1.0,
        rtl_layout: false,
        minimized: false,
        elevated_above_us: Some(false),
    }
}

fn white() -> Image {
    Image::filled(400, 300, [255, 255, 255, 255])
}

/// Pixel at screen (x, y) for a window at (100, 100).
fn px(img: &Image, x: i32, y: i32) -> [u8; 4] {
    let i = ((y - 100) as usize * img.width as usize + (x - 100) as usize) * 4;
    img.bgra[i..i + 4].try_into().unwrap()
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
        engine: "en-US".into(),
        rtl: false,
    }
}

fn cand(source: Source, control_type: &str, name: &str, rect: Rect) -> Candidate {
    Candidate {
        id: 0,
        source,
        control_type: control_type.into(),
        name: name.into(),
        nearby_text: Vec::new(),
        containers: Vec::new(),
        ocr_text: None,
        value: None,
        automation_id: String::new(),
        rect,
        enabled: true,
        actionable: true,
        masked: false,
        script: "latin".into(),
    }
}

fn snap(candidates: Vec<Candidate>, ocr_lines: Vec<OcrLine>) -> Snapshot {
    Snapshot {
        platform: "test",
        status: Status::Ok,
        window: Some(win("scalc.exe", "Budget.ods - LibreOffice Calc")),
        menus: vec![],
        image: Some(white()),
        nodes: Vec::new(),
        ocr_lines,
        candidates,
        as_told: None,
        warnings: Vec::new(),
        ocr_languages: Vec::new(),
        timings: Timings::default(),
    }
}

#[test]
fn card_number_on_screen_is_hidden_in_text_and_pixels() {
    let words = [
        ("Card", Rect::from_xywh(110, 200, 40, 20)),
        ("4111", Rect::from_xywh(160, 200, 40, 20)),
        ("1111", Rect::from_xywh(210, 200, 40, 20)),
        ("1111", Rect::from_xywh(260, 200, 40, 20)),
        ("1111", Rect::from_xywh(310, 200, 40, 20)),
    ];
    let l = line(&words);
    let mut c = cand(Source::Ocr, "Text", &l.text, l.rect);
    c.ocr_text = Some(l.text.clone());
    let mut neighbour = cand(
        Source::Uia,
        "Button",
        "Pay",
        Rect::from_xywh(400, 200, 40, 20),
    );
    neighbour.nearby_text = vec![l.text.clone()];
    let mut s = snap(vec![c, neighbour], vec![l]);
    let report = scrub_snapshot(&mut s);

    assert_eq!(s.ocr_lines[0].text, "Card [hidden card number]");
    assert_eq!(s.candidates[0].name, "Card [hidden card number]");
    assert!(s.candidates[0].masked);
    assert_eq!(
        s.candidates[1].nearby_text,
        vec!["Card [hidden card number]"]
    );
    let img = s.image.as_ref().unwrap();
    for x in [165, 215, 265, 345] {
        assert_eq!(px(img, x, 210), GREY, "digit word at x={x}");
    }
    assert_eq!(px(img, 120, 210), [255; 4], "the label stays visible");
    assert!(report.kinds.contains(&Kind::Card));
    assert!(s.warnings.iter().any(|w| w.starts_with("privacy_hidden")));
    // Nothing anywhere still holds the digits.
    let all = format!("{:?} {:?}", s.candidates, s.ocr_lines);
    assert!(!all.contains("4111"), "{all}");
}

#[test]
fn secret_labelled_field_loses_value_and_pixels() {
    for control_type in ["Edit", "Spinner"] {
        secret_field_of(control_type);
    }
}

fn secret_field_of(control_type: &str) {
    let mut cvv = cand(
        Source::Uia,
        control_type,
        "CVV",
        Rect::from_xywh(110, 110, 60, 20),
    );
    cvv.value = Some("123".into());
    let mut code = cand(
        Source::Uia,
        control_type,
        "",
        Rect::from_xywh(110, 140, 60, 20),
    );
    code.nearby_text = vec!["رمز التحقق".into()];
    code.value = Some("845201".into());
    let inner_ocr = line(&[("845201", Rect::from_xywh(112, 142, 50, 16))]);
    let ocr_cand = cand(Source::Ocr, "Text", "845201", inner_ocr.rect);
    let mut s = snap(vec![cvv, code, ocr_cand], vec![inner_ocr]);
    scrub_snapshot(&mut s);

    assert_eq!(
        s.candidates.len(),
        2,
        "OCR text inside the field is dropped"
    );
    assert!(s.candidates.iter().all(|c| c.masked && c.value.is_none()));
    assert_eq!(s.candidates[0].name, "CVV", "the label stays, to point at");
    assert!(s.ocr_lines.is_empty());
    let img = s.image.as_ref().unwrap();
    assert_eq!(px(img, 120, 120), GREY);
    assert_eq!(px(img, 120, 150), GREY);
    let ids: Vec<u32> = s.candidates.iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![1, 2], "marks renumbered");
}

#[test]
fn card_in_a_field_value_is_hidden_even_if_ocr_missed_it() {
    let mut e = cand(
        Source::Uia,
        "Edit",
        "Notes",
        Rect::from_xywh(110, 110, 200, 20),
    );
    e.value = Some("customer card 5555555555554444".into());
    let mut s = snap(vec![e], vec![]);
    scrub_snapshot(&mut s);
    assert_eq!(s.candidates[0].value, None);
    assert_eq!(px(s.image.as_ref().unwrap(), 150, 120), GREY);
}

#[test]
fn big_pane_with_email_keeps_its_pixels_but_not_the_text() {
    let pane = cand(
        Source::Uia,
        "Pane",
        "Inbox - sara.k@example.com",
        Rect::from_xywh(100, 100, 400, 300),
    );
    let mut s = snap(vec![pane], vec![]);
    s.window.as_mut().unwrap().title = "Inbox - sara.k@example.com - Mail".into();
    scrub_snapshot(&mut s);
    assert_eq!(s.candidates[0].name, "Inbox - [hidden email]");
    assert_eq!(
        s.window.as_ref().unwrap().title,
        "Inbox - [hidden email] - Mail"
    );
    assert_eq!(px(s.image.as_ref().unwrap(), 300, 300), [255; 4]);
}

/// The candidates `see` builds from these controls, and the nodes, after the gate.
fn read(nodes: Vec<UiNode>, ocr_lines: Vec<OcrLine>) -> Snapshot {
    let mut s = snap(vec![], ocr_lines);
    s.nodes = vec![UiNode {
        control_type: "Window".into(),
        rect: Rect::from_xywh(100, 100, 400, 300),
        ..Default::default()
    }];
    s.nodes.extend(nodes);
    let window = s.window.clone().unwrap();
    let options = crate::see::candidates::Options::default();
    s.candidates =
        crate::see::candidates::build(&window, &s.nodes, &s.ocr_lines, &options).candidates;
    scrub_snapshot(&mut s);
    s
}

fn control(control_type: &str, name: &str, value: Option<&str>, rect: Rect) -> UiNode {
    UiNode {
        control_type: control_type.into(),
        name: name.into(),
        value: value.map(str::to_owned),
        rect,
        enabled: true,
        depth: 1,
        parent: Some(0),
        ..Default::default()
    }
}

const KEY: &str = "sk-ant-api03-aB3dE5gH7jK9mN1pQ3sT5vW7aB3dE5gH7jK9mN1pQ3sT5vW7aB3dE5gH7jK9mN1p";

#[test]
fn a_secret_cut_short_is_still_hidden() {
    let rect = Rect::from_xywh(120, 200, 200, 24);
    let filler = "Copy your new key now and keep it safe. ".repeat(4);
    for value in [
        KEY.to_owned(),
        "Please charge the whole order to this card: 4111 1111 1111 1111 thanks".into(),
        "Send the money to this account today: GB82 WEST 1234 5698 7654 32 thanks".into(),
        format!("{filler}{KEY}"), // past the part that is sent
    ] {
        let s = read(vec![control("Edit", "Notes", Some(&value), rect)], vec![]);
        let c = &s.candidates[0];
        assert!(c.masked && c.value.is_none(), "{:?}", c.value);
        assert_eq!(px(s.image.as_ref().unwrap(), 150, 210), GREY, "{value}");
    }

    // The same in a name, in a group's name and in a line of text on screen.
    for (at, _) in filler.match_indices(' ') {
        let name = format!("{}{KEY}", &filler[..=at]);
        let mut group = control("Group", &name, None, Rect::from_xywh(110, 150, 300, 100));
        let mut inside = control("Button", "Copy", None, Rect::from_xywh(350, 200, 40, 20));
        group.depth = 1;
        (inside.depth, inside.parent) = (2, Some(1));
        let mut unnamed = control("Button", "", None, Rect::from_xywh(400, 350, 40, 20));
        unnamed.help_text = name.clone();
        let words = [(name.as_str(), Rect::from_xywh(110, 300, 300, 20))];
        let s = read(
            vec![group, inside, control("Text", &name, None, rect), unnamed],
            vec![line(&words)],
        );
        assert!(s.candidates.len() >= 4);
        for c in &s.candidates {
            let sent = format!("{c:?}").replace("[hidden secret key]", "");
            assert!(!sent.contains("sk-") && !sent.contains("[hid"), "{sent}");
        }
        assert_eq!(px(s.image.as_ref().unwrap(), 150, 210), GREY, "at {at}");
    }
}

#[test]
fn a_secret_name_that_ocr_missed_is_painted_over() {
    let row = Rect::from_xywh(120, 200, 200, 24);
    let painted = |t: &str, name: &str, rect: Rect, ocr: Vec<OcrLine>| {
        let s = read(vec![control(t, name, None, rect)], ocr);
        px(s.image.as_ref().unwrap(), 300, 215) == GREY
    };
    for t in ["Text", "ListItem", "DataItem", "Hyperlink"] {
        for name in [
            "4111 1111 1111 1111",
            "GB82 WEST 1234 5698 7654 32",
            "784-1990-1234567-1",
            KEY,
            "PIN: 4821",
        ] {
            assert!(painted(t, name, row, vec![]), "{t} {name}");
        }
        assert!(!painted(t, "sara.k@example.com", row, vec![]), "{t}");
        assert!(!painted(t, "+971 50 123 4567", row, vec![]), "{t}");
    }
    assert!(!painted("Button", "PIN: 4821", row, vec![]));
    let big = Rect::from_xywh(120, 150, 300, 200);
    assert!(!painted("ListItem", "PIN: 4821", big, vec![]));

    // OCR read it: only its words are painted, the rest of the row stays.
    let words = [
        ("PIN:", Rect::from_xywh(122, 202, 30, 20)),
        ("4821", Rect::from_xywh(160, 202, 40, 20)),
    ];
    assert!(!painted("Text", "PIN: 4821", row, vec![line(&words)]));
    // It read another secret in the row, but not this one.
    let words = [("sara.k@example.com", Rect::from_xywh(122, 202, 90, 20))];
    let name = "sara.k@example.com PIN: 4821";
    assert!(painted("ListItem", name, row, vec![line(&words)]));

    // A control scrolled out of view paints nothing.
    let mut gone = control("Text", "PIN: 4821", None, row);
    gone.offscreen = true;
    let s = read(vec![gone], vec![]);
    assert_eq!(px(s.image.as_ref().unwrap(), 300, 215), [255; 4]);
}

#[test]
fn accessibility_nodes_are_scrubbed_too() {
    let mut s = snap(vec![], vec![]);
    s.nodes = vec![
        UiNode {
            control_type: "Edit".into(),
            name: "PIN".into(),
            value: Some("4821".into()),
            ..Default::default()
        },
        UiNode {
            control_type: "DataItem".into(),
            name: "B2".into(),
            value: Some("AE07 0331 2345 6789 0123 456".into()),
            ..Default::default()
        },
    ];
    scrub_snapshot(&mut s);
    assert_eq!(s.nodes[0].value, None);
    assert_eq!(s.nodes[1].value.as_deref(), Some("[hidden bank account]"));
}

#[test]
fn a_file_address_keeps_only_the_file_name() {
    let long = format!(
        "file:///C:/Users/someone/{}/budget.ods",
        "folder/".repeat(40)
    );
    for (name, want) in [
        (
            "file:///C:/Users/someone/My%20files/budget.ods - LibreOffice Spreadsheets",
            "budget.ods - LibreOffice Spreadsheets",
        ),
        (
            "file://server/someone/budget.ods - LibreOffice",
            "budget.ods - LibreOffice",
        ),
        (long.as_str(), "budget.ods"),
        (
            "Sheet file:///home/someone/ميزانية.ods",
            "Sheet ميزانية.ods",
        ),
        // Other slashes are left alone.
        ("Income / Costs", "Income / Costs"),
        ("https://example.com/a/b", "https://example.com/a/b"),
    ] {
        assert_eq!(without_folders(name.into()), want);
    }
}

#[test]
fn ordinary_office_screen_is_untouched() {
    let l = line(&[
        ("Total", Rect::from_xywh(110, 200, 40, 20)),
        ("1,234.50", Rect::from_xywh(160, 200, 60, 20)),
    ]);
    let mut b = cand(
        Source::Uia,
        "Button",
        "Sum",
        Rect::from_xywh(110, 110, 30, 30),
    );
    b.id = 1;
    let mut s = snap(vec![b.clone()], vec![l.clone()]);
    let report = scrub_snapshot(&mut s);
    assert_eq!(report, Report::default());
    assert_eq!(s.candidates, vec![b]);
    assert_eq!(s.ocr_lines, vec![l]);
    assert_eq!(s.image, Some(white()));
    assert!(s.warnings.is_empty());
}

#[test]
fn private_apps_and_private_browsing_are_blocked() {
    assert_eq!(
        blocked_window(&win("KeePassXC.exe", "Passwords.kdbx")),
        Some("private_app")
    );
    assert_eq!(
        blocked_window(&win("credentialuibroker.exe", "Windows Security")),
        Some("private_app")
    );
    assert_eq!(
        blocked_window(&win("msedge.exe", "New tab - [InPrivate] - Microsoft Edge")),
        Some("private_browsing")
    );
    assert_eq!(
        blocked_window(&win("firefox.exe", "Mozilla Firefox Private Browsing")),
        Some("private_browsing")
    );
    assert_eq!(blocked_window(&win("scalc.exe", "Untitled 1")), None);
}

#[test]
fn incognito_is_told_from_the_accessible_name() {
    for name in [
        "Example Domain - Google Chrome (Incognito)",
        "Example Domain - Google Chrome Beta (Incognito)",
        "Example Domain - Google Chrome (Navigation priv\u{e9}e)",
        "Example Domain - Google Chrome (anonym)",
        "Example Domain - Google Chrome (\u{200f}التصفّح المتخفي\u{200f})",
        "\u{202b}Example Domain - Google Chrome (التصفّح المتخفي)\u{202c}",
        "Example Domain - Google Chrome (التصفح المتخفي)",
        "Example Domain - Microsoft Edge (InPrivate)",
        "Example Domain - Google Chrome（シークレット）",
        "Example Domain - Brave (Private)",
        "Notes (Incognito)",
    ] {
        assert!(private_accessible_name(name), "{name}");
    }
    for name in [
        "",
        "Example Domain - Google Chrome",
        "What is Incognito? (Incognito mode) - Google Chrome",
        "Example Domain - Google Chrome - Work (new)",
        "Report (final)",
        "Google Chrome (a browser) - Wikipedia - Google Chrome",
    ] {
        assert!(!private_accessible_name(name), "{name}");
    }
    assert!(needs_accessible_name(&win(
        "Chrome.exe",
        "Example Domain - Google Chrome"
    )));
    assert!(!needs_accessible_name(&win("scalc.exe", "Untitled 1")));
}

#[test]
fn shared_cases_match_the_sidecar() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/privacy/vectors.json");
    let data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert!(cases.len() >= 30);
    for case in cases {
        let text = case["text"].as_str().unwrap();
        let want = case["scrubbed"].as_str().unwrap();
        assert_eq!(detect::scrub(text).0, want, "input: {text}");
    }
}

// ---- The gate is wired into window reading. ----

/// A fake OS: one window showing a card number in OCR. Capture can be forbidden.
struct Fake {
    window: WindowInfo,
    allow_capture: bool,
    /// The name of the pane in the window on the first ask, and in the tree read later.
    names: (Option<&'static str>, &'static str),
    menu_open: bool,
}

impl WindowReader for Fake {
    fn platform(&self) -> &'static str {
        "fake"
    }
    fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
        Ok(Some(self.window.clone()))
    }
    fn accessible_names(&self, w: &WindowInfo) -> Vec<String> {
        // As in Chrome: the window's own name is its title, the pane in it says more.
        let pane = self.names.0.map(str::to_owned);
        std::iter::once(w.title.clone()).chain(pane).collect()
    }
    fn popups(&self, w: &WindowInfo) -> Vec<Popup> {
        assert!(
            w.process_name != "chrome.exe" && w.class_name != "Chrome_WidgetWin_1",
            "a browser's pop-ups hold saved addresses, cards and passwords"
        );
        if !self.menu_open {
            return Vec::new();
        }
        // An open menu, sticking out 40 px to the left of the window.
        vec![Popup {
            rect: Rect::from_xywh(w.rect.left - 40, w.rect.top, 60, 30),
            image: Some(Image::filled(60, 30, [9, 9, 9, 255])),
        }]
    }
    fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
        assert!(
            self.allow_capture,
            "a private window must never be captured"
        );
        let mut image = white();
        for i in 0..2000 {
            image.bgra[i * 4] = 0; // not blank
        }
        Ok(Captured {
            image,
            from_screen: false,
        })
    }
    fn accessibility_tree(
        &self,
        _w: &WindowInfo,
        _l: &WalkLimits,
    ) -> Result<Vec<UiNode>, SeeError> {
        assert!(self.allow_capture, "a private window must never be read");
        let node = |t: &str, n: &str, r: Rect, d: u32, p: Option<usize>| UiNode {
            control_type: t.into(),
            name: n.into(),
            rect: r,
            enabled: true,
            depth: d,
            parent: p,
            ..Default::default()
        };
        Ok(vec![
            node(
                "Window",
                &self.window.title,
                Rect::from_xywh(100, 100, 400, 300),
                0,
                None,
            ),
            node(
                "Pane",
                self.names.1,
                Rect::from_xywh(100, 100, 400, 300),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Pay",
                Rect::from_xywh(110, 110, 40, 20),
                1,
                Some(0),
            ),
            node(
                "Button",
                "Cancel",
                Rect::from_xywh(160, 110, 40, 20),
                1,
                Some(0),
            ),
        ])
    }
    fn ocr_languages(&self) -> Vec<String> {
        vec!["en-US".into()]
    }
    fn ocr_max_dimension(&self) -> u32 {
        10_000
    }
    fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
        // Image pixels are 2x; screen (210 + 50k, 300) for each group.
        let words = ["4111", "1111", "1111", "1111"]
            .iter()
            .enumerate()
            .map(|(k, t)| OcrWord {
                text: (*t).into(),
                rect: Rect::from_xywh(220 + 100 * k as i32, 400, 80, 30),
            })
            .collect();
        Ok(vec![RawLine { words }])
    }
}

#[test]
fn read_window_hides_card_numbers_before_returning() {
    let fake = Fake {
        window: win("shop.exe", "Checkout"),
        allow_capture: true,
        names: (None, "Shop"),
        menu_open: false,
    };
    let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert!(s.status.can_point(), "{:?}", s.status);
    let all = format!("{:?} {:?}", s.candidates, s.ocr_lines);
    assert!(!all.contains("4111"), "{all}");
    assert!(all.contains("[hidden card number]"));
    // Image (220/2, 400/2) = screen (210, 300): painted over.
    assert_eq!(px(s.image.as_ref().unwrap(), 215, 305), GREY);
}

#[test]
fn secrets_are_painted_over_with_a_menu_open_past_the_edge() {
    let fake = Fake {
        window: win("shop.exe", "Checkout"),
        allow_capture: true,
        names: (None, "Shop"),
        menu_open: true,
    };
    let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
    // The window keeps its own place; only the picture is wider.
    assert_eq!(
        s.window.as_ref().unwrap().rect,
        Rect::from_xywh(100, 100, 400, 300)
    );
    assert_eq!(s.view(), Rect::from_xywh(60, 100, 440, 300));
    let img = s.image.as_ref().unwrap();
    assert_eq!((img.width, img.height), (440, 300));
    let at = |x: usize, y: usize| &img.bgra[(y * 440 + x) * 4..][..3];
    assert_eq!(at(10, 10), [9, 9, 9]);
    // The number sits at the same image pixels as without a menu, and so does its paint.
    assert_eq!(at(115, 205), &GREY[..3]);
    let all = format!("{:?} {:?}", s.candidates, s.ocr_lines);
    assert!(!all.contains("4111"), "{all}");
}

#[test]
fn popups_of_an_unlisted_browser_are_not_captured() {
    let mut window = win("arc.exe", "Shop");
    window.class_name = "Chrome_WidgetWin_1".into();
    let fake = Fake {
        window,
        allow_capture: true,
        names: (None, "Shop"),
        menu_open: true,
    };
    let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert!(s.menus.is_empty());
}

#[test]
fn read_window_never_captures_a_private_app() {
    let fake = Fake {
        window: win("1Password.exe", "1Password"),
        allow_capture: false,
        names: (None, "1Password"),
        menu_open: false,
    };
    let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert_eq!(s.status, Status::Private);
    assert!(!s.status.can_point());
    assert!(s.image.is_none() && s.candidates.is_empty());
}

#[test]
fn read_window_never_captures_an_incognito_window() {
    let incognito = "Shop - Google Chrome (Incognito)";
    let fake = Fake {
        window: win("chrome.exe", "Shop - Google Chrome"),
        allow_capture: false,
        names: (Some(incognito), incognito),
        menu_open: false,
    };
    let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert_eq!(s.status, Status::Private);

    // Named only once the tree was read: what was captured is dropped.
    let late = Fake {
        window: win("chrome.exe", "Shop - Google Chrome"),
        allow_capture: true,
        names: (Some("Shop - Google Chrome"), incognito),
        menu_open: false,
    };
    let s = read_window(&late, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert_eq!(s.status, Status::Private);
    assert!(s.image.is_none() && s.nodes.is_empty() && s.candidates.is_empty());
    assert_eq!(s.window.unwrap().title, "");

    // An ordinary Chrome window is still read.
    let normal = Fake {
        window: win("chrome.exe", "Shop - Google Chrome"),
        allow_capture: true,
        names: (Some("Shop - Google Chrome"), "Shop - Google Chrome"),
        menu_open: false,
    };
    let s = read_window(&normal, Target::Handle(1), &ReadOptions::default()).unwrap();
    assert!(s.status.can_point(), "{:?}", s.status);
}

// ---- Screenshots never touch disk, and the core never calls the network. ----

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// Product code (everything under `src/`) must have no way to write files. The
/// opt-in debug dumper lives in `examples/`, which is not shipped.
#[test]
fn product_code_never_writes_files() {
    // Built from pieces so this file does not match itself.
    let banned: Vec<String> = [
        ["fs::", "write"],
        ["File::", "create"],
        ["Open", "Options"],
        ["fs::", "copy"],
        ["fs::", "rename"],
        ["png::", "Encoder"],
        ["Bitmap", "Encoder"],
        ["Storage", "File"],
        ["Create", "FileW"],
        ["Write", "File("],
        ["tempfile", "::"],
        [".save", "("],
        ["Clip", "board"],
    ]
    .iter()
    .map(|p| p.concat())
    .collect();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 10, "walked {}", src.display());
    let mut hits = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, l) in text.lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            for b in &banned {
                if code.contains(b.as_str()) {
                    hits.push(format!("{}:{}: {}", f.display(), n + 1, l.trim()));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "product code must not write files or use the clipboard (screenshots stay in memory). \
         If this is truly needed, it must be opt-in and reviewed for privacy:\n{}",
        hits.join("\n")
    );
}

/// Only the sidecar talks to models. The core has no HTTP client and no image encoder.
#[test]
fn core_has_no_network_or_image_file_crates() {
    let toml =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let deps = toml
        .split("[dev-dependencies]")
        .next()
        .unwrap()
        .split("[profile")
        .next()
        .unwrap();
    for name in [
        "reqwest", "ureq", "hyper", "isahc", "curl", "png", "image", "jpeg", "tempfile",
    ] {
        let present = deps.lines().any(|l| {
            l.trim_start().starts_with(&format!("{name} "))
                || l.trim_start().starts_with(&format!("{name}="))
        });
        assert!(
            !present,
            "`{name}` in the core's dependencies: review privacy first"
        );
    }
}
