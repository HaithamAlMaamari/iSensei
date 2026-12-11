//! OCR post-processing that does not depend on the OS: build lines in reading
//! order, map boxes back from an upscaled image, and merge the English and
//! Arabic recognisers' results into one set of lines.
//!
//! Windows OCR reads one language per engine. An English engine turns Arabic
//! into Latin noise, so we run both and keep, for each spot on screen, the
//! reading from the engine that matches the script found there.

use super::text;
use super::types::{OcrLine, OcrWord, Rect};

/// A line as the platform recogniser returns it: words in any order, boxes in
/// the pixels of the image given to the recogniser.
#[derive(Debug, Clone, PartialEq)]
pub struct RawLine {
    pub words: Vec<OcrWord>,
}

/// Turns raw recogniser lines into [`OcrLine`]s in screen pixels.
///
/// `scale` is how much the image was enlarged before OCR; `origin` is the
/// window's top-left corner on screen.
pub fn finish_lines(
    raw: Vec<RawLine>,
    scale: f64,
    origin: (i32, i32),
    engine: &str,
) -> Vec<OcrLine> {
    let mut out = Vec::new();
    for line in raw {
        let words: Vec<OcrWord> = line
            .words
            .into_iter()
            .filter(|w| !w.text.trim().is_empty())
            .map(|w| OcrWord {
                text: w.text.trim().to_owned(),
                rect: unscale(&w.rect, scale, origin),
            })
            .filter(|w| !w.rect.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        let (words, rtl) =
            text::reading_order(words, engine.to_ascii_lowercase().starts_with("ar"));
        let text = words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        out.push(OcrLine {
            rect: text::bounds(&words),
            text,
            words,
            engine: engine.to_owned(),
            rtl,
        });
    }
    out
}

fn unscale(r: &Rect, scale: f64, origin: (i32, i32)) -> Rect {
    let s = if scale > 0.0 { scale } else { 1.0 };
    let f = |v: i32| (f64::from(v) / s).round() as i32;
    Rect::new(
        f(r.left) + origin.0,
        f(r.top) + origin.1,
        f(r.right) + origin.0,
        f(r.bottom) + origin.1,
    )
}

/// Merges lines from several engines. For overlapping lines, an Arabic reading
/// wins when it really contains Arabic; otherwise the non-Arabic engine's reading
/// wins. Lines only one engine saw are kept.
pub fn merge(per_engine: Vec<Vec<OcrLine>>) -> Vec<OcrLine> {
    let mut all: Vec<OcrLine> = per_engine.into_iter().flatten().collect();
    // Prefer lines with more confident content first so they claim their spot:
    // Arabic engine lines that hold Arabic, then other engines' non-Arabic lines.
    all.sort_by(|a, b| {
        rank(b)
            .partial_cmp(&rank(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut kept: Vec<OcrLine> = Vec::new();
    for line in all {
        let clash = kept.iter().any(|k| overlaps(k, &line));
        if !clash {
            kept.push(line);
        }
    }
    kept.sort_by_key(|l| (l.rect.top, l.rect.left));
    kept
}

fn is_arabic_engine(line: &OcrLine) -> bool {
    line.engine.to_ascii_lowercase().starts_with("ar")
}

/// Higher ranks claim a spot first.
fn rank(line: &OcrLine) -> f64 {
    let share = text::arabic_share(&line.text);
    let letters = line.text.chars().filter(|c| c.is_alphanumeric()).count() as f64;
    let base = match (is_arabic_engine(line), share >= 0.3) {
        (true, true) => 3.0,   // Arabic engine read Arabic: trust it there
        (false, false) => 2.0, // Latin engine read Latin
        (true, false) => 1.0,  // Arabic engine on Latin text: fallback
        (false, true) => 0.0,  // should not happen
    };
    base + letters.min(200.0) / 1000.0
}

fn overlaps(a: &OcrLine, b: &OcrLine) -> bool {
    a.rect.iou(&b.rect) >= 0.3
        || a.rect.fraction_inside(&b.rect) >= 0.6
        || b.rect.fraction_inside(&a.rect) >= 0.6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, rect: Rect, engine: &str) -> OcrLine {
        OcrLine {
            text: text.into(),
            rect,
            words: vec![OcrWord {
                text: text.into(),
                rect,
            }],
            engine: engine.into(),
            rtl: text::direction(text) == Some(text::Dir::Rtl),
        }
    }

    #[test]
    fn finish_lines_unscales_and_orders() {
        let raw = vec![RawLine {
            words: vec![
                OcrWord {
                    text: "الملف".into(),
                    rect: Rect::from_xywh(0, 0, 80, 24),
                },
                OcrWord {
                    text: "حفظ".into(),
                    rect: Rect::from_xywh(100, 0, 60, 24),
                },
                OcrWord {
                    text: "  ".into(),
                    rect: Rect::from_xywh(200, 0, 10, 24),
                },
            ],
        }];
        let lines = finish_lines(raw, 2.0, (1000, 500), "ar-SA");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "حفظ الملف");
        assert!(lines[0].rtl);
        assert_eq!(lines[0].rect, Rect::new(1000, 500, 1080, 512));
    }

    #[test]
    fn arabic_engine_wins_on_arabic_text() {
        let r = Rect::from_xywh(10, 10, 100, 20);
        let merged = merge(vec![
            vec![line("cJI AiJb", r, "en-US")],
            vec![line("حفظ الملف", Rect::from_xywh(12, 10, 96, 20), "ar-SA")],
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "حفظ الملف");
    }

    #[test]
    fn english_engine_wins_on_latin_text() {
        let r = Rect::from_xywh(10, 10, 100, 20);
        let merged = merge(vec![
            vec![line("Format Cells", r, "en-US")],
            vec![line("Format CeIls", r, "ar-SA")],
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "Format Cells");
        assert_eq!(merged[0].engine, "en-US");
    }

    #[test]
    fn keeps_lines_only_one_engine_saw_in_screen_order() {
        let merged = merge(vec![
            vec![line("Sheet", Rect::from_xywh(0, 100, 50, 20), "en-US")],
            vec![line("ورقة", Rect::from_xywh(0, 10, 50, 20), "ar-SA")],
        ]);
        let texts: Vec<_> = merged.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["ورقة", "Sheet"]);
    }
}
