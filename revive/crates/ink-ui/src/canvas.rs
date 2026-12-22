use k4_platform::{GrayFrame, Rect};

/// Greyscale drawing surface (0 = black, 255 = white) that tracks the dirty area.
pub struct Canvas {
    pub frame: GrayFrame,
    dirty: Option<Rect>,
    /// Everything is placed from the right instead of the left, for languages that are read
    /// that way. Text and pictures themselves stay as they are.
    pub mirrored: bool,
}

/// Is the point inside the rounded rectangle (x0,y0)-(x1,y1) with corner radius `r`?
fn in_round(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if px < x0 || px > x1 || py < y0 || py > y1 {
        return false;
    }
    let cx = if px < x0 + r { x0 + r } else if px > x1 - r { x1 - r } else { return true };
    let cy = if py < y0 + r { y0 + r } else if py > y1 - r { y1 - r } else { return true };
    let (dx, dy) = (px - cx, py - cy);
    dx * dx + dy * dy <= r * r
}

impl Canvas {
    /// A white canvas.
    pub fn new(w: u32, h: u32) -> Self {
        Canvas { frame: GrayFrame::new(w, h, 255), dirty: None, mirrored: false }
    }

    fn bounds(&self) -> Rect {
        Rect { x: 0, y: 0, w: self.frame.width as i32, h: self.frame.height as i32 }
    }

    /// Where `r` is on the screen.
    fn seen(&self, r: Rect) -> Rect {
        if self.mirrored { Rect { x: (self.frame.width as i32).saturating_sub(r.x).saturating_sub(r.w), ..r } } else { r }
    }

    fn mark(&mut self, r: Rect) {
        self.dirty = Some(match self.dirty {
            Some(d) => d.union(r),
            None => r,
        });
    }

    /// Copies `img` with its top-left corner at (`x`, `y`), clipped to the canvas.
    pub fn blit(&mut self, img: &GrayFrame, x: i32, y: i32) {
        let r = self.seen(Rect { x, y, w: img.width as i32, h: img.height as i32 });
        let x = r.x;
        let Some(c) = r.intersect(self.bounds()) else { return };
        let (iw, fw, w) = (img.width as usize, self.frame.width as usize, c.w as usize);
        for row in c.y..c.y + c.h {
            let src = (row - y) as usize * iw + (c.x - x) as usize;
            let dst = row as usize * fw + c.x as usize;
            self.frame.pixels[dst..dst + w].copy_from_slice(&img.pixels[src..src + w]);
        }
        self.mark(c);
    }

    /// Extends the dirty area (for callers that plot pixels directly).
    pub fn mark_dirty(&mut self, r: Rect) {
        self.mark_seen(self.seen(r));
    }

    pub(crate) fn mark_seen(&mut self, r: Rect) {
        if let Some(c) = r.intersect(self.bounds()) {
            self.mark(c);
        }
    }

    /// Moves the pixel at (x, y) toward `ink` by `alpha` (0..=1). Clipped to the frame;
    /// does not mark the dirty area (use `mark_dirty` once per run).
    pub fn blend_pixel(&mut self, x: i32, y: i32, ink: u8, alpha: f32) {
        self.blend_seen(self.seen(Rect { x, y, w: 1, h: 1 }).x, y, ink, alpha);
    }

    /// `blend_pixel` with `x` as it is on the screen.
    pub(crate) fn blend_seen(&mut self, x: i32, y: i32, ink: u8, alpha: f32) {
        if x < 0 || y < 0 || x >= self.frame.width as i32 || y >= self.frame.height as i32 {
            return;
        }
        let old = self.frame.get(x as u32, y as u32) as f32;
        let v = old + (ink as f32 - old) * alpha.clamp(0.0, 1.0);
        self.frame.set(x as u32, y as u32, v.round().clamp(0.0, 255.0) as u8);
    }

    /// Returns the area drawn since the last call and clears it.
    pub fn take_dirty(&mut self) -> Option<Rect> {
        self.dirty.take()
    }

    pub fn fill_rect(&mut self, r: Rect, grey: u8) {
        let Some(c) = self.seen(r).intersect(self.bounds()) else { return };
        for row in self.frame.pixels.chunks_exact_mut(self.frame.width as usize).skip(c.y as usize).take(c.h as usize) {
            row[c.x as usize..(c.x + c.w) as usize].fill(grey);
        }
        self.mark(c);
    }

    /// Border of `width` pixels drawn inside `r`.
    pub fn stroke_rect(&mut self, r: Rect, width: i32, grey: u8) {
        let w = width.min(r.w / 2).min(r.h / 2).max(0);
        if w == 0 || r.w <= 0 || r.h <= 0 {
            return;
        }
        self.fill_rect(Rect { x: r.x, y: r.y, w: r.w, h: w }, grey);
        self.fill_rect(Rect { x: r.x, y: r.y + r.h - w, w: r.w, h: w }, grey);
        self.fill_rect(Rect { x: r.x, y: r.y + w, w, h: r.h - 2 * w }, grey);
        self.fill_rect(Rect { x: r.x + r.w - w, y: r.y + w, w, h: r.h - 2 * w }, grey);
    }

    /// Horizontal rule: a filled bar `width` pixels tall.
    pub fn hline(&mut self, x: i32, y: i32, w: i32, width: i32, grey: u8) {
        self.fill_rect(Rect { x, y, w, h: width }, grey);
    }

    /// Rounded rectangle with optional fill and inner stroke; corners are anti-aliased
    /// by 4x4 supersampling and blended over the existing pixels.
    pub fn rounded_rect(&mut self, r: Rect, radius: i32, fill: Option<u8>, stroke: Option<(i32, u8)>) {
        let r = self.seen(r);
        let Some(c) = r.intersect(self.bounds()) else { return };
        if r.w <= 0 || r.h <= 0 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let rad = radius.clamp(0, r.w.min(r.h) / 2) as f32;
        let (sw, sg) = stroke.map(|(w, g)| (w.max(0) as f32, Some(g))).unwrap_or((0.0, None));
        let (x0, y0, x1, y1) = (r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32);
        let ir = (rad - sw).max(0.0);
        // Corner zone: pixels within this distance of two perpendicular edges can have
        // partial coverage; every other pixel is fully inside or outside each shape.
        let zone = rad.max(sw + ir);
        let class = |px: f32, py: f32| -> u8 {
            if !in_round(px, py, x0, y0, x1, y1, rad) {
                0
            } else if sg.is_some() && !in_round(px, py, x0 + sw, y0 + sw, x1 - sw, y1 - sw, ir) {
                2
            } else if fill.is_some() {
                1
            } else {
                0
            }
        };
        const N: u32 = 4;
        let total = N * N;
        for y in c.y..c.y + c.h {
            let fy = y as f32;
            let y_zone = fy < y0 + zone || fy + 1.0 > y1 - zone;
            for x in c.x..c.x + c.w {
                let fx = x as f32;
                let (nf, ns) = if y_zone && (fx < x0 + zone || fx + 1.0 > x1 - zone) {
                    let (mut nf, mut ns) = (0u32, 0u32);
                    for sy in 0..N {
                        for sx in 0..N {
                            match class(fx + (sx as f32 + 0.5) / N as f32, fy + (sy as f32 + 0.5) / N as f32) {
                                1 => nf += 1,
                                2 => ns += 1,
                                _ => {}
                            }
                        }
                    }
                    (nf, ns)
                } else {
                    match class(fx + 0.5, fy + 0.5) {
                        1 => (total, 0),
                        2 => (0, total),
                        _ => (0, 0),
                    }
                };
                if nf + ns == 0 {
                    continue;
                }
                let old = self.frame.get(x as u32, y as u32) as u32;
                let mix = old * (total - nf - ns)
                    + fill.unwrap_or(0) as u32 * nf
                    + sg.unwrap_or(0) as u32 * ns;
                self.frame.set(x as u32, y as u32, ((mix + total / 2) / total) as u8);
            }
        }
        self.mark(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blit_copies_a_frame_clipped_and_marks_it_dirty() {
        let mut c = Canvas::new(20, 20);
        let mut img = GrayFrame::new(4, 3, 0);
        img.pixels[1] = 17;
        c.blit(&img, 2, 5);
        assert_eq!((c.frame.get(2, 5), c.frame.get(3, 5), c.frame.get(5, 7), c.frame.get(6, 7), c.frame.get(2, 8)), (0, 17, 0, 255, 255));
        assert_eq!(c.take_dirty(), Some(Rect { x: 2, y: 5, w: 4, h: 3 }));
        img.pixels[5] = 34; // (1, 1): lands on (19, 0) below
        c.blit(&img, 18, -1); // partly outside: no panic
        assert_eq!((c.frame.get(19, 0), c.frame.get(19, 1)), (34, 0));
        c.blit(&img, 100, 100);
    }
    #[test] fn fill_clips_and_marks_dirty() { let mut c = Canvas::new(600, 800); c.fill_rect(Rect{x:590,y:790,w:50,h:50}, 0); assert_eq!(c.frame.get(599, 799), 0); assert_eq!(c.take_dirty(), Some(Rect{x:590,y:790,w:10,h:10})); assert_eq!(c.take_dirty(), None); }
    #[test] fn rounded_corner_is_not_filled() { let mut c = Canvas::new(100, 100); c.rounded_rect(Rect{x:0,y:0,w:100,h:100}, 14, Some(0), None); assert_eq!(c.frame.get(0, 0), 255); assert_eq!(c.frame.get(50, 50), 0); }
    #[test] fn stroke_rect_draws_inside_border_only() {
        let mut c = Canvas::new(20, 20);
        c.stroke_rect(Rect{x:2,y:2,w:10,h:10}, 2, 0);
        assert_eq!(c.frame.get(2, 2), 0); assert_eq!(c.frame.get(3, 6), 0); assert_eq!(c.frame.get(11, 11), 0);
        assert_eq!(c.frame.get(6, 6), 255); assert_eq!(c.frame.get(12, 12), 255); assert_eq!(c.frame.get(1, 1), 255);
        assert_eq!(c.take_dirty(), Some(Rect{x:2,y:2,w:10,h:10}));
    }
    #[test] fn mirrored_things_stand_on_the_other_side() {
        let (mut left, mut right) = (Canvas::new(40, 20), Canvas::new(40, 20));
        right.mirrored = true;
        let mut img = GrayFrame::new(2, 1, 0);
        img.pixels[1] = 99;
        for c in [&mut left, &mut right] {
            c.fill_rect(Rect { x: 1, y: 1, w: 3, h: 2 }, 0);
            c.rounded_rect(Rect { x: 6, y: 4, w: 9, h: 9 }, 4, Some(0), None);
            c.blend_pixel(0, 0, 0, 1.0);
        }
        for y in 0..20 {
            for x in 0..40 {
                assert_eq!(left.frame.get(x, y), right.frame.get(39 - x, y), "{x},{y}");
            }
        }
        right.take_dirty();
        right.blit(&img, 0, 19);
        assert_eq!((right.frame.get(38, 19), right.frame.get(39, 19)), (0, 99), "a picture keeps its left and right");
        assert_eq!(right.take_dirty(), Some(Rect { x: 38, y: 19, w: 2, h: 1 }));
    }
    #[test] fn offscreen_draw_marks_nothing() { let mut c = Canvas::new(10, 10); c.fill_rect(Rect{x:20,y:20,w:5,h:5}, 0); assert_eq!(c.take_dirty(), None); }

    /// Brute-force reference: supersample every pixel.
    fn reference(c: &mut Canvas, r: Rect, radius: i32, fill: Option<u8>, stroke: Option<(i32, u8)>) {
        let rad = radius.clamp(0, r.w.min(r.h) / 2) as f32;
        let (sw, sg) = stroke.map(|(w, g)| (w.max(0) as f32, Some(g))).unwrap_or((0.0, None));
        let (x0, y0, x1, y1) = (r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32);
        let ir = (rad - sw).max(0.0);
        let b = c.bounds().intersect(r).unwrap();
        for y in b.y..b.y + b.h {
            for x in b.x..b.x + b.w {
                let (mut nf, mut ns) = (0u32, 0u32);
                for sy in 0..4 { for sx in 0..4 {
                    let (px, py) = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                    if !in_round(px, py, x0, y0, x1, y1, rad) { continue; }
                    if sg.is_some() && !in_round(px, py, x0 + sw, y0 + sw, x1 - sw, y1 - sw, ir) { ns += 1; }
                    else if fill.is_some() { nf += 1; }
                } }
                let old = c.frame.get(x as u32, y as u32) as u32;
                let mix = old * (16 - nf - ns) + fill.unwrap_or(0) as u32 * nf + sg.unwrap_or(0) as u32 * ns;
                c.frame.set(x as u32, y as u32, ((mix + 8) / 16) as u8);
            }
        }
    }
    #[test] fn fast_path_matches_reference() {
        let cases: [(Rect, i32, Option<u8>, Option<(i32, u8)>); 7] = [
            (Rect{x:5,y:7,w:60,h:40}, 14, Some(30), None),
            (Rect{x:5,y:7,w:60,h:40}, 14, None, Some((2, 0))),
            (Rect{x:5,y:7,w:60,h:40}, 14, Some(200), Some((3, 10))),
            (Rect{x:-10,y:-6,w:50,h:30}, 12, Some(0), Some((2, 90))),
            (Rect{x:70,y:60,w:60,h:50}, 20, Some(0), Some((2, 128))),
            (Rect{x:2,y:2,w:20,h:20}, 40, Some(0), Some((15, 50))),
            (Rect{x:10,y:10,w:30,h:30}, 0, Some(0), Some((4, 100))),
        ];
        for (r, rad, f, s) in cases {
            let mut a = Canvas::new(100, 100); let mut b = Canvas::new(100, 100);
            a.fill_rect(Rect{x:0,y:0,w:100,h:100}, 160); b.fill_rect(Rect{x:0,y:0,w:100,h:100}, 160);
            a.rounded_rect(r, rad, f, s); reference(&mut b, r, rad, f, s);
            assert_eq!(a.frame.pixels, b.frame.pixels, "{:?} {} {:?} {:?}", r, rad, f, s);
        }
    }
    #[test] fn corner_edge_pixel_is_partially_covered() {
        let mut c = Canvas::new(100, 100);
        c.rounded_rect(Rect{x:0,y:0,w:100,h:100}, 14, Some(0), None);
        let v = c.frame.get(3, 5); assert!(v > 0 && v < 255, "{v}");
    }
    #[test] fn stroked_rounded_rect() {
        let mut c = Canvas::new(100, 100);
        c.rounded_rect(Rect{x:10,y:10,w:80,h:60}, 14, Some(255), Some((2, 0)));
        assert_eq!(c.frame.get(50, 10), 0); assert_eq!(c.frame.get(50, 11), 0);
        assert_eq!(c.frame.get(10, 40), 0); assert_eq!(c.frame.get(50, 12), 255); assert_eq!(c.frame.get(50, 40), 255);
        let v = c.frame.get(15, 15); assert!(v > 0 && v < 255, "{v}");
        let mut d = Canvas::new(40, 40);
        d.rounded_rect(Rect{x:0,y:0,w:20,h:20}, 0, Some(255), Some((15, 0)));
        assert_eq!(d.frame.get(10, 10), 0); assert_eq!(d.frame.get(19, 19), 0);
    }
}
