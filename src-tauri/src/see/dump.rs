//! Debug dump: a JSON record of one snapshot and an SVG drawing of its boxes,
//! for checking candidates by eye on public demo apps.
//!
//! The dump never contains the screenshot unless the caller passes one in
//! explicitly (see `examples/see_dump.rs`, which only allows that for public
//! demo apps). The product never writes dumps.

use serde::Serialize;

use super::types::{Candidate, OcrLine, Rect, Snapshot, Source, Status, Timings, WindowInfo};

pub const SCHEMA: &str = "isensei.see.dump/1";

/// What the dump JSON holds.
#[derive(Debug, Clone, Serialize)]
pub struct DebugDump {
    pub schema: &'static str,
    pub platform: &'static str,
    pub status: Status,
    pub window: Option<WindowInfo>,
    /// Open menus drawn into the image.
    pub menus: Vec<Rect>,
    pub image_size: Option<(u32, u32)>,
    pub ocr_languages: Vec<String>,
    pub warnings: Vec<String>,
    pub timings_ms: Timings,
    pub counts: Counts,
    pub candidates: Vec<Candidate>,
    /// Raw OCR lines, for checking right-to-left order.
    pub ocr_lines: Vec<OcrLine>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Counts {
    pub accessibility_nodes: usize,
    pub ocr_lines: usize,
    pub candidates: usize,
    pub from_accessibility: usize,
    pub from_ocr: usize,
    pub masked: usize,
}

impl DebugDump {
    pub fn from_snapshot(s: &Snapshot) -> Self {
        Self {
            schema: SCHEMA,
            platform: s.platform,
            status: s.status,
            window: s.window.clone(),
            menus: s.menus.clone(),
            image_size: s.image.as_ref().map(|i| (i.width, i.height)),
            ocr_languages: s.ocr_languages.clone(),
            warnings: s.warnings.clone(),
            timings_ms: s.timings.clone(),
            counts: Counts {
                accessibility_nodes: s.nodes.len(),
                ocr_lines: s.ocr_lines.len(),
                candidates: s.candidates.len(),
                from_accessibility: s
                    .candidates
                    .iter()
                    .filter(|c| c.source == Source::Uia)
                    .count(),
                from_ocr: s
                    .candidates
                    .iter()
                    .filter(|c| c.source == Source::Ocr)
                    .count(),
                masked: s.candidates.iter().filter(|c| c.masked).count(),
            },
            candidates: s.candidates.clone(),
            ocr_lines: s.ocr_lines.clone(),
        }
    }
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Draws numbered candidate boxes over the window, in window-relative pixels.
/// `background_png` is an optional `data:` URI of the screenshot (opt-in only).
pub fn svg(window: &Rect, candidates: &[Candidate], background_png: Option<&str>) -> String {
    let (w, h) = (window.width(), window.height());
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"Segoe UI, Arial, sans-serif\">\n"
    );
    match background_png {
        Some(uri) => s.push_str(&format!(
            "<image href=\"{}\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\"/>\n",
            esc(uri)
        )),
        None => s.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"#f4f4f4\"/>\n"
        )),
    }
    for c in candidates {
        let r = c.rect.relative_to(window);
        let colour = if c.masked {
            "#d32f2f"
        } else if c.source == Source::Ocr {
            "#ef6c00"
        } else if c.actionable {
            "#1565c0"
        } else {
            "#2e7d32"
        };
        let title = format!(
            "#{} {} [{}] {}",
            c.id,
            c.control_type,
            match c.source {
                Source::Uia => "uia",
                Source::Ocr => "ocr",
            },
            c.name
        );
        s.push_str(&format!(
            "<g><title>{}</title><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"2\"/>",
            esc(&title),
            r.left,
            r.top,
            r.width(),
            r.height()
        ));
        let label = c.id.to_string();
        let lw = 8 * label.len() as i32 + 6;
        s.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{lw}\" height=\"14\" fill=\"{colour}\"/><text x=\"{}\" y=\"{}\" font-size=\"12\" fill=\"#fff\">{}</text>",
            r.left,
            r.top,
            r.left + 3,
            r.top + 11,
            label
        ));
        if background_png.is_none() && !c.name.is_empty() {
            // Without the screenshot, write the name inside the box.
            s.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"11\" fill=\"#222\" direction=\"{}\">{}</text>",
                r.left + lw + 2,
                r.top + 11,
                if c.script == "ar" { "rtl" } else { "ltr" },
                esc(&super::text::clean(&c.name, 40))
            ));
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: u32, name: &str, source: Source, masked: bool) -> Candidate {
        Candidate {
            id,
            source,
            control_type: "Button".into(),
            name: name.into(),
            nearby_text: vec![],
            containers: vec![],
            ocr_text: None,
            value: None,
            choose_only: false,
            automation_id: String::new(),
            rect: Rect::from_xywh(110, 220, 50, 20),
            enabled: true,
            actionable: true,
            masked,
            script: super::super::text::script(name).into(),
        }
    }

    #[test]
    fn svg_escapes_and_uses_window_coordinates() {
        let win = Rect::from_xywh(100, 200, 400, 300);
        let out = svg(
            &win,
            &[
                cand(1, "Save & <Close>", Source::Uia, false),
                cand(2, "حفظ", Source::Ocr, false),
                cand(3, "Password", Source::Uia, true),
            ],
            None,
        );
        assert!(out.starts_with("<svg"));
        assert!(out.contains("Save &amp; &lt;Close&gt;"));
        assert!(!out.contains("<Close>"));
        assert!(out.contains("x=\"10\" y=\"20\" width=\"50\""));
        assert!(out.contains("direction=\"rtl\">حفظ"));
        assert!(out.contains("#d32f2f"));
        assert!(!out.contains("<image"));
    }

    #[test]
    fn dump_counts_sources() {
        let snap = Snapshot {
            platform: "test",
            status: Status::Ok,
            window: None,
            menus: vec![],
            image: None,
            nodes: vec![],
            ocr_lines: vec![],
            candidates: vec![
                cand(1, "A", Source::Uia, false),
                cand(2, "B", Source::Ocr, false),
                cand(3, "C", Source::Uia, true),
            ],
            warnings: vec![],
            ocr_languages: vec!["en-US".into()],
            timings: Timings::default(),
        };
        let d = DebugDump::from_snapshot(&snap);
        assert_eq!(d.counts.from_accessibility, 2);
        assert_eq!(d.counts.from_ocr, 1);
        assert_eq!(d.counts.masked, 1);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"schema\":\"isensei.see.dump/1\""));
        assert!(json.contains("\"status\":\"ok\""));
    }
}
