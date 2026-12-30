//! Text helpers: script detection, Arabic-aware normalisation and right-to-left
//! reading order for OCR words.
//!
//! Windows OCR returns the words of a line in left-to-right screen order, also
//! for Arabic, so an Arabic line comes back with its words reversed. We rebuild
//! reading order from the word boxes ourselves (the word-level part of the
//! Unicode bidi algorithm): right to left for an Arabic line, with runs of
//! Latin words and numbers kept left to right inside it.
//!
//! `words` and the generic-word idea are ported from OpenClicky
//! (`AccessibleElementLocator.Words`, `ScreenTextLocator.GenericWords`),
//! Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors, MIT.

use super::types::{OcrWord, Rect};
use crate::privacy::detect;

/// Reading direction of a piece of text, from its strong characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Ltr,
    Rtl,
}

/// Arabic, Hebrew and the other right-to-left letter blocks.
pub fn is_rtl_char(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x05FF   // Hebrew
        | 0x0600..=0x065F // Arabic letters and marks (digits 0660-0669 are numbers)
        | 0x066A..=0x06EF
        | 0x06FA..=0x06FF
        | 0x0700..=0x08FF // Syriac, Thaana, Arabic Supplement, Arabic Extended
        | 0xFB1D..=0xFDFF // Hebrew and Arabic presentation forms A
        | 0xFE70..=0xFEFF // Arabic presentation forms B
    )
}

pub fn is_arabic_letter(c: char) -> bool {
    matches!(c as u32,
        0x0620..=0x064A | 0x066E..=0x06D3 | 0x06D5 | 0x06FA..=0x06FF
        | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

fn is_ltr_strong(c: char) -> bool {
    c.is_alphabetic() && !is_rtl_char(c)
}

/// Base direction from the first-strong majority: more right-to-left letters than
/// left-to-right ones means RTL. `None` when there are no letters at all.
pub fn direction(text: &str) -> Option<Dir> {
    let (mut rtl, mut ltr) = (0usize, 0usize);
    for c in text.chars() {
        if is_rtl_char(c) && c.is_alphabetic() {
            rtl += 1;
        } else if is_ltr_strong(c) {
            ltr += 1;
        }
    }
    match (rtl, ltr) {
        (0, 0) => None,
        (r, l) if r > l => Some(Dir::Rtl),
        _ => Some(Dir::Ltr),
    }
}

/// `ar` when the text is mostly Arabic letters, `latin` when mostly Latin, else `other`.
pub fn script(text: &str) -> &'static str {
    let (mut ar, mut latin, mut other) = (0usize, 0usize, 0usize);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if is_arabic_letter(c) {
            ar += 1;
        } else if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) {
            latin += 1;
        } else {
            other += 1;
        }
    }
    if ar == 0 && latin == 0 && other == 0 {
        "other"
    } else if ar >= latin && ar >= other {
        "ar"
    } else if latin >= other {
        "latin"
    } else {
        "other"
    }
}

/// Share of letters that are Arabic (0..=1).
pub fn arabic_share(text: &str) -> f64 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    letters.iter().filter(|c| is_arabic_letter(**c)).count() as f64 / letters.len() as f64
}

/// Folds text for matching: lower case; Arabic diacritics and tatweel removed;
/// alef forms unified. "أَفتح" and "افتح" compare equal.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            // Tashkeel, superscript alef, tatweel: dropped.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ى' => out.push('ي'),
            _ => out.push(c),
        }
    }
    out
}

/// Words of `text`, folded, split on anything that is not a letter or digit.
pub fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Words joined by single spaces, for equality checks.
pub fn normalize(text: &str) -> String {
    words(text).join(" ")
}

/// Text collapsed to one line, trimmed and cut to `max` characters with an ellipsis.
///
/// Secrets are hidden before the cut: half a card number or key no longer looks like
/// one, so the privacy gate would let it through. A `[hidden ...]` at the cut stays whole.
pub fn clean(text: &str, max: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        return one_line;
    }
    let safe = detect::scrub(&one_line).0;
    if safe.chars().count() <= max {
        return safe;
    }
    let cut = safe.char_indices().nth(max.saturating_sub(1));
    let cut = cut.map_or(safe.len(), |(i, _)| i);
    let end = detect::tokens(&safe)
        .into_iter()
        .find(|t| t.start < cut && cut < t.end)
        .map_or(cut, |t| t.end);
    if end == safe.len() {
        return safe;
    }
    format!("{}…", safe[..end].trim_end())
}

/// Folds the shapes OCR mixes up ("rn" read for "m", "0" for "o", "1" or "|"
/// for "l") so a misread still matches its control's real name.
pub fn fold_ocr(text: &str) -> String {
    normalize(text)
        .replace("rn", "m")
        .replace("vv", "w")
        .replace("cl", "d")
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | 'i' | '|' | '!' => 'l',
            '5' => 's',
            c => c,
        })
        .collect()
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Whether OCR text is (a misread of) the same words as `name`: equal after
/// folding OCR look-alikes, one containing the other, or at most one edit per
/// five letters apart.
pub fn similar(ocr: &str, name: &str) -> bool {
    let (a, b) = (fold_ocr(ocr), fold_ocr(name));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if short.chars().count() >= 3 && long.contains(short.as_str()) {
        return true;
    }
    let (ac, bc): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = ac.len().max(bc.len());
    longest >= 4 && edit_distance(&ac, &bc) * 5 <= longest
}

/// A spreadsheet cell or range reference such as `A1`, `AB12` or `A1:C5`.
/// Calc's Name Box reports its current reference as its name.
pub fn is_cell_reference(text: &str) -> bool {
    let t = text.trim();
    let one = |p: &str| {
        let p = p.trim_start_matches('$');
        let letters = p.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        let rest = p[letters..].trim_start_matches('$');
        (1..=3).contains(&letters)
            && !rest.is_empty()
            && rest.len() <= 7
            && rest.chars().all(|c| c.is_ascii_digit())
    };
    match t.split_once(':') {
        Some((a, b)) => one(a) && one(b),
        None => one(t),
    }
}

/// Only digits (and separators): row numbers, page numbers, counters.
pub fn is_number_only(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '-'))
}

/// Words that describe a control rather than name it.
pub const GENERIC_WORDS: &[&str] = &[
    "button", "btn", "menu", "icon", "link", "tab", "field", "box", "option", "item", "toggle",
    "checkbox", "dropdown", "bar", "panel", "window", "dialog", "input", "label", "text", "list",
    "row", "section", "control",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordClass {
    Rtl,
    Ltr,
    Number,
    Neutral,
}

fn classify(word: &str) -> WordClass {
    match direction(word) {
        Some(Dir::Rtl) => WordClass::Rtl,
        Some(Dir::Ltr) => WordClass::Ltr,
        None if word.chars().any(|c| c.is_numeric()) => WordClass::Number,
        None => WordClass::Neutral,
    }
}

/// Puts one OCR line's words in reading order. Returns the words and whether the
/// line reads right to left. Input order does not matter; boxes decide.
///
/// A line reads right to left when most of its letters are Arabic, or, with
/// `arabic_context` (the Arabic recogniser read it), when it holds any Arabic at
/// all: "افتح Microsoft Word" has more Latin letters but is an Arabic sentence.
pub fn reading_order(mut words: Vec<OcrWord>, arabic_context: bool) -> (Vec<OcrWord>, bool) {
    words.sort_by_key(|w| (w.rect.left, w.rect.top));
    let joined: String = words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let rtl = direction(&joined) == Some(Dir::Rtl)
        || (arabic_context && joined.chars().any(|c| is_rtl_char(c) && c.is_alphabetic()));
    if !rtl {
        return (words, false);
    }
    // Right to left: rightmost word first...
    words.reverse();
    // ...but runs of Latin words and numbers still read left to right. A neutral word
    // (punctuation) joins a run only when both neighbours are Latin or numbers.
    let classes: Vec<WordClass> = words.iter().map(|w| classify(&w.text)).collect();
    let is_ltrish = |i: usize| matches!(classes[i], WordClass::Ltr | WordClass::Number);
    let in_run = |i: usize| -> bool {
        if is_ltrish(i) {
            return true;
        }
        classes[i] == WordClass::Neutral
            && i > 0
            && i + 1 < classes.len()
            && is_ltrish(i - 1)
            && is_ltrish(i + 1)
    };
    let mut i = 0;
    while i < words.len() {
        if in_run(i) {
            let start = i;
            while i < words.len() && in_run(i) {
                i += 1;
            }
            words[start..i].reverse();
        } else {
            i += 1;
        }
    }
    (words, true)
}

/// Bounding box of all words.
pub fn bounds(words: &[OcrWord]) -> Rect {
    words
        .iter()
        .fold(Rect::default(), |acc, w| acc.union(&w.rect))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, left: i32) -> OcrWord {
        OcrWord {
            text: text.into(),
            rect: Rect::from_xywh(left, 0, 40, 12),
        }
    }

    fn texts(words: &[OcrWord]) -> String {
        words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn detects_direction_and_script() {
        assert_eq!(direction("حفظ الملف"), Some(Dir::Rtl));
        assert_eq!(direction("Save as"), Some(Dir::Ltr));
        assert_eq!(direction("123 ٤٥"), None);
        assert_eq!(script("حفظ PDF"), "ar");
        assert_eq!(script("Format Cells"), "latin");
        assert_eq!(script("—"), "other");
        assert!(arabic_share("تصدير إلى PDF") > 0.5);
    }

    #[test]
    fn english_line_keeps_screen_order() {
        let (words, rtl) = reading_order(vec![w("As", 50), w("Save", 0)], true);
        assert!(!rtl);
        assert_eq!(texts(&words), "Save As");
    }

    #[test]
    fn arabic_line_reads_right_to_left() {
        // On screen, left to right: "الملف" then "حفظ". Read: "حفظ الملف".
        let (words, rtl) = reading_order(vec![w("الملف", 0), w("حفظ", 50)], false);
        assert!(rtl);
        assert_eq!(texts(&words), "حفظ الملف");
    }

    #[test]
    fn latin_run_inside_arabic_stays_left_to_right() {
        // Screen: "Microsoft Word افتح". Read: "افتح Microsoft Word".
        let (words, _) =
            reading_order(vec![w("Microsoft", 0), w("Word", 50), w("افتح", 100)], true);
        assert_eq!(texts(&words), "افتح Microsoft Word");
        // Without the Arabic recogniser's hint, a mostly-Latin line stays left to right.
        let (_, rtl) = reading_order(
            vec![w("Microsoft", 0), w("Word", 50), w("افتح", 100)],
            false,
        );
        assert!(!rtl);
        // Screen: "PDF إلى تصدير". Read: "تصدير إلى PDF".
        let (words, _) = reading_order(vec![w("PDF", 0), w("إلى", 50), w("تصدير", 100)], false);
        assert_eq!(texts(&words), "تصدير إلى PDF");
    }

    #[test]
    fn numbers_and_punctuation_in_arabic_line() {
        // Screen: "2026 - 12 التاريخ". Read: "التاريخ 2026 - 12" (number run kept LTR).
        let (words, _) = reading_order(
            vec![w("2026", 0), w("-", 50), w("12", 100), w("التاريخ", 150)],
            false,
        );
        assert_eq!(texts(&words), "التاريخ 2026 - 12");
        // A neutral between two Arabic words stays where it is.
        let (words, _) = reading_order(vec![w("ب", 0), w(":", 50), w("أ", 100)], false);
        assert_eq!(texts(&words), "أ : ب");
    }

    #[test]
    fn folds_arabic_for_matching() {
        assert_eq!(fold("أَفتَح"), "افتح");
        assert_eq!(fold("إدراج"), "ادراج");
        assert_eq!(fold("مـلـف"), "ملف");
        assert_eq!(normalize("  Save  As… "), "save as");
        assert_eq!(words("حفظ باسم..."), vec!["حفظ", "باسم"]);
    }

    #[test]
    fn similar_catches_ocr_misreads() {
        assert!(similar("Surn", "Sum"));
        assert!(similar("Fi1e", "File"));
        assert!(similar("Sheet", "Sheet"));
        assert!(similar("Untitled 1 - LibreOffice Calc", "LibreOffice Calc"));
        assert!(similar("Forrnat", "Format"));
        assert!(!similar("Sum", "Sort"));
        assert!(!similar("Bold", "Italic"));
        assert!(!similar("", "x"));
    }

    #[test]
    fn cell_references_and_numbers() {
        assert!(is_cell_reference("A1"));
        assert!(is_cell_reference("$AB$12"));
        assert!(is_cell_reference("A1:C5"));
        assert!(!is_cell_reference("Bold"));
        assert!(!is_cell_reference("ABCD1"));
        assert!(!is_cell_reference("12"));
        assert!(is_number_only("12"));
        assert!(is_number_only("1,024"));
        assert!(!is_number_only("Page 1"));
        assert!(!is_number_only("-"));
    }

    #[test]
    fn clean_cuts_long_text() {
        assert_eq!(clean("a\n b", 10), "a b");
        assert_eq!(clean("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn a_secret_at_the_cut_is_hidden_whole() {
        let card = "Card for the order 4111 1111 1111 1111 thanks";
        for max in 21..42 {
            assert_eq!(
                clean(card, max),
                "Card for the order [hidden card number]…",
                "{max}"
            );
        }
        assert_eq!(
            clean(card, 45),
            card,
            "short enough: the privacy gate reads it"
        );
        // Hidden before, and nothing after it: no dots.
        assert_eq!(
            clean("Pay with [hidden email]", 12),
            "Pay with [hidden email]"
        );
        // A secret past the cut does not show.
        assert_eq!(clean(card, 10), "Card for…");
    }
}
