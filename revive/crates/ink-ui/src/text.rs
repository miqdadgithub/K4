//! Text rendering with the embedded Noto Sans (Regular and Bold).
//!
//! Blending rule: for a pixel with glyph coverage `c` (0..=255), `a = (c/255)^g` with
//! `g = 1.0 + (5 - darkness) * 0.12` (darkness clamped to 0..=10), and the pixel becomes
//! `existing + (ink - existing) * a`. Higher darkness means a smaller exponent, so partial
//! coverage gets more ink. Over white this is exactly `coverage_to_grey`.
use crate::Canvas;
use fontdue::{Font, FontSettings, Metrics};
use k4_platform::Rect;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Bold,
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub weight: Weight,
    pub size: f32,
    /// Ink grey: 0 = black text, 255 = white text (on a dark fill).
    pub grey: u8,
}

type GlyphKey = (char, Weight, u32);

pub struct Fonts {
    regular: Font,
    bold: Font,
    cache: RefCell<HashMap<GlyphKey, (Metrics, Vec<u8>)>>,
}

fn alpha(coverage: u8, darkness: u8) -> f32 {
    let g = 1.0 + (5.0 - darkness.min(10) as f32) * 0.12;
    (coverage as f32 / 255.0).powf(g)
}

/// Grey of a pixel with `coverage` of `ink` over white.
pub fn coverage_to_grey(coverage: u8, ink: u8, darkness: u8) -> u8 {
    let v = 255.0 + (ink as f32 - 255.0) * alpha(coverage, darkness);
    v.round().clamp(0.0, 255.0) as u8
}

impl Fonts {
    pub fn embedded() -> Fonts {
        let load = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("embedded font is valid");
        Fonts {
            regular: load(include_bytes!("../fonts/NotoSans-Regular.ttf")),
            bold: load(include_bytes!("../fonts/NotoSans-Bold.ttf")),
            cache: RefCell::new(HashMap::new()),
        }
    }

    fn font(&self, w: Weight) -> &Font {
        match w {
            Weight::Regular => &self.regular,
            Weight::Bold => &self.bold,
        }
    }

    fn advance(&self, style: &TextStyle, c: char, next: Option<char>) -> f32 {
        let f = self.font(style.weight);
        let mut a = f.metrics(c, style.size).advance_width;
        if let Some(n) = next {
            a += f.horizontal_kern(c, n, style.size).unwrap_or(0.0);
        }
        a
    }

    fn width_f(&self, style: &TextStyle, text: &str) -> f32 {
        let mut it = text.chars().peekable();
        let mut w = 0.0;
        while let Some(c) = it.next() {
            w += self.advance(style, c, it.peek().copied());
        }
        w
    }

    /// Advance width in pixels.
    pub fn measure(&self, style: &TextStyle, text: &str) -> i32 {
        self.width_f(style, text).round() as i32
    }

    /// Draws `text` with its left edge at `x` and baseline at `baseline`; nothing is
    /// drawn at or beyond `clip_x` (exclusive). Returns the measured width.
    fn run(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, text: &str, darkness: u8, clip_x: i32) -> i32 {
        let mut pen = x as f32;
        let mut it = text.chars().peekable();
        let mut touched: Option<Rect> = None;
        while let Some(c) = it.next() {
            let key = (c, style.weight, style.size.to_bits());
            let mut cache = self.cache.borrow_mut();
            let (m, bitmap) = cache
                .entry(key)
                .or_insert_with(|| self.font(style.weight).rasterize(c, style.size));
            let gx = (pen.round() as i32).saturating_add(m.xmin);
            let gy = baseline.saturating_sub(m.height as i32).saturating_sub(m.ymin);
            for row in 0..m.height {
                for col in 0..m.width {
                    let cov = bitmap[row * m.width + col];
                    let px = gx.saturating_add(col as i32);
                    if cov == 0 || px >= clip_x {
                        continue;
                    }
                    canvas.blend_pixel(px, gy.saturating_add(row as i32), style.grey, alpha(cov, darkness));
                }
            }
            if m.width > 0 && m.height > 0 {
                let r = Rect { x: gx, y: gy, w: (m.width as i32).min(clip_x.saturating_sub(gx)), h: m.height as i32 };
                if r.w > 0 {
                    touched = Some(touched.map_or(r, |t| t.union(r)));
                }
            }
            drop(cache);
            pen += self.advance(style, c, it.peek().copied());
        }
        if let Some(r) = touched {
            canvas.mark_dirty(r);
        }
        self.measure(style, text)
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
    fn darkness_increases_ink() {
        assert!(coverage_to_grey(128, 0, 8) < coverage_to_grey(128, 0, 2));
        assert_eq!(coverage_to_grey(255, 0, 6), 0);
        assert_eq!(coverage_to_grey(0, 0, 6), 255);
    }
}
