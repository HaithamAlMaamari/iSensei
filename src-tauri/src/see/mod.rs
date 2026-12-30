//! See one app window. Owned by WP2.
//!
//! Capture only the foreground app window (its part of the screen when Windows
//! can't draw it by itself), read its UI Automation tree, and run OCR in English and Arabic. The
//! result is a numbered candidate list the pointing step picks from. Targets are
//! described by name, type and nearby text; rectangles are for this moment only
//! and are never stored in lessons.
//!
//! Everything OS-specific is in [`platform`]. The rest is plain Rust and is
//! tested on every OS.

pub mod candidates;
pub mod dump;
pub mod geometry;
pub mod image;
pub mod ocr;
pub mod platform;
pub mod popups;
pub mod text;
pub mod types;
pub mod walk;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use tauri::App;

use self::platform::{PointedElement, SeeError, Target, WalkLimits, WindowReader};
use self::types::{Snapshot, Status, Timings, UiNode, WindowInfo};

/// Called once at startup from [`crate::run`].
pub fn setup(_app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

/// How to read a window.
#[derive(Debug, Clone)]
pub struct ReadOptions {
    pub walk: WalkLimits,
    pub candidates: candidates::Options,
    /// OCR languages to try, by prefix, in order. Missing ones give a warning.
    pub ocr_languages: Vec<String>,
    /// Skip OCR (faster; accessibility tree only).
    pub skip_ocr: bool,
    /// Keep the image in the snapshot (for the brain's numbered screenshot).
    pub keep_image: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            walk: WalkLimits::default(),
            candidates: candidates::Options::default(),
            ocr_languages: vec!["en".into(), "ar".into()],
            skip_ocr: false,
            keep_image: true,
        }
    }
}

/// Browsers, whose windows hold web pages: many more controls than an app's own.
const BROWSERS: [&str; 7] = [
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "brave.exe",
    "vivaldi.exe",
    "opera.exe",
    "firefox.exe",
];

pub fn is_browser(process_name: &str) -> bool {
    BROWSERS.contains(&process_name.to_ascii_lowercase().as_str())
}

/// Windows whose pop-ups are never captured: browsers, and other programs built on
/// the same engines, known by the class of their windows. Theirs also hold saved
/// addresses, cards and passwords offered for a form, and password managers.
fn has_web_popups(window: &WindowInfo) -> bool {
    is_browser(&window.process_name)
        || window.class_name.starts_with("Chrome_WidgetWin")
        || window.class_name == "MozillaWindowClass"
}

/// Most candidates listed for a browser window. A busy page has more controls in
/// view than the default cap allows for an app.
const MAX_WEB_CANDIDATES: usize = 300;

fn ms(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

fn empty(platform: &'static str, status: Status) -> Snapshot {
    Snapshot {
        platform,
        status,
        window: None,
        menus: Vec::new(),
        image: None,
        nodes: Vec::new(),
        ocr_lines: Vec::new(),
        candidates: Vec::new(),
        as_told: None,
        warnings: Vec::new(),
        ocr_languages: Vec::new(),
        timings: Timings::default(),
    }
}

/// `snap` for a window that must not be read. Its title goes too: in a browser it is
/// the page's.
fn private(mut snap: Snapshot, why: &str) -> Snapshot {
    snap.status = Status::Private;
    snap.warnings.push(why.into());
    if let Some(w) = snap.window.as_mut() {
        w.title.clear();
        w.owner_title.clear();
    }
    snap
}

/// Picks the installed tag for each wanted language prefix (`en` → `en-US`).
pub fn pick_languages(installed: &[String], wanted: &[String]) -> (Vec<String>, Vec<String>) {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for want in wanted {
        let w = want.to_ascii_lowercase();
        let hit = installed.iter().find(|tag| {
            let t = tag.to_ascii_lowercase();
            t == w || t.starts_with(&format!("{w}-"))
        });
        match hit {
            Some(tag) => found.push(tag.clone()),
            None => missing.push(want.clone()),
        }
    }
    (found, missing)
}

/// The control that is drawn at a screen point. An app that reports its boxes unmirrored
/// (see [`geometry`]) also answers for the unmirrored place, so in a window known to do
/// that it is asked about the mirror image of the point, and the box is turned back.
pub fn element_at<R: WindowReader>(
    reader: &R,
    x: i32,
    y: i32,
) -> Result<Option<PointedElement>, SeeError> {
    let Some(at) = reader.element_at(x, y)? else {
        return Ok(None);
    };
    if at.node.control_type == "TitleBar" || !geometry::known_mirrored(at.window) {
        return Ok(Some(at));
    }
    let Some(window) = reader.find_window(Target::Handle(at.window))? else {
        return Ok(Some(at));
    };
    let Some(geometry::Verdict::Mirrored { axis }) = geometry::recall(&window) else {
        return Ok(Some(at));
    };
    // The pixel that `mirror` puts at `x`.
    let there = (2.0 * axis).round() as i32 - 1 - x;
    let mut answer = match reader.element_at(there, y)? {
        Some(e) if e.window == at.window => e,
        // Another window lies over the mirror image. Which control is here can't be told,
        // only that nothing else is on top of the window.
        _ => PointedElement {
            node: UiNode {
                control_type: "Pane".into(),
                rect: window.rect,
                enabled: true,
                ..Default::default()
            },
            containers: Vec::new(),
            ..at
        },
    };
    if answer.node.rect != window.rect {
        answer.node.rect = geometry::mirror(&answer.node.rect, axis);
    }
    Ok(Some(answer))
}

/// How often, and how far apart, a LibreOffice window is read again when it gave no
/// control of its own yet.
const EMPTY_TRIES: u32 = 3;
const EMPTY_WAIT: Duration = Duration::from_millis(200);

/// Reads one window with the given backend. Blocking; run it off the UI thread
/// (see [`read_window_blocking`] for a version with a timeout).
pub fn read_window<R: WindowReader>(
    reader: &R,
    target: Target,
    opts: &ReadOptions,
) -> Result<Snapshot, SeeError> {
    read_window_again(reader, target, opts, EMPTY_TRIES)
}

/// [`read_window`], with the number of times it may still start over. It starts over
/// from the top, so the picture and the controls are of the same moment.
fn read_window_again<R: WindowReader>(
    reader: &R,
    target: Target,
    opts: &ReadOptions,
    tries: u32,
) -> Result<Snapshot, SeeError> {
    let start = Instant::now();
    let platform = reader.platform();
    let t = Instant::now();
    let found = reader.find_window(target)?;
    let mut timings = Timings {
        find_window: ms(t),
        ..Timings::default()
    };
    let Some(window) = found else {
        let mut s = empty(platform, Status::NoAppWindow);
        s.timings = timings;
        return Ok(s);
    };
    let mut snap = empty(platform, Status::Ok);
    snap.window = Some(window.clone());
    if window.minimized {
        snap.status = Status::Minimized;
        return Ok(snap);
    }
    if window.elevated_above_us == Some(true) {
        // The OS blocks reading it, and we must not pretend we can see it.
        snap.status = Status::Elevated;
        return Ok(snap);
    }
    // WP7: password managers, credential prompts, private browsing: never read.
    let check_name = crate::privacy::needs_accessible_name(&window);
    let blocked = crate::privacy::blocked_window(&window).or_else(|| {
        (check_name
            && reader
                .accessible_names(&window)
                .iter()
                .any(|n| crate::privacy::private_accessible_name(n)))
        .then_some("private_browsing")
    });
    if let Some(why) = blocked {
        return Ok(private(snap, why));
    }

    // Capture.
    let t = Instant::now();
    let image = match reader.capture(&window) {
        Ok(c) => {
            if c.from_screen {
                snap.warnings.push("capture_fallback_screen".into());
            }
            Some(c.image)
        }
        Err(SeeError::WindowGone) => return Err(SeeError::WindowGone),
        Err(e) => {
            snap.warnings.push(format!("capture_failed: {e}"));
            None
        }
    };
    // Menus open over the window are windows of their own; add them to the picture.
    let popups = if has_web_popups(&window) {
        Vec::new()
    } else {
        reader.popups(&window)
    };
    let image = image.map(|img| {
        let (img, drawn) = popups::compose(window.rect, img, &popups);
        snap.menus = drawn;
        img
    });
    // What the picture shows. `window` stays the app window itself.
    let view = WindowInfo {
        rect: snap.view(),
        ..window.clone()
    };
    timings.capture = ms(t);
    let image_blank = image.as_ref().is_none_or(image::is_blank);
    if image_blank && image.is_some() {
        snap.warnings.push("capture_blank".into());
    }

    // Accessibility tree.
    let t = Instant::now();
    let mut nodes = match reader.accessibility_tree(&window, &opts.walk) {
        Ok(n) => n,
        Err(SeeError::WindowGone) => return Err(SeeError::WindowGone),
        Err(e) => {
            snap.warnings.push(format!("accessibility_failed: {e}"));
            Vec::new()
        }
    };
    timings.accessibility = ms(t);
    if tries > 0 && geometry::drawn_by_libreoffice(&window) && !walk::has_controls(&nodes) {
        std::thread::sleep(EMPTY_WAIT);
        let mut snap = read_window_again(reader, Target::Handle(window.handle), opts, tries - 1)?;
        if tries == EMPTY_TRIES {
            snap.warnings
                .push("read_again: no controls at first".into());
        }
        return Ok(snap);
    }
    if check_name {
        // The picture taken above is dropped here, before anything else sees it.
        if nodes.len() <= 1 {
            // Without its tree there is no telling whether the window is private.
            snap.status = Status::Unreadable;
            return Ok(snap);
        }
        if nodes
            .iter()
            .filter(|n| n.depth <= 1)
            .any(|n| crate::privacy::private_accessible_name(&n.name))
        {
            // The browser had not named its window yet a moment ago.
            return Ok(private(snap, "private_browsing"));
        }
    }
    geometry::hide_scrolled_rows(&window, &mut nodes);
    if nodes.len() >= opts.walk.max_nodes {
        snap.warnings.push("accessibility_node_cap_reached".into());
    }
    if nodes.len() <= 1 && window.elevated_above_us.is_none() {
        snap.warnings.push("maybe_elevated".into());
    }

    // OCR in each language, merged.
    let t = Instant::now();
    let installed = reader.ocr_languages();
    snap.ocr_languages = installed.clone();
    if !opts.skip_ocr
        && let Some(img) = image.as_ref().filter(|_| !image_blank)
    {
        let (langs, missing) = pick_languages(&installed, &opts.ocr_languages);
        for m in missing {
            snap.warnings.push(format!("ocr_language_missing: {m}"));
        }
        let max_dim = reader.ocr_max_dimension().max(1);
        let factor = image::ocr_scale(img.width, img.height, max_dim);
        let big = image::upscale(img, factor);
        let mut per_engine = Vec::new();
        let read = reader.ocr_each(&big, &langs);
        for (lang, lines) in langs.into_iter().zip(read) {
            match lines {
                Ok(raw) => per_engine.push(ocr::finish_lines(
                    raw,
                    f64::from(factor),
                    (view.rect.left, view.rect.top),
                    &lang,
                )),
                Err(e) => snap.warnings.push(format!("ocr_failed {lang}: {e}")),
            }
        }
        snap.ocr_lines = ocr::merge(per_engine);
    }
    timings.ocr = ms(t);

    // Some apps mirror what they draw for Arabic but report unmirrored boxes.
    // Check the tree against OCR (true pixels); reuse the verdict on quick
    // re-reads without OCR.
    let mut mirrored = false;
    // Password boxes at the other place they could be, while the direction is only assumed.
    let mut maybe_secret: Vec<types::Rect> = Vec::new();
    let mut told: Option<Vec<UiNode>> = None;
    let lists = if geometry::small_libreoffice(&window) {
        popups::open_lists(&nodes)
    } else {
        Vec::new()
    };
    if nodes.len() > 1 {
        let verdict = if opts.skip_ocr {
            geometry::recall(&window)
        } else {
            // An open list has a line of its own, so its rows have no say.
            let mut asked = nodes.clone();
            for &i in lists.iter().flatten() {
                asked[i].offscreen = true;
            }
            let (mut v, votes) = geometry::check(&window, &asked, &snap.ocr_lines);
            if let Some(known) = geometry::from_the_app(&window, votes)
                && geometry::line_fits(&window, &asked, &snap.ocr_lines)
            {
                v = known;
            }
            geometry::remember(&window, v, votes);
            if votes.direct + votes.mirrored > 0 {
                snap.warnings.push(format!(
                    "geometry_votes: direct {} mirrored {}",
                    votes.direct, votes.mirrored
                ));
            }
            Some(v)
        };
        if opts.skip_ocr && !matches!(verdict, None | Some(geometry::Verdict::Trusted)) {
            told = Some(nodes.clone());
        }
        match verdict {
            Some(geometry::Verdict::Mirrored { axis }) => {
                mirrored = true;
                // Too little text to go by: no control stays because a word seems to be at it.
                let assumed = !geometry::known_for_sure(window.handle);
                if assumed {
                    let secret = nodes.iter().filter(|n| n.is_password);
                    maybe_secret.extend(secret.map(|n| n.rect));
                }
                let ocr: &[_] = if assumed { &[] } else { &snap.ocr_lines };
                let boxes: Vec<_> = nodes.iter().map(|n| n.rect).collect();
                geometry::apply(&window, &mut nodes, ocr, axis);
                geometry::show_turned_into_view(&window, &mut nodes, &boxes);
                geometry::hide_scrolled_rows(&window, &mut nodes);
                let centre = window.rect.center().0;
                popups::place_lists(&mut nodes, &boxes, &lists, &popups, centre, window.scale);
                snap.warnings.push("geometry_mirrored_fixed".into());
            }
            Some(geometry::Verdict::Unverified) => {
                // A wrong point is worse than none: keep only what pixels prove.
                // Password fields stay, masked at both possible places.
                let axis = geometry::mirror_line(&window).unwrap_or(window.rect.center().0);
                let mut kept = vec![nodes[0].clone()];
                for n in nodes.iter().skip(1).filter(|n| n.is_password) {
                    let mut a = n.clone();
                    a.parent = Some(0);
                    a.depth = 1;
                    let mut b = a.clone();
                    let (l, r) = (b.rect.left, b.rect.right);
                    b.rect.left = (2.0 * axis - f64::from(r)).round() as i32;
                    b.rect.right = (2.0 * axis - f64::from(l)).round() as i32;
                    kept.push(a);
                    kept.push(b);
                }
                nodes = kept;
                snap.warnings.push("geometry_unverified".into());
            }
            _ => {}
        }
    }

    let with_popups = |nodes: &mut Vec<UiNode>, mirrored: bool| {
        popups::place(nodes, &popups, window.scale, mirrored);
        popups::show_button_lists(nodes, &popups, window.scale);
        popups::hide_covered(nodes, &popups);
        popups::hide_behind_drop_downs(nodes, &popups);
        popups::name_table_grid(nodes, &popups);
    };
    with_popups(&mut nodes, mirrored);

    // Candidates.
    let t = Instant::now();
    let mut build_opts = opts.candidates.clone();
    if is_browser(&window.process_name) {
        build_opts.max_candidates = build_opts.max_candidates.max(MAX_WEB_CANDIDATES);
    }
    snap.ocr_lines
        .retain(|l| !maybe_secret.iter().any(|m| l.rect.fraction_inside(m) > 0.3));
    let built = candidates::build(&view, &nodes, &snap.ocr_lines, &build_opts);
    timings.candidates = ms(t);
    if built.dropped_by_cap > 0 {
        snap.warnings.push(format!(
            "candidates_dropped_by_cap: {}",
            built.dropped_by_cap
        ));
    }
    snap.status = if nodes.len() <= 1 && image_blank {
        Status::Unreadable
    } else if built.thin_tree {
        Status::TextOnly
    } else {
        Status::Ok
    };
    snap.candidates = built.candidates;
    snap.nodes = nodes;
    // Password fields are painted over before the image can go anywhere.
    let masked: Vec<_> = snap
        .candidates
        .iter()
        .filter(|c| c.masked)
        .map(|c| c.rect)
        .chain(maybe_secret)
        .collect();
    snap.ocr_lines
        .retain(|l| !masked.iter().any(|m| l.rect.fraction_inside(m) > 0.3));
    let mut image = image;
    if let Some(img) = image.as_mut() {
        image::mask(img, (view.rect.left, view.rect.top), &masked);
    }
    snap.image = if opts.keep_image { image } else { None };
    // WP7: hide secret-looking text and secret fields in text and image.
    crate::privacy::scrub_snapshot(&mut snap);
    snap.as_told = told.map(|mut nodes| {
        with_popups(&mut nodes, false);
        let mut s = Snapshot {
            candidates: candidates::build(&view, &nodes, &[], &build_opts).candidates,
            nodes,
            ..empty(snap.platform, snap.status)
        };
        s.window = snap.window.clone();
        crate::privacy::scrub_snapshot(&mut s);
        s.candidates
    });
    timings.total = ms(start);
    snap.timings = timings;
    Ok(snap)
}

/// Reads one window on a fresh thread and gives up after `timeout`. A hung app
/// can strand that one thread, never the caller.
pub fn read_window_blocking(
    target: Target,
    opts: ReadOptions,
    timeout: Duration,
) -> Result<Snapshot, SeeError> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("isensei-see".into())
        .spawn(move || {
            let reader = platform::backend();
            let _ = tx.send(read_window(&reader, target, &opts));
        })
        .map_err(|e| SeeError::Os(format!("could not start reader thread: {e}")))?;
    rx.recv_timeout(timeout)
        .map_err(|_| SeeError::Os("reading the window timed out".into()))?
}

/// Debug command: reads the app window in front and returns the dump (no image).
#[tauri::command]
pub async fn see_snapshot() -> Result<dump::DebugDump, String> {
    let target = Target::Foreground {
        skip_process: std::process::id(),
    };
    let opts = ReadOptions {
        keep_image: false,
        ..ReadOptions::default()
    };
    tauri::async_runtime::spawn_blocking(move || {
        read_window_blocking(target, opts, Duration::from_secs(15))
            .map(|s| dump::DebugDump::from_snapshot(&s))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::ocr::RawLine;
    use super::platform::Captured;
    use super::types::{Image, OcrWord, Rect};
    use super::*;

    /// A fake OS for testing the pipeline anywhere.
    struct Fake {
        window: Option<WindowInfo>,
        nodes: Vec<UiNode>,
        image: Image,
        langs: Vec<String>,
    }

    fn win() -> WindowInfo {
        WindowInfo {
            handle: 7,
            process_id: 1,
            process_name: "scalc.exe".into(),
            title: "Untitled 1 - LibreOffice Calc".into(),
            class_name: "SALFRAME".into(),
            owner_title: String::new(),
            owner_rect: None,
            rect: Rect::from_xywh(100, 100, 400, 300),
            scale: 1.0,
            rtl_layout: false,
            minimized: false,
            elevated_above_us: Some(false),
        }
    }

    fn textured() -> Image {
        let mut img = Image::filled(400, 300, [255, 255, 255, 255]);
        for i in 0..2000 {
            img.bgra[i * 4] = 0;
        }
        img
    }

    impl WindowReader for Fake {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
            Ok(self.window.clone())
        }
        fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
            Ok(Captured {
                image: self.image.clone(),
                from_screen: false,
            })
        }
        fn accessibility_tree(
            &self,
            _w: &WindowInfo,
            _l: &WalkLimits,
        ) -> Result<Vec<UiNode>, SeeError> {
            Ok(self.nodes.clone())
        }
        fn ocr_languages(&self) -> Vec<String> {
            self.langs.clone()
        }
        fn ocr_max_dimension(&self) -> u32 {
            10_000
        }
        fn ocr(&self, img: &Image, lang: &str) -> Result<Vec<RawLine>, SeeError> {
            // Image is upscaled 2x; report one word per engine at image pixels.
            assert_eq!(img.width, 800);
            let text = if lang.starts_with("ar") {
                "ورقة"
            } else {
                "Sheet"
            };
            let left = if lang.starts_with("ar") { 600 } else { 20 };
            Ok(vec![RawLine {
                words: vec![OcrWord {
                    text: text.into(),
                    rect: Rect::from_xywh(left, 560, 60, 24),
                }],
            }])
        }
    }

    fn nodes() -> Vec<UiNode> {
        let mk = |t: &str, n: &str, r: Rect, d: u32, p: Option<usize>| UiNode {
            control_type: t.into(),
            name: n.into(),
            rect: r,
            enabled: true,
            depth: d,
            parent: p,
            ..Default::default()
        };
        vec![
            mk(
                "Window",
                "Calc",
                Rect::from_xywh(100, 100, 400, 300),
                0,
                None,
            ),
            mk(
                "Button",
                "Sum",
                Rect::from_xywh(110, 110, 30, 30),
                1,
                Some(0),
            ),
            mk(
                "Button",
                "Bold",
                Rect::from_xywh(150, 110, 30, 30),
                1,
                Some(0),
            ),
            mk(
                "ComboBox",
                "Font Name",
                Rect::from_xywh(190, 110, 100, 30),
                1,
                Some(0),
            ),
        ]
    }

    #[test]
    fn pipeline_reads_window_with_both_ocr_languages() {
        let fake = Fake {
            window: Some(win()),
            nodes: nodes(),
            image: textured(),
            langs: vec!["en-US".into(), "ar-SA".into()],
        };
        let snap = read_window(&fake, Target::Handle(7), &ReadOptions::default()).unwrap();
        assert_eq!(snap.status, Status::Ok);
        assert!(snap.warnings.is_empty(), "{:?}", snap.warnings);
        let names: Vec<_> = snap.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Sum", "Bold", "Font Name", "Sheet", "ورقة"]);
        // OCR boxes map back to screen pixels: 20/2 + 100 = 110, 560/2 + 100 = 380.
        let sheet = snap.candidates.iter().find(|c| c.name == "Sheet").unwrap();
        assert_eq!(sheet.rect, Rect::from_xywh(110, 380, 30, 12));
        assert!(snap.image.is_some());
    }

    #[test]
    fn missing_arabic_ocr_is_reported() {
        let fake = Fake {
            window: Some(win()),
            nodes: nodes(),
            image: textured(),
            langs: vec!["en-US".into()],
        };
        let snap = read_window(&fake, Target::Handle(7), &ReadOptions::default()).unwrap();
        assert!(
            snap.warnings
                .contains(&"ocr_language_missing: ar".to_string())
        );
    }

    #[test]
    fn elevated_window_is_not_read() {
        let mut w = win();
        w.elevated_above_us = Some(true);
        let fake = Fake {
            window: Some(w),
            nodes: nodes(),
            image: textured(),
            langs: vec![],
        };
        let snap = read_window(&fake, Target::Handle(7), &ReadOptions::default()).unwrap();
        assert_eq!(snap.status, Status::Elevated);
        assert!(!snap.status.can_point());
        assert!(snap.candidates.is_empty() && snap.image.is_none());
    }

    #[test]
    fn no_window_and_minimized() {
        let fake = Fake {
            window: None,
            nodes: vec![],
            image: textured(),
            langs: vec![],
        };
        let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
        assert_eq!(s.status, Status::NoAppWindow);
        let mut w = win();
        w.minimized = true;
        let fake = Fake {
            window: Some(w),
            nodes: vec![],
            image: textured(),
            langs: vec![],
        };
        let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
        assert_eq!(s.status, Status::Minimized);
    }

    #[test]
    fn blank_capture_and_no_tree_is_unreadable() {
        let fake = Fake {
            window: Some(win()),
            nodes: nodes()[..1].to_vec(),
            image: Image::filled(400, 300, [0, 0, 0, 255]),
            langs: vec!["en-US".into()],
        };
        let s = read_window(&fake, Target::Handle(1), &ReadOptions::default()).unwrap();
        assert_eq!(s.status, Status::Unreadable);
        assert!(s.warnings.contains(&"capture_blank".to_string()));
    }

    #[test]
    fn password_pixels_and_text_are_masked() {
        let mut n = nodes();
        // The fake OCR reads "Sheet" at screen (110, 380); put a password box there.
        n.push(UiNode {
            control_type: "Edit".into(),
            name: "Password".into(),
            rect: Rect::from_xywh(105, 375, 60, 25),
            enabled: true,
            is_password: true,
            depth: 1,
            parent: Some(0),
            ..Default::default()
        });
        let fake = Fake {
            window: Some(win()),
            nodes: n,
            image: textured(),
            langs: vec!["en-US".into()],
        };
        let s = read_window(&fake, Target::Handle(7), &ReadOptions::default()).unwrap();
        assert!(s.ocr_lines.iter().all(|l| l.text != "Sheet"));
        assert!(s.candidates.iter().all(|c| c.name != "Sheet"));
        let img = s.image.unwrap();
        // Screen (110, 380) is image (10, 280).
        let i = (280 * img.width as usize + 10) * 4;
        assert_eq!(&img.bgra[i..i + 4], &[128, 128, 128, 255]);
    }

    /// Arabic LibreOffice: tree boxes unmirrored, pixels mirrored.
    struct MirrorFake(u64);

    impl WindowReader for MirrorFake {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
            Ok(Some(WindowInfo {
                handle: self.0,
                ..geometry::tests::win(false)
            }))
        }
        fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
            let mut img = Image::filled(1920, 1040, [255, 255, 255, 255]);
            for i in 0..5000 {
                img.bgra[i * 4] = 0;
            }
            Ok(Captured {
                image: img,
                from_screen: false,
            })
        }
        fn accessibility_tree(
            &self,
            _w: &WindowInfo,
            _l: &WalkLimits,
        ) -> Result<Vec<UiNode>, SeeError> {
            Ok(geometry::tests::mirrored_calc().0)
        }
        fn ocr_languages(&self) -> Vec<String> {
            vec!["ar-SA".into()]
        }
        fn ocr_max_dimension(&self) -> u32 {
            1920 // no upscale, so OCR boxes are screen boxes
        }
        fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
            Ok(geometry::tests::mirrored_calc()
                .1
                .into_iter()
                .map(|l| RawLine { words: l.words })
                .collect())
        }
    }

    #[test]
    fn mirrored_arabic_window_is_corrected_and_remembered() {
        let snap =
            read_window(&MirrorFake(99), Target::Handle(99), &ReadOptions::default()).unwrap();
        assert!(
            snap.warnings
                .contains(&"geometry_mirrored_fixed".to_string())
        );
        let bold = snap.candidates.iter().find(|c| c.name == "غامق").unwrap();
        assert!(bold.rect.left > 1500, "{:?}", bold.rect);
        // The quick re-read before pointing (no OCR) applies the same fix.
        let quick = ReadOptions {
            skip_ocr: true,
            ..ReadOptions::default()
        };
        let again = read_window(&MirrorFake(99), Target::Handle(99), &quick).unwrap();
        let bold_again = again.nodes.iter().find(|n| n.name == "غامق").unwrap();
        assert_eq!(bold_again.rect, bold.rect);
    }

    /// A small Arabic dialog with a password box and nothing to read.
    struct SecretDialog {
        handle: u64,
        process_id: u32,
    }

    const TOLD: Rect = Rect::new(120, 60, 220, 80);
    const DRAWN: Rect = Rect::new(380, 60, 480, 80);

    impl WindowReader for SecretDialog {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
            Ok(Some(WindowInfo {
                handle: self.handle,
                process_id: self.process_id,
                class_name: "SALSUBFRAME".into(),
                rect: Rect::new(0, 0, 600, 200),
                ..geometry::tests::win(true)
            }))
        }
        fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
            let mut image = Image::filled(600, 200, [255, 255, 255, 255]);
            image.bgra[..4000].fill(0); // not a blank picture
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
            let node = |t: &str, rect, parent| UiNode {
                control_type: t.into(),
                rect,
                enabled: true,
                parent,
                ..Default::default()
            };
            let mut secret = node("Edit", TOLD, Some(0));
            secret.name = "Password".into();
            secret.is_password = true;
            secret.depth = 1;
            Ok(vec![
                node("Window", Rect::new(0, 0, 600, 200), None),
                secret,
            ])
        }
        fn ocr_languages(&self) -> Vec<String> {
            vec!["ar-SA".into()]
        }
        fn ocr_max_dimension(&self) -> u32 {
            600
        }
        fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
            let word = |rect| RawLine {
                words: vec![types::OcrWord {
                    text: "hunter2".into(),
                    rect,
                }],
            };
            Ok(vec![word(TOLD), word(DRAWN)])
        }
        fn element_at(&self, _x: i32, _y: i32) -> Result<Option<PointedElement>, SeeError> {
            Ok(None)
        }
    }

    #[test]
    fn a_password_box_is_covered_at_both_places_while_the_mirror_is_only_assumed() {
        let main = WindowInfo {
            handle: 6301,
            process_id: 6300,
            class_name: "SALFRAME".into(),
            ..geometry::tests::win(false)
        };
        let votes = geometry::Votes {
            direct: 0,
            mirrored: 5,
        };
        geometry::remember(&main, geometry::Verdict::Mirrored { axis: 960.0 }, votes);
        let dialog = SecretDialog {
            handle: 6302,
            process_id: 6300,
        };
        for skip_ocr in [false, true] {
            let opts = ReadOptions {
                keep_image: true,
                skip_ocr,
                ..ReadOptions::default()
            };
            let snap = read_window(&dialog, Target::Handle(6302), &opts).unwrap();
            let boxes: Vec<_> = snap.candidates.iter().map(|c| c.rect).collect();
            assert_eq!(boxes, [DRAWN], "one box to point at");
            assert_eq!(snap.ocr_lines, []);
            let image = snap.image.unwrap();
            for place in [TOLD, DRAWN] {
                let (x, y) = place.center();
                let at = (y as usize * 600 + x as usize) * 4;
                assert_ne!(image.bgra[at..at + 3], [255, 255, 255], "{place:?}");
            }
        }
    }

    #[test]
    fn a_quick_read_is_the_same_screen_before_and_after_the_mirror_is_known() {
        use crate::ask::guide::signature;
        let quick = ReadOptions {
            skip_ocr: true,
            ..ReadOptions::default()
        };
        let read = |opts: &ReadOptions| {
            read_window(&MirrorFake(4104), Target::Handle(4104), opts).unwrap()
        };
        let before = read(&quick);
        read(&ReadOptions::default());
        let after = read(&quick);
        let bold = |s: &Snapshot| {
            let found = s.candidates.iter().find(|c| c.name == "غامق");
            found.unwrap().rect
        };
        assert_ne!(bold(&before), bold(&after));
        assert_eq!(signature(&before), signature(&after));
    }

    /// The same window, with another one over the unmirrored place of "Bold".
    struct MirrorPoint {
        handle: u64,
        dialog: Option<Rect>,
    }

    impl WindowReader for MirrorPoint {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
            Ok(Some(WindowInfo {
                handle: self.handle,
                ..geometry::tests::win(false)
            }))
        }
        fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
            Err(SeeError::NotSupported)
        }
        fn accessibility_tree(
            &self,
            _w: &WindowInfo,
            _l: &WalkLimits,
        ) -> Result<Vec<UiNode>, SeeError> {
            Ok(Vec::new())
        }
        fn ocr_languages(&self) -> Vec<String> {
            Vec::new()
        }
        fn ocr_max_dimension(&self) -> u32 {
            1
        }
        fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
            Ok(Vec::new())
        }
        fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
            let inside = |r: &Rect| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            let over = self.dialog.is_some_and(|r| inside(&r));
            let nodes = geometry::tests::mirrored_calc().0;
            let node = nodes.into_iter().rev().find(|n| inside(&n.rect));
            Ok(node.map(|node| PointedElement {
                node: if over { UiNode::default() } else { node },
                containers: vec![],
                window: if over { 5 } else { self.handle },
                process_id: 5,
            }))
        }
    }

    #[test]
    fn what_is_at_a_point_of_a_mirrored_window_is_what_is_drawn_there() {
        let bold = |handle, dialog| {
            let reader = MirrorPoint { handle, dialog };
            let window = reader.find_window(Target::Handle(handle)).unwrap().unwrap();
            let (mut nodes, ocr) = geometry::tests::mirrored_calc();
            let told = nodes.iter().find(|n| n.name == "غامق").unwrap().rect;
            let axis = window.rect.center().0;
            geometry::apply(&window, &mut nodes, &ocr, axis);
            let drawn = nodes.iter().find(|n| n.name == "غامق").unwrap().rect;
            (reader, window, axis, told, drawn)
        };
        let (reader, window, axis, told, drawn) = bold(4101, None);
        geometry::remember(
            &window,
            geometry::Verdict::Mirrored { axis },
            geometry::Votes::default(),
        );
        for x in [drawn.left, drawn.right - 1] {
            let at = element_at(&reader, x, drawn.top + 1).unwrap().unwrap();
            assert_eq!((at.node.name.as_str(), at.node.rect), ("غامق", drawn));
        }
        // Another window over the place the app would be asked about: not taken for Bold's.
        let (reader, window, axis, ..) = bold(4102, Some(told));
        geometry::remember(
            &window,
            geometry::Verdict::Mirrored { axis },
            geometry::Votes::default(),
        );
        let (x, y) = (drawn.left + 2, drawn.top + 2);
        let at = element_at(&reader, x, y).unwrap().unwrap();
        assert_eq!((at.node.name.as_str(), at.window), ("", 4102));
        // A window that is not mirrored is asked as it is.
        let (reader, window, _, told, _) = bold(4103, None);
        geometry::remember(
            &window,
            geometry::Verdict::Trusted,
            geometry::Votes::default(),
        );
        let at = element_at(&reader, told.left + 1, told.top + 1)
            .unwrap()
            .unwrap();
        assert_eq!((at.node.name.as_str(), at.node.rect), ("غامق", told));
    }

    /// A window that gives its controls with read `full_at`. Every picture is as wide as
    /// the number of pictures taken, plus 100.
    struct SlowStart {
        class_name: &'static str,
        full_at: usize,
        reads: std::cell::Cell<usize>,
        pictures: std::cell::Cell<usize>,
    }

    impl WindowReader for SlowStart {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn find_window(&self, _t: Target) -> Result<Option<WindowInfo>, SeeError> {
            Ok(Some(WindowInfo {
                handle: 6401,
                class_name: self.class_name.into(),
                ..geometry::tests::win(false)
            }))
        }
        fn capture(&self, _w: &WindowInfo) -> Result<Captured, SeeError> {
            self.pictures.set(self.pictures.get() + 1);
            let width = 100 + self.pictures.get() as u32;
            Ok(Captured {
                image: Image {
                    width,
                    height: 40,
                    bgra: [0, 90, 200, 255].repeat(width as usize * 40),
                },
                from_screen: false,
            })
        }
        fn accessibility_tree(
            &self,
            w: &WindowInfo,
            _l: &WalkLimits,
        ) -> Result<Vec<UiNode>, SeeError> {
            self.reads.set(self.reads.get() + 1);
            let node = |kind: &str, name: &str, parent| UiNode {
                control_type: kind.into(),
                name: name.into(),
                rect: w.rect,
                parent,
                ..UiNode::default()
            };
            let mut nodes = vec![
                node("Window", "Untitled 1", None),
                node("TitleBar", "Untitled 1", Some(0)),
                node("Button", "Close", Some(1)),
            ];
            if self.reads.get() >= self.full_at {
                nodes.push(node("Button", "Table", Some(0)));
            }
            Ok(nodes)
        }
        fn ocr_languages(&self) -> Vec<String> {
            Vec::new()
        }
        fn ocr_max_dimension(&self) -> u32 {
            4096
        }
        fn ocr(&self, _img: &Image, _lang: &str) -> Result<Vec<RawLine>, SeeError> {
            Ok(Vec::new())
        }
        fn element_at(&self, _x: i32, _y: i32) -> Result<Option<PointedElement>, SeeError> {
            Ok(None)
        }
    }

    #[test]
    fn a_libreoffice_window_without_controls_is_read_again_picture_and_all() {
        // Reads made, whether the button is there, and which picture was kept.
        let run = |class_name, full_at| {
            let window = SlowStart {
                class_name,
                full_at,
                reads: Default::default(),
                pictures: Default::default(),
            };
            let opts = ReadOptions {
                keep_image: true,
                ..ReadOptions::default()
            };
            let snap = read_window(&window, Target::Handle(6401), &opts).unwrap();
            let table = snap.nodes.iter().any(|n| n.name == "Table");
            (window.reads.get(), table, snap.image.unwrap().width - 100)
        };
        assert_eq!(run("SALFRAME", 1), (1, true, 1));
        assert_eq!(run("SALFRAME", 2), (2, true, 2));
        assert_eq!(run("SALFRAME", 4), (4, true, 4));
        assert_eq!(run("SALFRAME", 9), (4, false, 4));
        assert_eq!(run("Notepad", 2), (1, false, 1));
    }

    #[test]
    fn picks_installed_language_tags() {
        let installed = vec![
            "en-US".to_string(),
            "ar-SA".to_string(),
            "fr-FR".to_string(),
        ];
        let (found, missing) = pick_languages(&installed, &["ar".into(), "en".into(), "de".into()]);
        assert_eq!(found, vec!["ar-SA", "en-US"]);
        assert_eq!(missing, vec!["de"]);
    }

    #[cfg(not(windows))]
    #[test]
    fn unsupported_os_says_so() {
        let r = read_window_blocking(
            Target::Foreground { skip_process: 0 },
            ReadOptions::default(),
            Duration::from_secs(5),
        );
        assert_eq!(r.unwrap_err(), SeeError::NotSupported);
    }
}
