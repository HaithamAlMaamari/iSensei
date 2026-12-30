//! Find secrets in text: card numbers, bank accounts (IBAN), ID numbers,
//! email addresses, API keys and tokens, and values written after "password:".
//!
//! Plain scanners, no regex. The sidecar has a line-for-line Python port
//! (`isensei_sidecar/privacy.py`); both run the shared cases in `vectors.json`,
//! so they must agree exactly.
//!
//! Numbers are checked, not just shaped: cards pass Luhn, IBANs pass mod-97.
//! That keeps ordinary spreadsheet numbers visible.

use serde::Serialize;

/// What kind of secret was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Card,
    Iban,
    IdNumber,
    Email,
    Key,
    Password,
}

impl Kind {
    const ALL: [Kind; 6] = [
        Kind::Card,
        Kind::Iban,
        Kind::IdNumber,
        Kind::Email,
        Kind::Key,
        Kind::Password,
    ];

    /// The words put in place of the secret, e.g. `[hidden card number]`.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Card => "card number",
            Kind::Iban => "bank account",
            Kind::IdNumber => "ID number",
            Kind::Email => "email",
            Kind::Key => "secret key",
            Kind::Password => "password",
        }
    }

    pub fn token(self) -> String {
        format!("[hidden {}]", self.label())
    }
}

/// One secret: byte range in the text and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// Value of a decimal digit in Western, Arabic-Indic or Eastern Arabic-Indic form.
fn digit(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        '\u{0660}'..='\u{0669}' => Some((c as u32 - 0x0660) as u8),
        '\u{06F0}'..='\u{06F9}' => Some((c as u32 - 0x06F0) as u8),
        _ => None,
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn luhn(digits: &[u8]) -> bool {
    let mut sum = 0u32;
    for (i, d) in digits.iter().rev().enumerate() {
        let mut v = u32::from(*d);
        if i % 2 == 1 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    sum.is_multiple_of(10)
}

struct Group {
    start: usize,
    end: usize,
    digits: Vec<u8>,
    /// Separator before this group (`None` for the first).
    sep: Option<char>,
}

const DIGIT_SEPS: [char; 4] = [' ', '-', '\u{00A0}', '\u{202F}'];

/// Runs of digit groups joined by single spaces or dashes, bounded by non-word chars.
fn digit_runs(chars: &[(usize, char)], text_len: usize) -> Vec<Vec<Group>> {
    let byte_at = |i: usize| chars.get(i).map_or(text_len, |c| c.0);
    let mut runs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let prev_word = i > 0 && is_word_char(chars[i - 1].1);
        if digit(chars[i].1).is_none() || prev_word {
            i += 1;
            continue;
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut sep = None;
        loop {
            let start = i;
            let mut digits = Vec::new();
            while i < chars.len() {
                match digit(chars[i].1) {
                    Some(d) => digits.push(d),
                    None => break,
                }
                i += 1;
            }
            groups.push(Group {
                start: byte_at(start),
                end: byte_at(i),
                digits,
                sep,
            });
            if i + 1 < chars.len()
                && DIGIT_SEPS.contains(&chars[i].1)
                && digit(chars[i + 1].1).is_some()
            {
                sep = Some(chars[i].1);
                i += 1;
                continue;
            }
            break;
        }
        // A run glued to letters (e.g. part of a code like "AB1234...X") is not a number.
        let next_word = i < chars.len() && is_word_char(chars[i].1);
        if !next_word {
            runs.push(groups);
        }
        // Skip the rest of a word-glued token.
        while i < chars.len() && is_word_char(chars[i].1) {
            i += 1;
        }
    }
    runs
}

const CARD_LAYOUTS: [&[usize]; 4] = [&[4, 4, 4, 4], &[4, 4, 4, 4, 3], &[4, 6, 5], &[4, 6, 4]];

fn number_kind(groups: &[Group]) -> Option<Kind> {
    let sizes: Vec<usize> = groups.iter().map(|g| g.digits.len()).collect();
    let all: Vec<u8> = groups
        .iter()
        .flat_map(|g| g.digits.iter().copied())
        .collect();
    let first = &groups[0].digits;
    // Emirates ID: 784-YYYY-NNNNNNN-N, or 15 digits starting 784.
    if first.as_slice() == [7, 8, 4] && sizes == [3, 4, 7, 1] {
        return Some(Kind::IdNumber);
    }
    if sizes.len() == 1 && sizes[0] == 15 && all.starts_with(&[7, 8, 4]) {
        return Some(Kind::IdNumber);
    }
    // US social security number: 123-45-6789, dashes only.
    if sizes == [3, 2, 4] && groups[1..].iter().all(|g| g.sep == Some('-')) {
        let area = u32::from(all[0]) * 100 + u32::from(all[1]) * 10 + u32::from(all[2]);
        let ok = area != 0
            && area != 666
            && area < 900
            && groups[1].digits != [0, 0]
            && groups[2].digits != [0, 0, 0, 0];
        if ok {
            return Some(Kind::IdNumber);
        }
    }
    let card_shape =
        (sizes.len() == 1 && (13..=19).contains(&sizes[0])) || CARD_LAYOUTS.contains(&&sizes[..]);
    if card_shape && luhn(&all) {
        return Some(Kind::Card);
    }
    None
}

fn find_numbers(chars: &[(usize, char)], text_len: usize, out: &mut Vec<Found>) {
    for groups in digit_runs(chars, text_len) {
        let mut a = 0;
        while a < groups.len() {
            let mut best = None;
            for b in a..groups.len().min(a + 5) {
                if let Some(kind) = number_kind(&groups[a..=b]) {
                    best = Some((b, kind));
                }
            }
            match best {
                Some((b, kind)) => {
                    out.push(Found {
                        start: groups[a].start,
                        end: groups[b].end,
                        kind,
                    });
                    a = b + 1;
                }
                None => a += 1,
            }
        }
    }
}

fn iban_valid(alnum: &[char]) -> bool {
    if !(15..=34).contains(&alnum.len()) {
        return false;
    }
    let mut rem: u32 = 0;
    for &c in alnum[4..].iter().chain(alnum[..4].iter()) {
        let v = match (digit(c), c.to_ascii_uppercase()) {
            (Some(d), _) => u32::from(d),
            (None, l @ 'A'..='Z') => l as u32 - 'A' as u32 + 10,
            _ => return false,
        };
        rem = if v >= 10 {
            (rem * 100 + v) % 97
        } else {
            (rem * 10 + v) % 97
        };
    }
    rem == 1
}

fn find_ibans(chars: &[(usize, char)], text_len: usize, out: &mut Vec<Found>) {
    let byte_at = |i: usize| chars.get(i).map_or(text_len, |c| c.0);
    let is_an = |c: char| c.is_ascii_alphabetic() || digit(c).is_some();
    let mut i = 0;
    while i + 4 <= chars.len() {
        let starts = (i == 0 || !is_word_char(chars[i - 1].1))
            && chars[i].1.is_ascii_alphabetic()
            && chars[i + 1].1.is_ascii_alphabetic()
            && digit(chars[i + 2].1).is_some()
            && digit(chars[i + 3].1).is_some();
        if !starts {
            i += 1;
            continue;
        }
        // Collect alphanumerics, allowing single spaces between groups, or dashes
        // between groups of four (product codes and GUIDs have dashes too).
        let mut alnum = Vec::new();
        let mut ends = Vec::new(); // (alnum count, char index after) at group ends
        let (mut group, mut dashed) = (0, false); // where the group starts, and a dash before it
        let mut j = i;
        while j < chars.len() && alnum.len() < 34 {
            if is_an(chars[j].1) {
                alnum.push(chars[j].1);
                j += 1;
                let at_end = j >= chars.len() || !is_an(chars[j].1);
                if dashed && alnum.len() - group > 4 {
                    break;
                }
                if at_end {
                    ends.push((alnum.len(), j));
                }
            } else if DIGIT_SEPS.contains(&chars[j].1)
                && j + 1 < chars.len()
                && is_an(chars[j + 1].1)
                && (chars[j].1 != '-' || alnum.len() - group == 4)
            {
                (group, dashed) = (alnum.len(), chars[j].1 == '-');
                j += 1;
            } else {
                break;
            }
        }
        let hit = ends.iter().rev().find(|(n, after)| {
            let bounded = *after >= chars.len() || !is_word_char(chars[*after].1);
            bounded && iban_valid(&alnum[..*n])
        });
        match hit {
            Some(&(_, after)) => {
                out.push(Found {
                    start: byte_at(i),
                    end: byte_at(after),
                    kind: Kind::Iban,
                });
                i = after;
            }
            None => i += 1,
        }
    }
}

/// Invisible direction marks, short vowels and the letter stretcher (tatweel). They
/// change how Arabic looks, not what it says.
pub fn is_mark(c: char) -> bool {
    is_direction_mark(c) || matches!(c, '\u{0640}' | '\u{064B}'..='\u{065F}' | '\u{0670}')
}

fn is_direction_mark(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{061C}'
            | '\u{FEFF}'
    )
}

/// Characters that end a token for email and key checks.
fn token_break(c: char) -> bool {
    c.is_whitespace()
        || is_direction_mark(c)
        || matches!(
            c,
            ',' | ';' | ':' | '=' | '(' | ')' | '<' | '>' | '[' | ']' | '{' | '}' | '"' | '\''
        )
        || matches!(c, '،' | '؛' | '؟' | '«' | '»' | '“' | '”' | '‘' | '’' | '…')
}

fn is_email(t: &str) -> bool {
    let Some((local, domain)) = t.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') {
        return false;
    }
    let local_ok = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'));
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    let tld = labels.last().copied().unwrap_or("");
    local_ok && domain_ok && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

fn is_key(t: &str) -> bool {
    let n = t.len();
    let body_ok = |from: usize| {
        t[from..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    let prefixed: [(&str, usize); 12] = [
        ("sk-", 20),
        ("sk_live_", 16),
        ("rk_live_", 16),
        ("AIza", 35),
        ("ghp_", 20),
        ("gho_", 20),
        ("ghs_", 20),
        ("ghu_", 20),
        ("github_pat_", 20),
        ("xoxb-", 20),
        ("xoxp-", 20),
        ("glpat-", 20),
    ];
    for (p, min) in prefixed {
        if t.starts_with(p) && n >= min && body_ok(p.len()) {
            return true;
        }
    }
    if (t.starts_with("AKIA") || t.starts_with("ASIA"))
        && n == 20
        && t[4..]
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return true;
    }
    // JSON web token: three base64url parts, header starts eyJ.
    if t.starts_with("eyJ") {
        let parts: Vec<&str> = t.split('.').collect();
        if parts.len() == 3
            && parts.iter().all(|p| {
                p.len() >= 10
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
        {
            return true;
        }
    }
    // Generic: a long, mixed-case token with digits and nothing else.
    if n >= 32
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '='))
    {
        let upper = t.chars().any(|c| c.is_ascii_uppercase());
        let lower = t.chars().any(|c| c.is_ascii_lowercase());
        let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
        return upper && lower && digits >= 4;
    }
    false
}

fn find_tokens(text: &str, out: &mut Vec<Found>) {
    let mut start = None;
    let emit = |s: usize, e: usize, out: &mut Vec<Found>| {
        let raw = &text[s..e];
        let t = raw.trim_end_matches(['.', ':', '!', '?']);
        let e = s + t.len();
        if t.is_empty() {
            return;
        }
        if is_email(t) {
            out.push(Found {
                start: s,
                end: e,
                kind: Kind::Email,
            });
        } else if is_key(t) {
            out.push(Found {
                start: s,
                end: e,
                kind: Kind::Key,
            });
        }
    };
    for (i, c) in text.char_indices() {
        if token_break(c) {
            if let Some(s) = start.take() {
                emit(s, i, out);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        emit(s, text.len(), out);
    }
}

/// Labels after which the next word is a password or PIN, e.g. "Password: hunter2".
const SECRET_LABELS: [&str; 13] = [
    "password",
    "passwd",
    "pwd",
    "passcode",
    "pin",
    "كلمة المرور",
    "كلمة السر",
    "الرقم السري",
    "كلمة مرور",
    "كلمة مرور جديدة",
    "كلمة المرور الجديدة",
    "رمز المرور",
    "رقم التعريف الشخصي",
];

fn find_labelled(text: &str, out: &mut Vec<Found>) {
    if !text.contains(is_mark) {
        return find_labelled_plain(text, out);
    }
    // Look without the marks, then find the same place in `text`.
    let mut plain = String::with_capacity(text.len());
    let mut at = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices().filter(|(_, c)| !is_mark(*c)) {
        plain.push(c);
        at.resize(plain.len(), i);
    }
    at.push(text.len());
    let mut found = Vec::new();
    find_labelled_plain(&plain, &mut found);
    out.extend(found.into_iter().map(|f| Found {
        start: at[f.start],
        end: at[f.end],
        kind: f.kind,
    }));
}

fn find_labelled_plain(text: &str, out: &mut Vec<Found>) {
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return; // case folding changed byte offsets; skip rather than guess
    }
    for label in SECRET_LABELS {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(label) {
            let at = from + pos;
            from = at + label.len();
            let before_ok = lower[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !is_word_char(c));
            if !before_ok {
                continue;
            }
            let rest = &text[from..];
            let trimmed = rest.trim_start_matches([' ', '\t']);
            let Some(sep) = trimmed.chars().next() else {
                continue;
            };
            if !matches!(sep, ':' | '=' | '：') {
                continue;
            }
            let after_sep = &trimmed[sep.len_utf8()..];
            let value = after_sep.trim_start_matches([' ', '\t']);
            let vstart = text.len() - value.len();
            let vlen = value.find(char::is_whitespace).unwrap_or(value.len());
            if vlen > 0 {
                out.push(Found {
                    start: vstart,
                    end: vstart + vlen,
                    kind: Kind::Password,
                });
            }
        }
    }
}

/// All secrets in `text`, sorted, overlaps merged (the earlier find keeps its kind).
pub fn find(text: &str) -> Vec<Found> {
    let mut out = Vec::new();
    if text.contains("PRIVATE KEY-----") {
        out.push(Found {
            start: 0,
            end: text.len(),
            kind: Kind::Key,
        });
        return out;
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    find_labelled(text, &mut out);
    find_tokens(text, &mut out);
    find_ibans(&chars, text.len(), &mut out);
    find_numbers(&chars, text.len(), &mut out);
    out.sort_by_key(|f| (f.start, std::cmp::Reverse(f.end)));
    let mut merged: Vec<Found> = Vec::new();
    for f in out {
        match merged.last_mut() {
            Some(last) if f.start < last.end => last.end = last.end.max(f.end),
            _ => merged.push(f),
        }
    }
    merged
}

/// The `[hidden ...]` already in `text`, from secrets hidden before.
pub fn tokens(text: &str) -> Vec<Found> {
    let mut out = Vec::new();
    for (start, _) in text.match_indices("[hidden ") {
        let is_here = |k: &Kind| text[start..].starts_with(&k.token());
        if let Some(kind) = Kind::ALL.into_iter().find(is_here) {
            out.push(Found {
                start,
                end: start + kind.token().len(),
                kind,
            });
        }
    }
    out
}

/// `text` with each secret replaced by `[hidden <kind>]`, and the kinds found.
pub fn scrub(text: &str) -> (String, Vec<Kind>) {
    let found = find(text);
    if found.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut kinds = Vec::new();
    for f in &found {
        out.push_str(&text[at..f.start]);
        out.push_str(&f.kind.token());
        at = f.end;
        kinds.push(f.kind);
    }
    out.push_str(&text[at..]);
    (out, kinds)
}

/// Labels of input fields whose value must never leave the machine, in
/// English and Arabic. Matched as whole words (English) or phrases (Arabic).
const FIELD_WORDS: [&str; 13] = [
    "pin",
    "cvv",
    "cvv2",
    "cvc",
    "csc",
    "otp",
    "passcode",
    "passphrase",
    "password",
    "ssn",
    "iban",
    "secret",
    "token",
];
const FIELD_PHRASES: [&str; 29] = [
    "security code",
    "verification code",
    "one-time",
    "api key",
    "api_key",
    "api-key",
    "access key",
    "access token",
    "card number",
    "account number",
    "social security",
    "كلمة المرور",
    "كلمة السر",
    "الرقم السري",
    "الرمز السري",
    "رمز التحقق",
    "رمز الأمان",
    "رمز التفعيل",
    "رقم البطاقة",
    "رقم الحساب",
    "رقم بطاقة",
    "كلمة مرور",
    "رقم التعريف الشخصي",
    "رمز المرور",
    "رمز المصادقة",
    "كود التحقق",
    "مفتاح api",
    "الآيبان",
    "الايبان",
];

/// True when a field label says its value is secret ("PIN", "CVV", "رمز التحقق").
pub fn sensitive_label(label: &str) -> bool {
    let lower: String = label
        .to_lowercase()
        .chars()
        .filter(|c| !is_mark(*c))
        .collect();
    if FIELD_PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| FIELD_WORDS.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(t: &str) -> Vec<Kind> {
        find(t).iter().map(|f| f.kind).collect()
    }

    #[test]
    fn cards_need_luhn() {
        assert_eq!(kinds("4111 1111 1111 1111"), vec![Kind::Card]);
        assert_eq!(kinds("4111-1111-1111-1111"), vec![Kind::Card]);
        assert_eq!(kinds("4111111111111111"), vec![Kind::Card]);
        assert_eq!(kinds("3782 822463 10005"), vec![Kind::Card]); // Amex 4-6-5
        assert!(kinds("4111 1111 1111 1112").is_empty());
        assert!(kinds("1234 5678").is_empty());
    }

    #[test]
    fn arabic_indic_digits_count() {
        assert_eq!(kinds("٤١١١ ١١١١ ١١١١ ١١١١"), vec![Kind::Card]);
    }

    #[test]
    fn ids_ibans_emails_keys() {
        assert_eq!(kinds("784-1990-1234567-1"), vec![Kind::IdNumber]);
        assert_eq!(kinds("SSN 123-45-6789"), vec![Kind::IdNumber]);
        assert!(kinds("000-45-6789").is_empty());
        assert_eq!(kinds("AE07 0331 2345 6789 0123 456"), vec![Kind::Iban]);
        assert_eq!(kinds("GB82WEST12345698765432"), vec![Kind::Iban]);
        assert!(kinds("GB82WEST12345698765431").is_empty());
        assert_eq!(kinds("mail me at a.b@example.com."), vec![Kind::Email]);
        assert_eq!(kinds("key sk-ant-abcdefghijklmnop1234"), vec![Kind::Key]);
        assert_eq!(kinds("AKIAIOSFODNN7EXAMPLE"), vec![Kind::Key]);
        assert_eq!(kinds("Password: hunter2 please"), vec![Kind::Password]);
    }

    #[test]
    fn office_text_stays() {
        for t in [
            "Sum",
            "Page 1 of 12",
            "Total 1,234.50",
            "2026-12-11",
            "Font Name Liberation Sans",
            "Sheet1 Sheet2",
            "Q3 revenue 1200 3400 5600 7800",
            "spinner",
            "Shipping address",
            "ISBN 978-3-16-148410-0",
        ] {
            assert!(find(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn scrub_replaces_and_keeps_rest() {
        let (s, k) = scrub("Pay with 4111 1111 1111 1111 today");
        assert_eq!(s, "Pay with [hidden card number] today");
        assert_eq!(k, vec![Kind::Card]);
    }

    #[test]
    fn field_labels() {
        assert!(sensitive_label("PIN"));
        assert!(sensitive_label("CVV"));
        assert!(sensitive_label("Card number"));
        assert!(sensitive_label("رمز التحقق"));
        assert!(!sensitive_label("Pinned items"));
        assert!(!sensitive_label("Font Name"));
        assert!(!sensitive_label("إدراج رمز"));
        for label in [
            "رقم بطاقة الائتمان",
            "كلمة مرور",
            "كلمة مرور جديدة",
            "رقم التعريف الشخصي",
            "رمز المرور",
            "رمز المصادقة",
            "كود التحقق",
            "مفتاح API",
            "رقم الآيبان",
            "كلمةُ المُرور",
            "رمز التحقّق",
            "رمز التحقـــق",
            "كلمة\u{200f} \u{202b}المرور\u{202c}",
            "Token",
            "API_KEY",
            "API-key",
        ] {
            assert!(sensitive_label(label), "{label}");
        }
        for label in ["رمز", "الرمز البريدي", "One time", "Tokyo", "بطاقة", "Key"]
        {
            assert!(!sensitive_label(label), "{label}");
        }
    }
}
