use k4_platform::{GrayFrame, Rect};

/// Greyscale drawing surface (0 = black, 255 = white) that tracks the dirty area.
pub struct Canvas {
    pub frame: GrayFrame,
    dirty: Option<Rect>,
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
        Canvas { frame: GrayFrame::new(w, h, 255), dirty: None }
    }

    fn bounds(&self) -> Rect {
        Rect { x: 0, y: 0, w: self.frame.width as i32, h: self.frame.height as i32 }
    }

    fn mark(&mut self, r: Rect) {
        self.dirty = Some(match self.dirty {
            Some(d) => d.union(r),
            None => r,
        });
    }

    /// Returns the area drawn since the last call and clears it.
    pub fn take_dirty(&mut self) -> Option<Rect> {
        self.dirty.take()
    }

    pub fn fill_rect(&mut self, r: Rect, grey: u8) {
        let Some(c) = r.intersect(self.bounds()) else { return };
        for y in c.y..c.y + c.h {
            for x in c.x..c.x + c.w {
                self.frame.set(x as u32, y as u32, grey);
            }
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
        let Some(c) = r.intersect(self.bounds()) else { return };
        if r.w <= 0 || r.h <= 0 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let rad = radius.clamp(0, r.w.min(r.h) / 2) as f32;
        let (sw, sg) = stroke.map(|(w, g)| (w.max(0) as f32, Some(g))).unwrap_or((0.0, None));
        let (x0, y0, x1, y1) = (r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32);
        let ir = (rad - sw).max(0.0);
        const N: u32 = 4;
        for y in c.y..c.y + c.h {
            for x in c.x..c.x + c.w {
                let (mut nf, mut ns) = (0u32, 0u32);
                for sy in 0..N {
                    for sx in 0..N {
                        let px = x as f32 + (sx as f32 + 0.5) / N as f32;
                        let py = y as f32 + (sy as f32 + 0.5) / N as f32;
                        if !in_round(px, py, x0, y0, x1, y1, rad) {
                            continue;
                        }
                        if sg.is_some() && !in_round(px, py, x0 + sw, y0 + sw, x1 - sw, y1 - sw, ir) {
                            ns += 1;
                        } else if fill.is_some() {
                            nf += 1;
                        }
                    }
                }
                if nf + ns == 0 {
                    continue;
                }
                let total = N * N;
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
    #[test] fn fill_clips_and_marks_dirty() { let mut c = Canvas::new(600, 800); c.fill_rect(Rect{x:590,y:790,w:50,h:50}, 0); assert_eq!(c.frame.get(599, 799), 0); assert_eq!(c.take_dirty(), Some(Rect{x:590,y:790,w:10,h:10})); assert_eq!(c.take_dirty(), None); }
    #[test] fn rounded_corner_is_not_filled() { let mut c = Canvas::new(100, 100); c.rounded_rect(Rect{x:0,y:0,w:100,h:100}, 14, Some(0), None); assert_eq!(c.frame.get(0, 0), 255); assert_eq!(c.frame.get(50, 50), 0); }
    #[test] fn stroke_rect_draws_inside_border_only() {
        let mut c = Canvas::new(20, 20);
        c.stroke_rect(Rect{x:2,y:2,w:10,h:10}, 2, 0);
        assert_eq!(c.frame.get(2, 2), 0); assert_eq!(c.frame.get(3, 6), 0); assert_eq!(c.frame.get(11, 11), 0);
        assert_eq!(c.frame.get(6, 6), 255); assert_eq!(c.frame.get(12, 12), 255); assert_eq!(c.frame.get(1, 1), 255);
        assert_eq!(c.take_dirty(), Some(Rect{x:2,y:2,w:10,h:10}));
    }
    #[test] fn offscreen_draw_marks_nothing() { let mut c = Canvas::new(10, 10); c.fill_rect(Rect{x:20,y:20,w:5,h:5}, 0); assert_eq!(c.take_dirty(), None); }
}
