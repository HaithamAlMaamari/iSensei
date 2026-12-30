//! Privacy gate. Owned by WP7.
//!
//! Runs on every snapshot before anything can leave the machine:
//!
//! 1. **Private apps are not read at all.** Password managers, Windows
//!    credential prompts and private browser windows: no capture, no tree, no
//!    OCR ([`blocked_window`], status `private`). Chromium browsers name a private
//!    window only to accessibility tools ([`private_accessible_name`]).
//! 2. **Password fields** are greyed and emptied by `see` itself (WP2).
//! 3. **Secret-labelled fields** ("PIN", "CVV", "Card number", "رمز التحقق")
//!    lose their value and are greyed in the image, like password fields.
//! 4. **Secret-looking text** anywhere (card numbers that pass Luhn, IBANs that
//!    pass mod-97, Emirates ID and US SSN numbers, emails, API keys and
//!    tokens, "password: ..." values) is replaced by `[hidden ...]` in every
//!    string and painted over in the image, word by word.
//! 5. **Addresses of files** in control names are cut to the file's name
//!    ([`without_folders`], as the OS backend reads them): LibreOffice Calc names its
//!    sheet area `file:///C:/Users/<name>/...`, which is not on screen.
//!
//! The sidecar scrubs the same patterns from all text once more before any
//! model call, and can be locked to local models only (`[privacy] local_only`).
//! Screenshots live in memory only; `tests::product_code_never_writes_files`
//! fails the build if product code gains a way to write files.

pub mod detect;

use std::collections::BTreeSet;

use crate::see::image;
use crate::see::types::{Candidate, Rect, Snapshot, Source, WindowInfo};

pub use detect::Kind;

/// Apps whose windows are never captured or read.
const PRIVATE_APPS: [&str; 13] = [
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "dashlane.exe",
    "lastpass.exe",
    "nordpass.exe",
    "enpass.exe",
    "roboform.exe",
    "protonpass.exe",
    "keeper.exe",
    // Windows credential and sign-in prompts.
    "credentialuibroker.exe",
    "consent.exe",
];

/// Window title markers of private browsing.
const PRIVATE_TITLES: [&str; 4] = [
    "[inprivate]",
    "inprivate browsing",
    "private browsing",
    "incognito",
];

/// Chromium browsers whose window title does not say when a window is private.
/// They say it only in the name they give accessibility tools.
const CHROMIUM_BROWSERS: [&str; 6] = [
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "brave.exe",
    "vivaldi.exe",
    "opera.exe",
];

/// How those names spell the browser, before the private marker.
const BROWSER_NAMES: [&str; 7] = [
    "google chrome",
    "chromium",
    "microsoft edge",
    "brave",
    "vivaldi",
    "opera",
    "opera gx",
];

/// Release channels that may follow the browser's name.
const CHANNELS: [&str; 4] = ["beta", "dev", "canary", "sxs"];

/// The private marker itself, for windows without the browser's name (web apps).
const PRIVATE_MARKERS: [&str; 3] = ["incognito", "inprivate", "متخفي"];

/// Whether `w`'s title is not enough to tell if it is private, so its
/// accessibility names must be checked too, before anything is captured.
pub fn needs_accessible_name(w: &WindowInfo) -> bool {
    CHROMIUM_BROWSERS.contains(&w.process_name.to_ascii_lowercase().as_str())
}

/// Whether a Chromium browser's accessibility name marks a private window:
/// `Page - Google Chrome (Incognito)`.
///
/// The marker follows the browser's language, so any words in brackets straight
/// after the browser's name count (`(Incognito)`, `(anonym)`, `(التصفح المتخفي)`; a
/// guest window's too). A profile name comes after a dash instead
/// (`Page - Google Chrome - Work (new)`) and does not.
pub fn private_accessible_name(name: &str) -> bool {
    // Arabic windows wrap parts of the name in invisible direction marks and may
    // carry short vowels; neither may hide the marker.
    let clean: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !detect::is_mark(*c))
        .collect();
    let clean = clean.trim();
    let Some(body) = clean.strip_suffix([')', '）']) else {
        return false;
    };
    let Some(open) = body.rfind(['(', '（']) else {
        return false;
    };
    let before = body[..open].trim_end();
    let marker = &body[open..];
    if PRIVATE_MARKERS.iter().any(|m| marker.contains(m)) {
        return true;
    }
    let before = CHANNELS
        .iter()
        .find_map(|c| before.strip_suffix(c))
        .unwrap_or(before)
        .trim_end();
    BROWSER_NAMES.iter().any(|b| before.ends_with(b))
}

/// Why a window must not be read, or `None` if it may be.
pub fn blocked_window(w: &WindowInfo) -> Option<&'static str> {
    let process = w.process_name.to_ascii_lowercase();
    if PRIVATE_APPS.contains(&process.as_str()) {
        return Some("private_app");
    }
    let title = w.title.to_lowercase();
    if PRIVATE_TITLES.iter().any(|t| title.contains(t)) {
        return Some("private_browsing");
    }
    None
}

/// What the gate hid in one snapshot. Never holds the hidden text itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Number of strings or fields changed.
    pub hidden: usize,
    pub kinds: BTreeSet<Kind>,
    /// Rectangles painted over in the image (screen pixels).
    pub painted: Vec<Rect>,
}

impl Report {
    /// Hides the secrets in `s`. Returns their kinds, with those of secrets that were
    /// already hidden when the text was shortened.
    fn scrub(&mut self, s: &mut String) -> Vec<Kind> {
        let mut kinds: Vec<Kind> = detect::tokens(s).iter().map(|t| t.kind).collect();
        let (clean, found) = detect::scrub(s);
        if !found.is_empty() {
            *s = clean;
            kinds.extend(found);
        }
        if !kinds.is_empty() {
            self.hidden += 1;
            self.kinds.extend(&kinds);
        }
        kinds
    }

    fn scrub_opt(&mut self, s: &mut Option<String>) -> Vec<Kind> {
        s.as_mut().map(|v| self.scrub(v)).unwrap_or_default()
    }
}

/// Controls a person types into.
fn is_input(control_type: &str) -> bool {
    matches!(control_type, "Edit" | "ComboBox" | "Spinner")
}

/// Controls that show their name as text on screen, and little else.
fn shows_its_name(control_type: &str) -> bool {
    matches!(control_type, "Text" | "ListItem" | "DataItem" | "Hyperlink")
}

/// A field whose value must not leave the machine, by its label.
fn secret_field(c: &Candidate) -> bool {
    is_input(&c.control_type)
        && (detect::sensitive_label(&c.name)
            || c.nearby_text.iter().any(|t| detect::sensitive_label(t)))
}

/// `file:///C:/Users/<name>/budget.ods - LibreOffice` as `budget.ods - LibreOffice`, and
/// the same for `file://server/...`: folders often hold the person's name, and nobody can
/// see them. Every name the OS gives goes through this as it is read, before anything
/// shortens it.
pub fn without_folders(mut text: String) -> String {
    const START: &str = "file://";
    if let Some(from) = text.find(START)
        && let Some(slash) = text.rfind('/')
    {
        text.replace_range(from..=slash, "");
    }
    text
}

/// Hides secrets in a snapshot, in its text and its image. Call before the
/// snapshot goes anywhere; `see::read_window` does.
pub fn scrub_snapshot(snap: &mut Snapshot) -> Report {
    let mut report = Report::default();
    let window_rect = snap.window.as_ref().map(|w| w.rect).unwrap_or_default();
    let view = snap.view();
    let small = |r: &Rect| (r.area() as f64) < window_rect.area() as f64 * 0.05;

    if let Some(w) = snap.window.as_mut() {
        report.scrub(&mut w.title);
    }

    // Accessibility nodes: drop values of secret-labelled inputs, scrub all text.
    // Candidates hold only the start of a long text, so where a secret is, is noted here.
    let mut held_fields = Vec::new();
    let mut held_names = Vec::new();
    for n in &mut snap.nodes {
        if is_input(&n.control_type)
            && n.value.is_some()
            && (detect::sensitive_label(&n.name) || detect::sensitive_label(&n.help_text))
        {
            n.value = None;
            report.hidden += 1;
        }
        let mut kinds = report.scrub(&mut n.name);
        report.scrub(&mut n.help_text);
        let in_value = report.scrub_opt(&mut n.value);
        let rect = n.rect.intersection(&view);
        if n.offscreen || rect.is_empty() || !small(&rect) {
            continue;
        }
        if is_input(&n.control_type) {
            if !kinds.is_empty() || !in_value.is_empty() {
                held_fields.push(rect);
            }
        } else if shows_its_name(&n.control_type) {
            // Email addresses are all over a mail list; without OCR their pixels stay.
            kinds.retain(|k| *k != Kind::Email);
            if !kinds.is_empty() {
                held_names.push((rect, kinds));
            }
        }
    }

    // Fields to empty and paint over whole.
    let mut field_rects = Vec::new();
    for c in &mut snap.candidates {
        if c.masked {
            continue; // password field, already handled by `see`
        }
        let value_secret = c
            .value
            .as_deref()
            .is_some_and(|v| !detect::find(v).is_empty() || !detect::tokens(v).is_empty())
            || is_input(&c.control_type) && held_fields.contains(&c.rect);
        let labelled = secret_field(c);
        if labelled || (value_secret && (is_input(&c.control_type) || small(&c.rect))) {
            if labelled {
                report.kinds.insert(Kind::Password);
            }
            c.masked = true;
            c.value = None;
            c.ocr_text = None;
            report.hidden += 1;
            field_rects.push(c.rect);
        }
    }

    // On-screen text inside those fields goes, along with anything built from it.
    let inside = |r: &Rect| field_rects.iter().any(|m| r.fraction_inside(m) > 0.3);
    let mut dropped: BTreeSet<String> = BTreeSet::new();
    snap.ocr_lines.retain(|l| {
        let drop = inside(&l.rect);
        if drop {
            dropped.insert(l.text.clone());
        }
        !drop
    });
    snap.candidates
        .retain(|c| !(c.source == Source::Ocr && !c.masked && inside(&c.rect)));

    // Secret-looking text in every remaining string.
    for c in &mut snap.candidates {
        let before = c.nearby_text.len();
        c.nearby_text.retain(|t| !dropped.contains(t));
        let mut changed = c.nearby_text.len() != before;
        changed |= !report.scrub(&mut c.name).is_empty();
        for t in &mut c.nearby_text {
            changed |= !report.scrub(t).is_empty();
        }
        for t in &mut c.containers {
            changed |= !report.scrub(t).is_empty();
        }
        changed |= !report.scrub_opt(&mut c.ocr_text).is_empty();
        changed |= !report.scrub_opt(&mut c.value).is_empty();
        if changed {
            c.masked = true;
            if c.source == Source::Uia && is_input(&c.control_type) {
                field_rects.push(c.rect);
            }
        }
    }

    // OCR lines: replace the words that hold a secret, and paint them over.
    let mut word_rects = Vec::new();
    for line in &mut snap.ocr_lines {
        let found = detect::find(&line.text);
        if found.is_empty() {
            continue;
        }
        let mut cursor = 0;
        let mut mapped = true;
        for w in &mut line.words {
            let Some(pos) = line.text[cursor..].find(w.text.as_str()) else {
                mapped = false;
                break;
            };
            let (s, e) = (cursor + pos, cursor + pos + w.text.len());
            cursor = e;
            if let Some(f) = found.iter().find(|f| f.start < e && s < f.end) {
                w.text = f.kind.token();
                word_rects.push((w.rect, f.kind));
            }
        }
        if !mapped {
            // Could not line words up with the text: hide the whole line.
            word_rects.extend(found.iter().map(|f| (line.rect, f.kind)));
            for w in &mut line.words {
                w.text = detect::scrub(&w.text).0;
            }
        }
        report.scrub(&mut line.text);
    }

    // A secret in the name of a small control that OCR did not read: paint the control.
    held_names.retain(|(r, kinds)| {
        !kinds.iter().all(|k| {
            word_rects
                .iter()
                .any(|(w, kind)| kind == k && w.fraction_inside(r) > 0.5)
        })
    });

    report.painted = field_rects;
    report.painted.extend(word_rects.iter().map(|(r, _)| *r));
    report.painted.extend(held_names.iter().map(|(r, _)| *r));
    if let Some(img) = snap.image.as_mut() {
        image::mask(img, (view.left, view.top), &report.painted);
    }

    // Keep mark numbers 1..n in reading order after any removal.
    for (i, c) in snap.candidates.iter_mut().enumerate() {
        c.id = i as u32 + 1;
    }
    if report.hidden > 0 {
        snap.warnings
            .push(format!("privacy_hidden: {}", report.hidden));
    }
    report
}

#[cfg(test)]
mod tests;
