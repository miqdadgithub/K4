//! Text rendering in the font the owner chose. A letter it lacks comes from Noto Sans, then
//! from KOReader's fonts (Greek, Cyrillic, Chinese, Japanese, Korean). Arabic, in Noto Sans
//! Arabic, is joined and turned right to left by `rtl`.
//!
//! Blending rule: for a pixel with glyph coverage `c` (0..=255), `a = (c/255)^g` with
//! `g = 1.0 + (5 - darkness) * 0.12` (darkness clamped to 0..=10), and the pixel becomes
//! `existing + (ink - existing) * a`. Higher darkness means a smaller exponent, so partial
//! coverage gets more ink. Over white this is exactly `coverage_to_grey`.
use crate::face::{Bitmap, Face};
use crate::rtl;
use crate::Canvas;
use k4_platform::{map_file, Rect};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Bold,
    /// Every letter equally wide, whatever font is chosen (code, drawings made of letters).
    Code,
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub weight: Weight,
    pub size: f32,
    /// Ink grey: 0 = black text, 255 = white text (on a dark fill).
    pub grey: u8,
}

/// The fonts the owner can choose from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    Sans,
    Serif,
    /// Geist Pixel, made of squares.
    Pixel,
    /// Departure Mono, like an old terminal.
    Terminal,
}

impl Family {
    pub const ALL: [Family; 4] = [Family::Sans, Family::Serif, Family::Pixel, Family::Terminal];

    /// The font's own name, also its name in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Family::Sans => "Noto Sans",
            Family::Serif => "Noto Serif",
            Family::Pixel => "Geist Pixel",
            Family::Terminal => "Departure Mono",
        }
    }

    /// Unknown names mean the default.
    pub fn parse(name: &str) -> Family {
        Family::ALL.into_iter().find(|f| f.name() == name).unwrap_or_default()
    }

    /// Its file for normal and for bold text; one file for both is made bolder here.
    fn files(self) -> [usize; 2] {
        match self {
            Family::Sans => [0, 1],
            Family::Serif => [2, 3],
            Family::Pixel => [4, 4],
            Family::Terminal => [5, 5],
        }
    }
}

const FILES: [&[u8]; 10] = [
    include_bytes!("../fonts/NotoSans-Medium.ttf"),
    include_bytes!("../fonts/NotoSans-Bold.ttf"),
    include_bytes!("../fonts/NotoSerif-Medium.ttf"),
    include_bytes!("../fonts/NotoSerif-Bold.ttf"),
    include_bytes!("../fonts/GeistPixel-Square.ttf"),
    include_bytes!("../fonts/DepartureMono-Regular.ttf"),
    include_bytes!("../fonts/NotoSansMono-Medium.ttf"),
    include_bytes!("../fonts/NotoSansArabic-Medium.ttf"),
    include_bytes!("../fonts/NotoSansArabic-Bold.ttf"),
    include_bytes!("../fonts/NotoSansSymbols2-Chess.ttf"),
];
const CODE: usize = 6;
const ARABIC: usize = 7;
const CHESS: usize = 9;
/// Files of KOReader's font folder, tried for letters none of ours has.
const LIBRARY: [&str; 2] = ["noto/NotoSans-Regular.ttf", "noto/NotoSansCJKsc-Regular.otf"];

/// Letters kept ready; a long Chinese text would otherwise fill the memory.
const CACHED: usize = 4000;

/// Latin letters with their accents.
const LATIN: usize = 0x180;

type GlyphKey = (char, Weight, u32);

struct Glyph {
    advance: f32,
    /// Built when it is first drawn: much text is only measured.
    bitmap: OnceCell<Bitmap>,
}

pub struct Fonts {
    family: Cell<Family>,
    /// `FILES`, then `LIBRARY`: each read when its first letter is needed.
    faces: [OnceCell<Option<Face>>; FILES.len() + LIBRARY.len()],
    library: RefCell<PathBuf>,
    cache: RefCell<HashMap<GlyphKey, Glyph>>,
    /// The widths of the first letters of Unicode, for each style in use.
    widths: RefCell<Vec<((Weight, u32), [f32; LATIN])>>,
    shades: RefCell<Shades>,
}

/// `alpha` of every coverage at one darkness: `powf` for each pixel is slow on the Kindle.
struct Shades {
    darkness: u8,
    alpha: [f32; 256],
}

impl Shades {
    fn new(darkness: u8) -> Shades {
        Shades { darkness, alpha: std::array::from_fn(|c| alpha(c as u8, darkness)) }
    }
}

fn alpha(coverage: u8, darkness: u8) -> f32 {
    let d = darkness.min(10) as f32;
    let a = (coverage as f32 / 255.0).powf(1.0 + (5.0 - d) * 0.12);
    if d <= 6.0 {
        return a;
    }
    // Contrast stretch above 6: thin grey edges go dark and stems solid, because the
    // panel renders light anti-aliased stems too pale. (a - t) / (1 - 2t) clips both ends; `max(a)` keeps faint fringes from losing ink.
    let t = (d - 6.0) * 0.05;
    (((a - t) / (1.0 - 2.0 * t)).clamp(0.0, 1.0)).max(a)
}

/// A part of a text that stays on one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece<'a> {
    /// Empty: only the space at the end of the text.
    pub text: &'a str,
    pub space: bool,
    /// A line may end before it.
    pub breaks: bool,
}

/// `text` cut where a line may end: at spaces, and between Chinese or Japanese letters.
pub fn pieces(text: &str) -> impl Iterator<Item = Piece<'_>> {
    const NOT_FIRST: &str = "、。，．・！？：；）」』】〉》〕ーぁぃぅぇぉっゃゅょァィゥェォッャュョ々.,!?:;)]%";
    const NOT_LAST: &str = "（「『【〈《〔([";
    let wide = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}');
    let mut rest = text;
    let mut start = true;
    std::iter::from_fn(move || {
        let word = rest.trim_start();
        let space = word.len() < rest.len();
        if rest.is_empty() {
            return None;
        }
        let mut before = None;
        let end = word.char_indices().find(|&(_, c)| {
            let cut = c.is_whitespace() || before.is_some_and(|b| (wide(b) || wide(c)) && !NOT_FIRST.contains(c) && !NOT_LAST.contains(b));
            before = Some(c);
            cut
        });
        let (piece, after) = word.split_at(end.map_or(word.len(), |(i, _)| i));
        rest = after;
        Some(Piece { text: piece, space, breaks: space || !std::mem::take(&mut start) })
    })
}

/// Grey of a pixel with `coverage` of `ink` over white.
pub fn coverage_to_grey(coverage: u8, ink: u8, darkness: u8) -> u8 {
    let v = 255.0 + (ink as f32 - 255.0) * alpha(coverage, darkness);
    v.round().clamp(0.0, 255.0) as u8
}

impl Fonts {
    pub fn embedded() -> Fonts {
        Fonts {
            family: Cell::default(),
            faces: std::array::from_fn(|_| OnceCell::new()),
            library: RefCell::default(),
            cache: RefCell::new(HashMap::new()),
            widths: RefCell::default(),
            shades: RefCell::new(Shades::new(10)),
        }
    }

    /// Letters that none of our fonts has come from KOReader's `fonts` folder.
    pub fn set_library(&self, koreader_fonts: PathBuf) {
        self.library.replace(koreader_fonts);
    }

    pub fn set_family(&self, family: Family) {
        if self.family.replace(family) != family {
            self.cache.borrow_mut().clear();
            self.widths.borrow_mut().clear();
        }
    }

    fn face(&self, i: usize) -> Option<&Face> {
        let load = || match FILES.get(i) {
            Some(file) => Face::parse(file),
            None => Face::parse(map_file(&self.library.borrow().join(LIBRARY[i - FILES.len()])).ok()?),
        };
        self.faces[i].get_or_init(load).as_ref()
    }

    /// The font for `c`, and whether to make its strokes bolder; `None` if no font has it.
    fn pick(&self, weight: Weight, c: char) -> Option<(&Face, bool)> {
        let bold = weight == Weight::Bold;
        if rtl::arabic(c) {
            return self.face(ARABIC + bold as usize).map(|f| (f, false));
        }
        let own = self.family.get().files();
        let first = if weight == Weight::Code { CODE } else { own[bold as usize] };
        // The font for code also has arrows, ticks and lines for drawings; the last one is chess pieces.
        let ours = [(first, bold && own[0] == own[1]), (bold as usize, false), (CODE, bold), (CHESS, false)];
        let theirs = (FILES.len()..self.faces.len()).map(|i| (i, bold));
        ours.into_iter().chain(theirs).find_map(|(i, bolder)| self.face(i).filter(|f| f.has(c)).map(|f| (f, bolder)))
    }

    /// Runs `f` on the letter, from the cache or read from its font. The few marks that no
    /// font has (`↻`) are drawn here.
    fn glyph<R>(&self, style: &TextStyle, c: char, f: impl FnOnce(&Glyph) -> R) -> R {
        let mut cache = self.cache.borrow_mut();
        if cache.len() > CACHED {
            cache.clear();
        }
        f(cache.entry((c, style.weight, style.size.to_bits())).or_insert_with(|| {
            let advance = match self.pick(style.weight, c) {
                Some((face, _)) => face.advance(c, style.size),
                None if c == REPEAT_MARK => repeat_advance(style.size),
                None => self.face(0).map_or(0.0, |f| f.advance(c, style.size)),
            };
            Glyph { advance, bitmap: OnceCell::new() }
        }))
    }

    fn rasterize(&self, style: &TextStyle, c: char) -> Bitmap {
        match self.pick(style.weight, c) {
            Some((face, true)) => face.draw(c, style.size).bolder((style.size / 24.0).round().max(1.0) as usize),
            Some((face, false)) => face.draw(c, style.size),
            None if c == REPEAT_MARK => repeat_glyph(style.size, style.weight == Weight::Bold),
            None => self.face(0).map_or_else(Bitmap::default, |f| f.draw(c, style.size)),
        }
    }

    /// `width` of a text of plain Latin letters, from a table: laying out a long text asks for
    /// a million of them.
    fn latin_width(&self, style: &TextStyle, text: &str) -> Option<f32> {
        let key = (style.weight, style.size.to_bits());
        let mut tables = self.widths.borrow_mut();
        let i = tables.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
            if tables.len() >= 16 {
                tables.clear();
            }
            tables.push((key, [f32::NAN; LATIN]));
            tables.len() - 1
        });
        let table = &mut tables[i].1;
        let mut sum = 0.0;
        for c in text.chars() {
            let w = table.get_mut(c as usize)?;
            if w.is_nan() {
                *w = self.glyph(style, c, |g| g.advance);
            }
            sum += *w;
        }
        Some(sum)
    }

    /// Advance width, not rounded.
    pub fn width(&self, style: &TextStyle, text: &str) -> f32 {
        if let Some(w) = self.latin_width(style, text) {
            return w;
        }
        rtl::visual(text).chars().map(|c| self.glyph(style, c, |g| g.advance)).sum()
    }

    /// True if there is a font that can draw `c`.
    pub fn has_glyph(&self, c: char) -> bool {
        rtl::known(c) || self.pick(Weight::Regular, c).is_some()
    }

    /// `text` broken at spaces (Chinese and Japanese: between letters) into lines of at most `max_w` pixels, at most `max_lines` of
    /// them: the last one holds the rest (drawn with `draw_fit`, it is cut with `…`). A word
    /// wider than `max_w` stays whole on its line.
    pub fn wrap(&self, style: &TextStyle, text: &str, max_w: i32, max_lines: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for p in pieces(text).filter(|p| !p.text.is_empty()) {
            let full = lines.len() >= max_lines;
            let space = if p.space { " " } else { "" };
            match lines.last_mut() {
                Some(line) if full || self.measure(style, &format!("{line}{space}{}", p.text)) <= max_w => {
                    line.push_str(space);
                    line.push_str(p.text);
                }
                _ => lines.push(p.text.to_string()),
            }
        }
        lines
    }

    /// Advance width in pixels.
    pub fn measure(&self, style: &TextStyle, text: &str) -> i32 {
        self.width(style, text).round() as i32
    }

    /// Draws `text` with its left edge at `x` and baseline at `baseline`; nothing is
    /// drawn at or beyond `clip_x` (exclusive). Returns the measured width. On a mirrored
    /// canvas the text stands at the mirrored place, itself unmirrored.
    fn run(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, text: &str, darkness: u8, clip_x: i32) -> i32 {
        let text = rtl::visual(text);
        let width: f32 = text.chars().map(|c| self.glyph(style, c, |g| g.advance)).sum();
        let (x, clip) = match canvas.mirrored {
            true => {
                let w = canvas.frame.width as i32;
                (w - x - width.round() as i32, w.saturating_sub(clip_x)..i32::MAX)
            }
            false => (x, i32::MIN..clip_x),
        };
        let mut pen = x as f32;
        let mut touched: Option<Rect> = None;
        let mut shades = self.shades.borrow_mut();
        if shades.darkness != darkness {
            *shades = Shades::new(darkness);
        }
        for c in text.chars() {
            pen += self.glyph(style, c, |g| {
                let m = g.bitmap.get_or_init(|| self.rasterize(style, c));
                let gx = (pen.round() as i32).saturating_add(m.xmin);
                let gy = baseline.saturating_sub(m.height as i32).saturating_sub(m.ymin);
                for (row, line) in m.coverage.chunks_exact(m.width.max(1)).enumerate() {
                    for (col, &cov) in line.iter().enumerate() {
                        let px = gx.saturating_add(col as i32);
                        if cov != 0 && clip.contains(&px) {
                            canvas.blend_seen(px, gy.saturating_add(row as i32), style.grey, shades.alpha[cov as usize]);
                        }
                    }
                }
                if m.width > 0 && m.height > 0 {
                    let left = gx.max(clip.start);
                    let r = Rect { x: left, y: gy, w: gx.saturating_add(m.width as i32).min(clip.end).saturating_sub(left), h: m.height as i32 };
                    if r.w > 0 {
                        touched = Some(touched.map_or(r, |t| t.union(r)));
                    }
                }
                g.advance
            });
        }
        if let Some(r) = touched {
            canvas.mark_seen(r);
        }
        width.round() as i32
    }

    /// Draws text; returns the width drawn (equal to `measure`).
    pub fn draw(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, text: &str, darkness: u8) -> i32 {
        self.run(canvas, style, x, baseline, text, darkness, i32::MAX)
    }

    /// Draws text within `max_w` pixels, cutting with `…` if it does not fit. Nothing is
    /// drawn at or beyond `x + max_w`. Returns the width drawn (0 if even `…` won't fit).
    pub fn draw_fit(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, max_w: i32, text: &str, darkness: u8) -> i32 {
        let clip = x.saturating_add(max_w);
        if self.measure(style, text) <= max_w {
            return self.run(canvas, style, x, baseline, text, darkness, clip);
        }
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        for &end in ends.iter().rev() {
            let mut s = text[..end].to_string();
            s.push('…');
            if self.measure(style, &s) <= max_w {
                return self.run(canvas, style, x, baseline, &s, darkness, clip);
            }
        }
        0
    }
}

/// U+21BB CLOCKWISE OPEN CIRCLE ARROW, the "repeats" mark; not in Noto Sans.
const REPEAT_MARK: char = '\u{21bb}';

/// Side of the `↻` bitmap in pixels: a ring about cap height plus a pixel each side.
fn repeat_box(size: f32) -> usize {
    (size * 0.66).round().max(6.0) as usize + 2
}

/// Advance of `↻`, computed without building the glyph (measuring is frequent; the
/// bitmap is built once per size and kept in the glyph cache).
fn repeat_advance(size: f32) -> f32 {
    repeat_box(size) as f32 + size * 0.12
}

#[cfg(test)]
thread_local! {
    /// How many times `repeat_glyph` built a bitmap on this thread.
    static REPEAT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A clockwise open circle arrow about cap height, standing on the baseline: a ring open
/// at the top with an arrowhead on its upper-left end. Coverage by 4×4 supersampling.
fn repeat_glyph(size: f32, bold: bool) -> Bitmap {
    use std::f32::consts::PI;
    #[cfg(test)]
    REPEAT_BUILDS.with(|n| n.set(n.get() + 1));
    let d = repeat_box(size) as f32 - 2.0;
    let stroke = (size * if bold { 0.11 } else { 0.08 }).max(1.2);
    let n = repeat_box(size);
    let centre = n as f32 / 2.0;
    let r = d / 2.0 - stroke * 1.2;
    // The arc runs clockwise (y down) from just right of the top round to just left of it.
    let (start, end) = (-PI / 2.0 + 0.45, -PI / 2.0 - 0.75 + 2.0 * PI);
    let (ex, ey) = (centre + r * end.cos(), centre + r * end.sin());
    let (tx, ty) = (-end.sin(), end.cos());
    let (nx, ny) = (end.cos(), end.sin());
    let h = stroke * 2.4;
    let tri = [(ex + tx * h, ey + ty * h), (ex + nx * h, ey + ny * h), (ex - nx * h, ey - ny * h)];
    let in_tri = |px: f32, py: f32| {
        let side = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        let s = [side(tri[0], tri[1]), side(tri[1], tri[2]), side(tri[2], tri[0])];
        s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0)
    };
    let mut bitmap = vec![0u8; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let (dx, dy) = (px - centre, py - centre);
                    let mut a = dy.atan2(dx);
                    if a < start {
                        a += 2.0 * PI;
                    }
                    let on_ring = ((dx * dx + dy * dy).sqrt() - r).abs() <= stroke / 2.0 && a <= end;
                    if on_ring || in_tri(px, py) {
                        hits += 1;
                    }
                }
            }
            bitmap[y * n + x] = (hits * 255 / 16) as u8;
        }
    }
    Bitmap { xmin: (size * 0.06).round() as i32, ymin: -1, width: n, height: n, coverage: bitmap }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg() -> TextStyle {
        TextStyle { weight: Weight::Regular, size: 20.0, grey: 0 }
    }

    #[test]
    fn measure_grows_with_text() {
        let f = Fonts::embedded();
        assert!(f.measure(&reg(), "REVIVE") > f.measure(&reg(), "REV"));
    }

    #[test]
    fn has_glyph_knows_latin_and_arabic() {
        let f = Fonts::embedded();
        assert!("Les Misérables · Œuvre – ½".chars().all(|c| f.has_glyph(c)));
        assert!("كتاب الأدب، ١٢ گ".chars().filter(|c| *c != ' ').all(|c| f.has_glyph(c)));
        assert!(!f.has_glyph('書'));
    }

    #[test]
    fn letters_none_of_ours_has_come_from_the_library() {
        let dir = std::env::temp_dir().join(format!("revive-library-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("noto")).unwrap();
        std::fs::write(dir.join(LIBRARY[0]), include_bytes!("../tests/omega.ttf")).unwrap();
        assert!(!Fonts::embedded().has_glyph('Ω'));
        let f = Fonts::embedded();
        f.set_library(dir.clone());
        assert!(f.has_glyph('Ω') && !f.has_glyph('書'));
        assert!(f.measure(&reg(), "Ω") > 10);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_family_draws_european_text_and_has_a_bold() {
        let f = Fonts::embedded();
        let ink = |weight| {
            let mut c = Canvas::new(300, 40);
            f.draw(&mut c, &TextStyle { weight, ..reg() }, 4, 30, "Perché è così? Œuvre", 6);
            c.frame.pixels.iter().map(|&p| 255 - p as u32).sum::<u32>()
        };
        let mut seen = Vec::new();
        for family in Family::ALL {
            f.set_family(family);
            assert_eq!(Family::parse(family.name()), family);
            let face = f.face(family.files()[0]).unwrap();
            assert!("ÀàÇçÈéÎïÑñÖöŒœÜüßŞşĞğŁłŘř…–—‹›«»·°€−“”".chars().all(|c| face.has(c)), "{}", family.name());
            assert!(ink(Weight::Bold) > ink(Weight::Regular) * 11 / 10, "{}", family.name());
            assert!(!seen.contains(&ink(Weight::Regular)), "a font of its own");
            seen.push(ink(Weight::Regular));
        }
        assert_eq!(Family::parse("Comic Sans"), Family::Sans);
    }

    #[test]
    fn mirrored_text_stands_at_the_other_side_and_still_reads() {
        let f = Fonts::embedded();
        let (mut plain, mut mirrored) = (Canvas::new(300, 40), Canvas::new(300, 40));
        mirrored.mirrored = true;
        let w = f.draw(&mut plain, &reg(), 300 - 10 - f.measure(&reg(), "Tasks 12"), 30, "Tasks 12", 6);
        assert_eq!(f.draw_fit(&mut mirrored, &reg(), 10, 30, 200, "Tasks 12", 6), w);
        assert!(plain.frame.pixels == mirrored.frame.pixels);
        assert_eq!(plain.take_dirty(), mirrored.take_dirty());
    }

    #[test]
    fn wrap_breaks_at_spaces_and_leaves_the_rest_on_the_last_line() {
        let f = Fonts::embedded();
        let s = reg();
        let w = f.measure(&s, "Crime and");
        assert_eq!(f.wrap(&s, "Crime and Punishment", w, 3), ["Crime and", "Punishment"]);
        assert_eq!(f.wrap(&s, "Crime and Punishment", 10_000, 3), ["Crime and Punishment"]);
        let lines = f.wrap(&s, "one two three four five six seven", f.measure(&s, "one two"), 2);
        assert_eq!(lines[0], "one two");
        assert_eq!(lines[1], "three four five six seven", "draw_fit cuts it with …");
        assert!(f.wrap(&s, "   ", 100, 3).is_empty());
        assert_eq!(f.wrap(&s, "Supercalifragilistic", 20, 3), ["Supercalifragilistic"], "a long word stays whole");
    }

    #[test]
    fn pieces_keep_spaces_between_looks_and_break_chinese_anywhere() {
        let cut = |t| pieces(t).map(|p| (p.text, p.space, p.breaks)).collect::<Vec<_>>();
        assert_eq!(cut("a word "), [("a", false, false), ("word", true, true), ("", true, true)]);
        assert_eq!(cut(" x"), [("x", true, true)]);
        assert_eq!(cut("我读书。好"), [("我", false, false), ("读", false, true), ("书。", false, true), ("好", false, true)]);
        assert_eq!(cut(""), []);
    }

    #[test]
    fn bold_is_wider() {
        let f = Fonts::embedded();
        let bold = TextStyle { weight: Weight::Bold, ..reg() };
        assert!(f.measure(&bold, "Calendar") > f.measure(&reg(), "Calendar"));
    }

    #[test]
    fn draw_fit_never_exceeds_box() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(600, 100);
        let w = f.draw_fit(&mut c, &reg(), 10, 50, 120, "A very long event title that cannot fit", 6);
        assert!(w <= 120 && w > 0);
        for y in 0..100 {
            for x in 131..600 {
                assert_eq!(c.frame.get(x, y), 255);
            }
        }
    }

    #[test]
    fn draw_fit_keeps_short_text_whole() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(600, 100);
        let full = f.measure(&reg(), "Tasks");
        assert_eq!(f.draw_fit(&mut c, &reg(), 0, 50, 300, "Tasks", 6), full);
        assert_eq!(f.draw(&mut c, &reg(), 0, 50, "Tasks", 6), full);
    }

    #[test]
    fn draw_fit_tiny_box_draws_nothing() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(100, 100);
        assert_eq!(f.draw_fit(&mut c, &reg(), 10, 50, 2, "Hello", 6), 0);
        assert!(c.take_dirty().is_none());
    }

    #[test]
    fn draw_fit_extreme_boxes_do_not_panic() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(100, 100);
        for max_w in [-5, 0, 1, 2, 5] {
            f.draw_fit(&mut c, &reg(), 10, 50, max_w, "Hello world", 6);
            f.draw_fit(&mut c, &reg(), -50, 50, max_w, "Hello world", 6);
        }
        f.draw(&mut c, &reg(), -200, 50, "Hello world", 6);
    }

    #[test]
    fn draw_marks_dirty_and_inks() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(200, 100);
        f.draw(&mut c, &reg(), 10, 50, "Hi", 6);
        assert!(c.take_dirty().is_some());
        assert!(c.frame.pixels.iter().any(|&p| p < 64));
    }

    #[test]
    fn white_text_on_black() {
        let f = Fonts::embedded();
        let mut c = Canvas::new(200, 100);
        c.fill_rect(Rect { x: 0, y: 0, w: 200, h: 100 }, 0);
        f.draw(&mut c, &TextStyle { grey: 255, ..reg() }, 10, 50, "Hi", 6);
        assert!(c.frame.pixels.iter().any(|&p| p > 192));
    }

    #[test]
    fn repeat_mark_is_drawn_without_the_font() {
        // Noto Sans has no U+21BB; it is drawn as a circle arrow, not the missing-glyph box.
        let f = Fonts::embedded();
        let style = TextStyle { size: 40.0, ..reg() };
        for weight in [Weight::Regular, Weight::Bold] {
            let style = TextStyle { weight, ..style };
            let mut c = Canvas::new(100, 100);
            let w = f.draw(&mut c, &style, 20, 70, "↻", 6);
            assert!(w > 15 && w < 45, "{w}");
            let ink: Vec<(u32, u32)> =
                (0..100).flat_map(|y| (0..100).map(move |x| (x, y))).filter(|&(x, y)| c.frame.get(x, y) < 128).collect();
            assert!(ink.len() > 40);
            let (x0, x1) = (ink.iter().map(|p| p.0).min().unwrap(), ink.iter().map(|p| p.0).max().unwrap());
            let (y0, y1) = (ink.iter().map(|p| p.1).min().unwrap(), ink.iter().map(|p| p.1).max().unwrap());
            assert!(y1 <= 70 && y1 - y0 > 15, "sits on the baseline, about cap height");
            for (x, y) in [(x0, y1), (x1, y1)] {
                assert!(c.frame.get(x, y) > 200, "bottom corner ({x},{y}) is ink: a box, not a circle");
            }
        }
    }

    #[test]
    fn repeat_mark_is_built_once_per_size() {
        let f = Fonts::embedded();
        let style = TextStyle { size: 33.0, ..reg() };
        let before = REPEAT_BUILDS.with(|n| n.get());
        let mut c = Canvas::new(200, 100);
        for _ in 0..3 {
            let w = f.measure(&style, "x ↻");
            assert_eq!(f.draw(&mut c, &style, 10, 60, "x ↻", 6), w);
            assert!(f.draw_fit(&mut c, &style, 10, 60, 40, "x ↻ x ↻", 6) <= 40);
        }
        assert_eq!(REPEAT_BUILDS.with(|n| n.get()) - before, 1);
    }

    #[test]
    fn alpha_is_monotonic_in_darkness_and_coverage() {
        for c in [1u8, 40, 128, 200, 254] {
            for d in 0..10u8 {
                assert!(alpha(c, d + 1) >= alpha(c, d), "c={c} d={d}");
            }
        }
        for d in 0..=10u8 {
            for c in 0..255u8 {
                assert!(alpha(c + 1, d) >= alpha(c, d), "c={c} d={d}");
            }
        }
    }

    #[test]
    fn alpha_endpoints_hold_at_every_darkness() {
        for d in 0..=12u8 {
            assert_eq!(alpha(255, d), 1.0);
            assert_eq!(alpha(0, d), 0.0);
            assert_eq!(coverage_to_grey(255, 0, d), 0);
            assert_eq!(coverage_to_grey(0, 0, d), 255);
        }
    }

    #[test]
    fn max_darkness_makes_half_coverage_nearly_black() {
        assert!(coverage_to_grey(128, 0, 10) <= 40, "{}", coverage_to_grey(128, 0, 10));
        assert!(coverage_to_grey(128, 0, 9) <= 70, "{}", coverage_to_grey(128, 0, 9));
    }

    #[test]
    fn darkness_up_to_six_is_the_plain_gamma() {
        let g = 1.0 + (5.0 - 6.0f32) * 0.12;
        assert!((alpha(128, 6) - (128.0f32 / 255.0).powf(g)).abs() < 1e-6);
    }

    #[test]
    fn darkness_increases_ink() {
        assert!(coverage_to_grey(128, 0, 8) < coverage_to_grey(128, 0, 2));
        assert_eq!(coverage_to_grey(255, 0, 6), 0);
        assert_eq!(coverage_to_grey(0, 0, 6), 255);
    }

    /// The kept shades follow the darkness, whichever one was used last.
    #[test] fn a_new_darkness_changes_the_shades() {
        let draw = |f: &Fonts, dark| {
            let mut c = Canvas::new(200, 40);
            f.draw(&mut c, &TextStyle { weight: Weight::Regular, size: 24.0, grey: 0 }, 4, 30, "Aegis 14:32", dark);
            c.frame.pixels
        };
        let used = Fonts::embedded();
        for dark in [10, 0, 5, 10] {
            assert!(draw(&used, dark) == draw(&Fonts::embedded(), dark), "darkness {dark}");
        }
        assert!(draw(&used, 0) != draw(&used, 10));
    }
}
