//! The words on the screen in the owner's language. `tr("Save")` looks the English text up in
//! `languages/<code>.txt`; those files are the whole translation, so anybody can add one.
use k4_platform::Key;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Italian,
    French,
    German,
    Spanish,
    Arabic,
    Japanese,
    Chinese,
}

impl Language {
    pub const ALL: [Language; 8] = [
        Language::English,
        Language::Italian,
        Language::French,
        Language::German,
        Language::Spanish,
        Language::Arabic,
        Language::Japanese,
        Language::Chinese,
    ];

    /// (code in the settings file, KOReader's code, its own name, translations).
    fn about(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Language::English => ("en", "en", "English", ""),
            Language::Italian => ("it", "it_IT", "Italiano", include_str!("../languages/it.txt")),
            Language::French => ("fr", "fr", "Français", include_str!("../languages/fr.txt")),
            Language::German => ("de", "de", "Deutsch", include_str!("../languages/de.txt")),
            Language::Spanish => ("es", "es", "Español", include_str!("../languages/es.txt")),
            Language::Arabic => ("ar", "ar", "العربية", include_str!("../languages/ar.txt")),
            Language::Japanese => ("ja", "ja", "日本語", include_str!("../languages/ja.txt")),
            Language::Chinese => ("zh", "zh_CN", "简体中文", include_str!("../languages/zh.txt")),
        }
    }

    pub fn code(self) -> &'static str {
        self.about().0
    }

    /// What KOReader calls it, for its own translations.
    pub fn koreader(self) -> &'static str {
        self.about().1
    }

    /// Its name in the language itself.
    pub fn name(self) -> &'static str {
        self.about().2
    }

    /// Unknown codes mean English.
    pub fn parse(code: &str) -> Language {
        Language::ALL.into_iter().find(|l| l.code() == code).unwrap_or_default()
    }

    /// Whether its letters can be drawn: ours have no Japanese and Chinese, KOReader's do.
    pub fn drawable(self, f: &crate::Fonts) -> bool {
        !matches!(self, Language::Japanese | Language::Chinese) || f.has_glyph('日')
    }

    /// Read from right to left: the whole screen is laid out from the right.
    pub fn from_right(self) -> bool {
        self == Language::Arabic
    }
}

/// The `English = translation` lines of a file.
fn lines(file: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    file.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split_once(" = ").unwrap_or((l, l)))
}

type Words = HashMap<&'static str, &'static str>;

thread_local! {
    /// Of the thread that draws; other threads speak English.
    static NOW: RefCell<(Language, Words)> = RefCell::default();
}

pub fn set_language(l: Language) {
    if language() != l {
        NOW.set((l, lines(l.about().3).collect()));
    }
}

pub fn language() -> Language {
    NOW.with_borrow(|n| n.0)
}

/// `english` in the owner's language. It must be a line of `languages/en.txt`.
pub fn tr(english: &'static str) -> &'static str {
    debug_assert!(lines(ENGLISH).any(|(key, _)| key == english), "not in languages/en.txt: {english}");
    NOW.with_borrow(|n| n.1.get(english).copied().unwrap_or(english))
}

/// `text` from another program (the session's notices) in the owner's language, if it is a
/// line of the file; else as it is.
pub fn known(text: &str) -> String {
    NOW.with_borrow(|n| n.1.get(text).copied().unwrap_or(text).to_string())
}

/// `tr` with `{1}`, `{2}`… replaced by `values`.
pub fn fill(english: &'static str, values: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut rest = tr(english);
    while let Some((before, after)) = rest.split_once('{') {
        let (n, after) = after.split_once('}').unwrap_or(("", after));
        out.push_str(before);
        if let Some(v) = n.parse::<usize>().ok().and_then(|n| values.get(n.wrapping_sub(1))) {
            out.push_str(&v.to_string());
        }
        rest = after;
    }
    out + rest
}

/// Left for Right and Right for Left on a screen laid out from the right, so that a key
/// still means the way it points.
pub fn turned(key: Key) -> Key {
    match key {
        Key::Left if language().from_right() => Key::Right,
        Key::Right if language().from_right() => Key::Left,
        k => k,
    }
}

/// Word `i` of a line that is a list (month names).
pub fn word(english: &'static str, i: usize) -> &'static str {
    tr(english).split(' ').nth(i).unwrap_or_default()
}

const ENGLISH: &str = include_str!("../languages/en.txt");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fonts;

    #[test]
    fn every_language_has_every_line_and_all_its_marks() {
        let marks = |s: &str| (1..=3).map(|n| s.matches(&format!("{{{n}}}")).count()).collect::<Vec<_>>();
        for l in Language::ALL.into_iter().skip(1) {
            let (english, theirs): (Vec<_>, Vec<_>) = (lines(ENGLISH).collect(), lines(l.about().3).collect());
            for (key, _) in &english {
                let found: Vec<_> = theirs.iter().filter(|(k, _)| k == key).collect();
                assert_eq!(found.len(), 1, "{}: {key}", l.code());
                let text = found[0].1;
                assert_eq!(marks(key), marks(text), "{}: {key}", l.code());
                if ["Monday ", "Mon ", "M T", "January ", "Jan "].iter().any(|s| key.starts_with(s)) {
                    assert_eq!(key.split(' ').count(), text.split(' ').count(), "{}: {key}", l.code());
                }
            }
            assert_eq!(theirs.len(), english.len(), "{}: lines that en.txt does not have", l.code());
            assert_eq!(Language::parse(l.code()), l);
        }
        assert_eq!(Language::parse("xx"), Language::English);
    }

    #[test]
    fn our_fonts_have_every_letter_except_chinese_and_japanese() {
        let f = Fonts::embedded();
        for l in Language::ALL.into_iter().filter(|l| !matches!(l, Language::Japanese | Language::Chinese)) {
            let lacking: String = (l.about().3.lines().filter(|x| !x.starts_with('#')).flat_map(str::chars)).filter(|&c| !f.has_glyph(c)).collect();
            assert_eq!(lacking, "", "{}", l.code());
        }
    }

    #[test]
    fn words_and_marks_are_filled_in() {
        assert_eq!(fill("Page {1} of {2}", &[&2, &5]), "Page 2 of 5");
        set_language(Language::Italian);
        assert_eq!(tr("Save"), "Salva");
        assert_eq!(fill("Page {1} of {2}", &[&2, &5]), "Pagina 2 di 5");
        assert_eq!(word("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", 11), "dic");
        set_language(Language::English);
        assert_eq!(tr("Save"), "Save");
    }
}
