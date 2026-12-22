//! Arabic text in drawing order: letters joined, right-to-left parts reversed, numbers and
//! Latin words inside them kept left to right.
//!
//! shortcut: covers one line of Arabic, Persian or mixed text as titles and names need it,
//! not the whole Unicode bidi algorithm (no embedding marks), and leaves out vowel signs,
//! which need placing by the font. Upgrade to a shaping library for running text.
use std::borrow::Cow;

/// Letters and the first of their ready-joined forms in Unicode's presentation blocks:
/// alone, end, start, middle (`true`), or alone and end only.
const FORMS: [(char, u32, bool); 42] = [
    ('ء', 0xFE80, false),
    ('آ', 0xFE81, false),
    ('أ', 0xFE83, false),
    ('ؤ', 0xFE85, false),
    ('إ', 0xFE87, false),
    ('ئ', 0xFE89, true),
    ('ا', 0xFE8D, false),
    ('ب', 0xFE8F, true),
    ('ة', 0xFE93, false),
    ('ت', 0xFE95, true),
    ('ث', 0xFE99, true),
    ('ج', 0xFE9D, true),
    ('ح', 0xFEA1, true),
    ('خ', 0xFEA5, true),
    ('د', 0xFEA9, false),
    ('ذ', 0xFEAB, false),
    ('ر', 0xFEAD, false),
    ('ز', 0xFEAF, false),
    ('س', 0xFEB1, true),
    ('ش', 0xFEB5, true),
    ('ص', 0xFEB9, true),
    ('ض', 0xFEBD, true),
    ('ط', 0xFEC1, true),
    ('ظ', 0xFEC5, true),
    ('ع', 0xFEC9, true),
    ('غ', 0xFECD, true),
    ('ف', 0xFED1, true),
    ('ق', 0xFED5, true),
    ('ك', 0xFED9, true),
    ('ل', 0xFEDD, true),
    ('م', 0xFEE1, true),
    ('ن', 0xFEE5, true),
    ('ه', 0xFEE9, true),
    ('و', 0xFEED, false),
    ('ى', 0xFEEF, false),
    ('ي', 0xFEF1, true),
    // Persian and Urdu.
    ('پ', 0xFB56, true),
    ('چ', 0xFB7A, true),
    ('ژ', 0xFB8A, false),
    ('ک', 0xFB8E, true),
    ('گ', 0xFB92, true),
    ('ی', 0xFBFC, true),
];
const HAMZA: char = 'ء';
const TATWEEL: char = 'ـ';

fn form(c: char) -> Option<(u32, bool)> {
    FORMS.iter().find(|(l, _, _)| *l == c).map(|&(_, base, both)| (base, both))
}

/// Vowel signs and the like, which are left out.
fn mark(c: char) -> bool {
    matches!(c, '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}')
}

/// Drawn with the Arabic font.
pub(crate) fn arabic(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{6ff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// A letter this module can join, or a sign it leaves out.
pub(crate) fn known(c: char) -> bool {
    form(c).is_some() || mark(c)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Left,
    Right,
    Number,
    Other,
}

fn kind(c: char) -> Kind {
    match c {
        '0'..='9' | '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}' => Kind::Number,
        '\u{60c}' | '\u{66a}'..='\u{66c}' => Kind::Other,
        c if arabic(c) => Kind::Right,
        c if c.is_alphabetic() => Kind::Left,
        _ => Kind::Other,
    }
}

/// `text` as its characters are drawn from left to right. Text without Arabic is returned
/// as it is.
///
/// A right-to-left mark (U+200F) in front: the line runs from the right whatever its first
/// letter is.
pub(crate) fn visual(text: &str) -> Cow<'_, str> {
    let (text, from_right) = text.strip_prefix('\u{200f}').map_or((text, false), |t| (t, true));
    if !text.chars().any(arabic) {
        return Cow::Borrowed(text);
    }
    let chars = join(text);
    let mut kinds: Vec<Kind> = chars.iter().map(|&c| kind(c)).collect();
    // "14:00", "3.5" and "2020-21" stay whole.
    for i in 1..kinds.len().saturating_sub(1) {
        if kinds[i - 1] == Kind::Number && kinds[i + 1] == Kind::Number && ".,:/-–".contains(chars[i]) {
            kinds[i] = Kind::Number;
        }
    }
    // The first letter says which way the line runs.
    let first = kinds.iter().copied().find(|k| matches!(k, Kind::Left | Kind::Right));
    let base = first.filter(|_| !from_right).unwrap_or(Kind::Right);
    let left = if base == Kind::Right { 2 } else { 0 };
    let mut levels = vec![0u8; chars.len()];
    let mut before = base;
    for i in 0..chars.len() {
        levels[i] = match kinds[i] {
            Kind::Left => {
                before = Kind::Left;
                left
            }
            Kind::Right => {
                before = Kind::Right;
                1
            }
            // A number follows the word before it, but reads left to right.
            Kind::Number if before == Kind::Right => 2,
            Kind::Number => left,
            // A space or sign between two words of one direction belongs to them.
            Kind::Other => {
                let after = kinds[i..].iter().find(|k| **k != Kind::Other).copied().unwrap_or(base);
                let after = if after == Kind::Number { before } else { after };
                let way = if before == after { before } else { base };
                if way == Kind::Right { 1 } else { left }
            }
        };
    }
    let mut out: Vec<(char, u8)> = chars.into_iter().zip(levels).collect();
    for level in [2, 1] {
        for part in out.chunk_by_mut(|a, b| (a.1 >= level) == (b.1 >= level)) {
            if part[0].1 >= level {
                part.reverse();
            }
        }
    }
    Cow::Owned(out.into_iter().map(|(c, level)| if level == 1 { mirror(c) } else { c }).collect())
}

fn mirror(c: char) -> char {
    const PAIRS: [(char, char); 6] = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>'), ('«', '»'), ('‹', '›')];
    PAIRS.iter().find_map(|&(a, b)| if c == a { Some(b) } else if c == b { Some(a) } else { None }).unwrap_or(c)
}

/// The letters in their joined forms (still in reading order), لا as one sign, vowel signs
/// left out.
fn join(text: &str) -> Vec<char> {
    let chars: Vec<char> = text.chars().filter(|&c| !mark(c)).collect();
    // Does the letter at `i` reach out to the one after it, and take the one before it?
    let reaches = |i: usize| chars[i] == TATWEEL || form(chars[i]).is_some_and(|(_, both)| both);
    let takes = |i: usize| chars[i] == TATWEEL || (chars[i] != HAMZA && form(chars[i]).is_some());
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let from_before = i > 0 && takes(i) && reaches(i - 1);
        let lam_alef = match chars.get(i + 1) {
            Some('آ') => Some(0xFEF5),
            Some('أ') => Some(0xFEF7),
            Some('إ') => Some(0xFEF9),
            Some('ا') => Some(0xFEFB),
            _ => None,
        };
        let code = match (form(c), lam_alef) {
            (Some(_), Some(base)) if c == 'ل' => {
                i += 1;
                Some(base + from_before as u32)
            }
            (Some((base, both)), _) => {
                let to_after = both && i + 1 < chars.len() && takes(i + 1);
                Some(base + match (from_before, to_after) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (true, true) => 3,
                })
            }
            (None, _) => None,
        };
        out.push(code.and_then(char::from_u32).unwrap_or(c));
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(s: &str) -> Vec<u32> {
        visual(s).chars().map(|c| c as u32).collect()
    }

    #[test]
    fn latin_text_is_untouched() {
        assert!(matches!(visual("The Time Machine (1895) · 42 %"), Cow::Borrowed(_)));
    }

    #[test]
    fn letters_join_and_run_from_the_right() {
        // كتاب: kaf start, teh middle, alef end, beh alone.
        assert_eq!(codes("كتاب"), [0xFE8F, 0xFE8E, 0xFE98, 0xFEDB]);
        // Vowel signs are left out and do not break the joins.
        assert_eq!(codes("كِتَاب"), codes("كتاب"));
        // Hamza joins nothing: ماء.
        assert_eq!(codes("ماء"), [0xFE80, 0xFE8E, 0xFEE3]);
    }

    #[test]
    fn lam_alef_is_one_sign() {
        assert_eq!(codes("لا"), [0xFEFB]);
        assert_eq!(codes("سلام"), [0xFEE1, 0xFEFC, 0xFEB3]);
        assert_eq!(codes("الأيام")[..2], [0xFEE1, 0xFE8E]);
    }

    #[test]
    fn numbers_and_latin_keep_their_order() {
        let v = visual("كتاب 1984 (Orwell)");
        assert!(v.starts_with("(Orwell) 1984 "), "{v}");
        let v = visual("Read كتاب 12 today");
        assert!(v.starts_with("Read 12 ") && v.ends_with(" today"), "{v}");
        let v = visual("موعد 14:00");
        assert!(v.starts_with("14:00 "), "{v}");
        // A cut title keeps its dots at its end, on the left.
        assert!(visual("كتاب…").starts_with('…'));
        // A value between arrows stays between them.
        let v = visual("‹ كتاب ›");
        assert!(v.starts_with("‹ ") && v.ends_with(" ›"), "{v}");
    }
}
