//! 5-way on-screen keyboard: arrows move the key cursor, Select types the key, the page
//! buttons type a space (next) and delete (previous) from anywhere.
use crate::text::{TextStyle, Weight};
use crate::widgets::draw_card;
use crate::lang::{language, tr, turned, Language};
use crate::{Canvas, Fonts};
use k4_platform::{Key, Rect};

/// Text field plus five key rows.
pub const KEYBOARD_H: i32 = 360;
const MAX_CHARS: usize = 120;
const KEY_H: i32 = 52;
const GAP: i32 = 6;
const FIELD_H: i32 = 62;
const ROWS_TOP: i32 = FIELD_H + 14;

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const SYMBOLS: [&str; 4] = ["1234567890", "!@#$%&*()/", ":;\"?+=_'.\\", "[]{}<>~^|`"];
const ACCENTS: [&str; 4] = ["àáâäãåæçčć", "èéêëęìíîïı", "ñńòóôöõøœł", "ùúûüßşšğžż"];
const ARABIC: [&str; 4] = ["ضصثقفغعهخح", "جدشسيبلاتن", "مكطذئءؤرىة", "وزظأإآ،؟.-"];

/// The pages the `?123` key goes through, each with the text that key then shows.
type Page = ([&'static str; 4], &'static str);
const LATIN_PAGES: [Page; 3] = [(LETTERS, "abc"), (SYMBOLS, "?123"), (ACCENTS, "àéü")];
// shortcut: no Japanese or Chinese typing (it needs a dictionary), until somebody asks for it.
const ARABIC_PAGES: [Page; 3] = [(LETTERS, "abc"), (SYMBOLS, "?123"), (ARABIC, "ابت")];

/// Bottom row: (start, width) in key-column units; total 10.
const BOTTOM: [(f32, f32); 5] = [(0.0, 1.5), (1.5, 1.5), (3.0, 4.0), (7.0, 1.5), (8.5, 1.5)];
const B_SHIFT: usize = 0;
const B_PAGE: usize = 1;
const B_SPACE: usize = 2;
const B_DEL: usize = 3;
const B_DONE: usize = 4;
const BOTTOM_ROW: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardEvent {
    None,
    Changed,
    Done,
    Cancel,
}

/// Which letters start as capitals without pressing Shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caps {
    None,
    /// The first one (a task, an event).
    First,
    /// The first of every word (a name, a city).
    Words,
}

#[derive(Clone, Debug)]
pub struct Keyboard {
    pub text: String,
    row: usize,
    col: usize,
    /// Which of `pages`.
    page: usize,
    shift: bool,
    caps: Caps,
}

impl Keyboard {
    /// Cursor starts on `q`.
    pub fn new(initial: &str) -> Self {
        Self::with_caps(initial, Caps::None)
    }

    pub fn with_caps(initial: &str, caps: Caps) -> Self {
        let text = initial.chars().take(MAX_CHARS).collect();
        let mut k = Keyboard { text, row: 1, col: 0, page: 0, shift: false, caps };
        if language() == Language::Arabic && caps != Caps::None {
            k.page = ARABIC_PAGES.len() - 1;
        }
        k.auto_shift();
        k
    }

    /// Shift for the next letter, where `caps` asks for one.
    fn auto_shift(&mut self) {
        match self.caps {
            Caps::None => {}
            Caps::First => self.shift = self.text.is_empty(),
            Caps::Words => self.shift = self.text.is_empty() || self.text.ends_with(' '),
        }
    }

    fn delete(&mut self) -> KeyboardEvent {
        if self.text.pop().is_none() {
            return KeyboardEvent::None;
        }
        self.auto_shift();
        KeyboardEvent::Changed
    }

    fn pages() -> &'static [Page; 3] {
        if language() == Language::Arabic { &ARABIC_PAGES } else { &LATIN_PAGES }
    }

    fn page(&self) -> &'static [&'static str; 4] {
        &Self::pages()[self.page].0
    }

    /// The letter on the key, a capital after Shift (`ß` has none).
    fn letter(&self, row: usize, col: usize) -> char {
        let ch = self.page()[row].chars().nth(col).unwrap_or(' ');
        let mut upper = ch.to_uppercase();
        match (self.shift, upper.next(), upper.next()) {
            (true, Some(big), None) => big,
            _ => ch,
        }
    }

    fn row_len(row: usize) -> usize {
        if row == BOTTOM_ROW {
            BOTTOM.len()
        } else {
            10
        }
    }

    /// Horizontal centre of the key under (row, col), in column units.
    fn centre(row: usize, col: usize) -> f32 {
        if row == BOTTOM_ROW {
            BOTTOM[col].0 + BOTTOM[col].1 / 2.0
        } else {
            col as f32 + 0.5
        }
    }

    fn column_at(row: usize, x: f32) -> usize {
        // Nearest centre; ties go to the lower column.
        let mut best = 0;
        for c in 1..Self::row_len(row) {
            if (Self::centre(row, c) - x).abs() < (Self::centre(row, best) - x).abs() {
                best = c;
            }
        }
        best
    }

    fn type_char(&mut self, ch: char) -> KeyboardEvent {
        if self.text.chars().count() >= MAX_CHARS {
            return KeyboardEvent::None;
        }
        self.text.push(ch);
        // Shift is for the next letter only; digits, symbols and space keep it.
        if ch.is_alphabetic() {
            self.shift = false;
        }
        self.auto_shift();
        KeyboardEvent::Changed
    }

    pub fn on_key(&mut self, key: Key) -> KeyboardEvent {
        // The keyboard itself is never laid out from the right.
        match turned(key) {
            Key::Menu => KeyboardEvent::Done,
            Key::Back => KeyboardEvent::Cancel,
            Key::LeftNext | Key::RightNext => self.type_char(' '),
            Key::LeftPrev | Key::RightPrev => self.delete(),
            Key::Keyboard => {
                self.page = (self.page + 1) % Self::pages().len();
                self.shift = false;
                self.auto_shift();
                KeyboardEvent::Changed
            }
            k @ (Key::Left | Key::Right) => {
                let n = Self::row_len(self.row);
                self.col = if k == Key::Left { (self.col + n - 1) % n } else { (self.col + 1) % n };
                KeyboardEvent::Changed
            }
            Key::Up | Key::Down => {
                let x = Self::centre(self.row, self.col);
                self.row = if key == Key::Up { (self.row + BOTTOM_ROW) % (BOTTOM_ROW + 1) } else { (self.row + 1) % (BOTTOM_ROW + 1) };
                self.col = Self::column_at(self.row, x);
                KeyboardEvent::Changed
            }
            Key::Select => {
                if self.row != BOTTOM_ROW {
                    return self.type_char(self.letter(self.row, self.col));
                }
                match self.col {
                    B_SHIFT if self.page() != &SYMBOLS => {
                        self.shift = !self.shift;
                        KeyboardEvent::Changed
                    }
                    B_PAGE => self.on_key(Key::Keyboard),
                    B_SPACE => self.type_char(' '),
                    B_DEL => self.delete(),
                    B_DONE => KeyboardEvent::Done,
                    _ => KeyboardEvent::None,
                }
            }
            _ => KeyboardEvent::None,
        }
    }

    /// Pixel rect of the key at (`row`, `col`) inside `area` (row 4 is the bottom row).
    pub fn key_rect(&self, area: Rect, row: usize, col: usize) -> Rect {
        Self::key_rect_in(area, row, col)
    }

    fn key_rect_in(area: Rect, row: usize, col: usize) -> Rect {
        let pitch = (area.w + GAP) as f32 / 10.0;
        let (s, n) = if row == BOTTOM_ROW { BOTTOM[col] } else { (col as f32, 1.0) };
        let x0 = (s * pitch).round() as i32;
        let x1 = ((s + n) * pitch).round() as i32 - GAP;
        Rect { x: area.x + x0, y: area.y + ROWS_TOP + row as i32 * (KEY_H + GAP), w: (x1 - x0).max(1), h: KEY_H }
    }

    fn label(&self, row: usize, col: usize) -> String {
        if row != BOTTOM_ROW {
            return self.letter(row, col).to_string();
        }
        match col {
            B_SHIFT => tr("Shift").into(),
            B_PAGE => Self::pages()[(self.page + 1) % Self::pages().len()].1.into(),
            B_SPACE => String::new(),
            B_DEL => tr("Del").into(),
            _ => tr("OK").into(),
        }
    }

    /// Repaints the whole keyboard inside `area`. The home shell's presenter refreshes only
    /// the bounding box of pixels that differ from the previous frame, so a cursor move
    /// still costs a small partial update; no key-only draw path is needed.
    pub fn draw(&self, c: &mut Canvas, f: &Fonts, area: Rect, darkness: u8) {
        let mirrored = std::mem::replace(&mut c.mirrored, false);
        self.draw_as_is(c, f, area, darkness);
        c.mirrored = mirrored;
    }

    fn draw_as_is(&self, c: &mut Canvas, f: &Fonts, area: Rect, darkness: u8) {
        c.fill_rect(area, 255);
        let area_bottom = area.y + area.h;
        if area.h < FIELD_H || area.w < 40 {
            return;
        }
        // Text field.
        let field = Rect { x: area.x, y: area.y, w: area.w, h: FIELD_H };
        let inner = draw_card(c, field);
        let style = TextStyle { weight: Weight::Regular, size: 26.0, grey: 0 };
        let avail = inner.w - 4;
        let baseline = inner.y + 24;
        let drawn = if f.measure(&style, &self.text) <= avail {
            f.draw(c, &style, inner.x, baseline, &self.text, darkness)
        } else {
            let starts: Vec<usize> = self.text.char_indices().map(|(i, _)| i).collect();
            let start = starts.iter().copied().find(|&i| f.measure(&style, &format!("…{}", &self.text[i..])) <= avail);
            let s = format!("…{}", start.map_or("", |i| &self.text[i..]));
            let w = f.measure(&style, &s);
            f.draw(c, &style, inner.x + avail - w, baseline, &s, darkness);
            avail
        };
        c.fill_rect(Rect { x: inner.x + drawn + 2, y: inner.y + 2, w: 2, h: inner.h - 4 }, 0);
        // Keys.
        for row in 0..=BOTTOM_ROW {
            for col in 0..Self::row_len(row) {
                let r = Self::key_rect_in(area, row, col);
                if r.y + r.h > area_bottom {
                    continue;
                }
                let selected = (row, col) == (self.row, self.col);
                let active_shift = self.shift && row == BOTTOM_ROW && col == B_SHIFT;
                let (fill, ink) = if selected { (0, 255) } else { (255, 0) };
                c.rounded_rect(r, 8, Some(fill), Some((if active_shift { 4 } else { 2 }, 0)));
                let ks = TextStyle { weight: Weight::Bold, size: 22.0, grey: ink };
                let label = self.label(row, col);
                if label.is_empty() {
                    // Space bar: a thin rule instead of a label.
                    c.fill_rect(Rect { x: r.x + r.w / 2 - 40, y: r.y + KEY_H / 2 + 6, w: 80, h: 2 }, ink);
                } else {
                    let w = f.measure(&ks, &label).min(r.w - 4);
                    f.draw_fit(c, &ks, r.x + (r.w - w) / 2, r.y + 34, w, &label, darkness);
                }
            }
        }
        c.mark_dirty(area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(k: &mut Keyboard, keys: &[Key]) {
        for &key in keys {
            k.on_key(key);
        }
    }

    #[test]
    fn types_hello() {
        let mut k = Keyboard::new("");
        // q -> a -> h, type; up to row 1, right to i, type.
        press(&mut k, &[Key::Down, Key::Right, Key::Right, Key::Right, Key::Right, Key::Right, Key::Select]);
        press(&mut k, &[Key::Up, Key::Right, Key::Right, Key::Select]);
        assert_eq!(k.text, "hi");
    }

    #[test]
    fn shift_is_one_shot() {
        let mut k = Keyboard::new("");
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Select, Key::Up, Key::Up, Key::Select, Key::Select]);
        assert_eq!(k.text, "Aa");
    }

    #[test]
    fn page_buttons_type_a_space_and_delete() {
        let mut k = Keyboard::new("ab");
        assert_eq!(k.on_key(Key::RightNext), KeyboardEvent::Changed);
        assert_eq!(k.on_key(Key::LeftNext), KeyboardEvent::Changed);
        assert_eq!(k.text, "ab  ");
        press(&mut k, &[Key::LeftPrev, Key::RightPrev, Key::RightPrev]);
        assert_eq!(k.text, "a");
        press(&mut k, &[Key::LeftPrev]);
        assert_eq!(k.on_key(Key::LeftPrev), KeyboardEvent::None);
    }

    #[test]
    fn capitals_come_by_themselves() {
        let mut k = Keyboard::with_caps("", Caps::Words);
        press(&mut k, &[Key::Select, Key::Select, Key::RightNext, Key::Select, Key::Select]);
        assert_eq!(k.text, "Qq Qq");
        let mut k = Keyboard::with_caps("", Caps::First);
        press(&mut k, &[Key::Select, Key::RightNext, Key::Select]);
        assert_eq!(k.text, "Q q");
        // Deleted down to nothing: a capital again. Shift still works by hand.
        press(&mut k, &[Key::LeftPrev, Key::LeftPrev, Key::LeftPrev, Key::Select]);
        assert_eq!(k.text, "Q");
        assert!(!Keyboard::with_caps("milk", Caps::First).shift);
    }

    #[test]
    fn wrap_and_bottom_row() {
        let mut k = Keyboard::new("");
        k.on_key(Key::Left);
        k.on_key(Key::Select);
        assert_eq!(k.text, "p");
        // Up from row 1 reaches row 0; Up again wraps to the bottom row (Shift), Down wraps back.
        let mut k = Keyboard::new("");
        press(&mut k, &[Key::Up, Key::Up, Key::Down, Key::Select]);
        assert_eq!(k.text, "1");
        // Bottom row Left wraps from Shift to Done.
        let mut k = Keyboard::new("");
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Left]);
        assert_eq!(k.on_key(Key::Select), KeyboardEvent::Done);
    }

    #[test]
    fn vertical_moves_are_nearest_column_and_stable() {
        for col in 0..10usize {
            let mut k = Keyboard::new("");
            k.row = 0;
            k.col = col;
            press(&mut k, &[Key::Up, Key::Down]);
            assert_eq!(k.row, 0);
            press(&mut k, &[Key::Up, Key::Up]);
            assert_eq!(k.row, 3);
            assert!((k.col as i32 - col as i32).abs() <= 1, "col {col} -> {}", k.col);
        }
        for key in 0..5usize {
            let mut k = Keyboard::new("");
            k.row = 4;
            k.col = key;
            press(&mut k, &[Key::Up, Key::Down]);
            assert_eq!((k.row, k.col), (4, key));
        }
    }

    #[test]
    fn shift_only_consumed_by_letters() {
        let mut k = Keyboard::new("");
        // Shift, then up to the digit row (col 0) and type "1", then down to q and type.
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Select, Key::Up, Key::Up, Key::Up, Key::Up, Key::Select, Key::Down, Key::Select]);
        assert_eq!(k.text, "1Q");
    }

    #[test]
    fn delete_on_empty_and_long_initial() {
        let mut k = Keyboard::new("");
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Right, Key::Right, Key::Right]);
        assert_eq!(k.on_key(Key::Select), KeyboardEvent::None);
        assert_eq!(k.text, "");
        let k = Keyboard::new(&"é".repeat(130));
        assert_eq!(k.text.chars().count(), 120);
        let mut c = Canvas::new(600, 800);
        k.draw(&mut c, &Fonts::embedded(), Rect { x: 0, y: 100, w: 600, h: KEYBOARD_H }, 8);
    }

    #[test]
    fn tiny_areas_do_not_panic_or_overflow() {
        let f = Fonts::embedded();
        let k = Keyboard::new("abc");
        let mut c = Canvas::new(600, 800);
        k.draw(&mut c, &f, Rect { x: 0, y: 100, w: 600, h: 10 }, 8);
        k.draw(&mut c, &f, Rect { x: 0, y: 100, w: 600, h: 0 }, 8);
        // Room for the field and two key rows only: nothing below the area.
        let mut c = Canvas::new(600, 800);
        k.draw(&mut c, &f, Rect { x: 0, y: 100, w: 600, h: 200 }, 8);
        for y in 300..800 {
            for x in 0..600 {
                assert_eq!(c.frame.get(x, y), 255);
            }
        }
    }

    #[test]
    fn draws_at_every_width_without_panic() {
        let f = Fonts::embedded();
        let k = Keyboard::new(&"abc ".repeat(30));
        for w in (0..=600).step_by(7).chain([599, 600]) {
            let mut c = Canvas::new(600, 800);
            k.draw(&mut c, &f, Rect { x: 0, y: 100, w, h: KEYBOARD_H }, 8);
            let mut c = Canvas::new(600, 800);
            k.draw(&mut c, &f, Rect { x: 590, y: 100, w, h: KEYBOARD_H }, 8);
        }
    }

    #[test]
    fn backspace_done_cancel() {
        let mut k = Keyboard::new("ab");
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Right, Key::Right, Key::Right, Key::Select]);
        assert_eq!(k.text, "a");
        assert_eq!(k.on_key(Key::Menu), KeyboardEvent::Done);
        assert_eq!(Keyboard::new("x").on_key(Key::Back), KeyboardEvent::Cancel);
        let mut k = Keyboard::new("x");
        assert_eq!(k.on_key(Key::Back), KeyboardEvent::Cancel);
        assert_eq!(k.text, "x");
        assert_eq!(k.on_key(Key::Home), KeyboardEvent::None);
    }

    #[test]
    fn done_key_returns_done() {
        let mut k = Keyboard::new("");
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Left]);
        assert_eq!(k.on_key(Key::Select), KeyboardEvent::Done);
    }

    #[test]
    fn accents_and_arabic_letters_are_one_page_away() {
        let mut k = Keyboard::with_caps("", Caps::First);
        k.on_key(Key::Keyboard);
        k.on_key(Key::Keyboard);
        k.on_key(Key::Select);
        assert_eq!(k.text, "È", "Shift works there too");
        k.on_key(Key::Keyboard);
        assert_eq!(k.page(), &LETTERS);
        crate::set_language(Language::Arabic);
        let mut k = Keyboard::with_caps("", Caps::First);
        k.on_key(Key::Select);
        // The shell has already turned the keys: this is the right-hand side.
        k.on_key(Key::Left);
        k.on_key(Key::Select);
        assert_eq!(k.text, "جد");
        assert_eq!(Keyboard::new("").page(), &LETTERS, "a password starts with Latin letters");
        crate::set_language(Language::English);
        for page in LATIN_PAGES.iter().chain(&ARABIC_PAGES) {
            assert!(page.0.iter().all(|row| row.chars().count() == 10));
        }
    }

    #[test]
    fn symbols_page_and_cap() {
        let mut k = Keyboard::new(&"x".repeat(120));
        assert_eq!(k.on_key(Key::Select), KeyboardEvent::None);
        assert_eq!(k.text.len(), 120);
        let mut k = Keyboard::new("");
        assert_eq!(k.on_key(Key::Keyboard), KeyboardEvent::Changed);
        k.on_key(Key::Select);
        assert_eq!(k.text, "!");
        assert!(k.text.chars().all(|c| c.is_ascii_graphic() || c == ' '));
        // Shift does nothing on the symbols page.
        press(&mut k, &[Key::Down, Key::Down, Key::Down, Key::Select]);
        assert_eq!(k.text, "!");
    }
}
