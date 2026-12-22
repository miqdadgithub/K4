//! Simple vector icons built from canvas primitives. Everything is drawn inside the
//! square of side `min(w, h)` centred in the given rect.
use crate::Canvas;
use k4_platform::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Books,
    Calendar,
    Tasks,
    More,
    Settings,
    Wifi,
    WifiOff,
    Battery,
    Charging,
    Cloud,
    Sun,
    Moon,
    Rain,
    Snow,
    Fog,
    Thunder,
    Folder,
    /// Recently read.
    Clock,
}

/// Square drawing area with a unit scale (1 unit = size / 28 px).
struct Ctx<'a> {
    c: &'a mut Canvas,
    x: f32,
    y: f32,
    u: f32,
    grey: u8,
}

impl Ctx<'_> {
    fn px(&self, v: f32) -> i32 {
        v.round() as i32
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let (x0, y0) = (self.px(self.x + x * self.u), self.px(self.y + y * self.u));
        let (x1, y1) = (self.px(self.x + (x + w) * self.u), self.px(self.y + (y + h) * self.u));
        Rect { x: x0, y: y0, w: (x1 - x0).max(1), h: (y1 - y0).max(1) }
    }
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let r = self.rect(x, y, w, h);
        self.c.fill_rect(r, self.grey);
    }
    fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, radius: f32) {
        let r = self.rect(x, y, w, h);
        let t = self.px(t * self.u).max(1);
        self.c.rounded_rect(r, self.px(radius * self.u), None, Some((t, self.grey)));
    }
    fn disc(&mut self, cx: f32, cy: f32, rad: f32) {
        let r = self.rect(cx - rad, cy - rad, rad * 2.0, rad * 2.0);
        let rr = r.w.min(r.h) / 2;
        self.c.rounded_rect(r, rr, Some(self.grey), None);
    }
    /// Thick line made of anti-aliased distance coverage.
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32) {
        let (ax, ay, bx, by) = (self.x + x0 * self.u, self.y + y0 * self.u, self.x + x1 * self.u, self.y + y1 * self.u);
        let half = (t * self.u / 2.0).max(0.6);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let (minx, maxx) = (ax.min(bx) - half - 1.0, ax.max(bx) + half + 1.0);
        let (miny, maxy) = (ay.min(by) - half - 1.0, ay.max(by) + half + 1.0);
        for py in miny.floor() as i32..=maxy.ceil() as i32 {
            for px in minx.floor() as i32..=maxx.ceil() as i32 {
                let (qx, qy) = (px as f32 + 0.5 - ax, py as f32 + 0.5 - ay);
                let s = if len2 > 0.0 { ((qx * dx + qy * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let d = ((qx - s * dx).powi(2) + (qy - s * dy).powi(2)).sqrt();
                let a = (half + 0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.c.blend_pixel(px, py, self.grey, a);
                }
            }
        }
    }
    /// Ring arc around (cx, cy) with radius `rad`, within +-`half_deg` of straight up.
    fn arc_up(&mut self, cx: f32, cy: f32, rad: f32, t: f32, half_deg: f32) {
        let (ox, oy, r) = (self.x + cx * self.u, self.y + cy * self.u, rad * self.u);
        let half = (t * self.u / 2.0).max(0.6);
        let lim = half_deg.to_radians();
        for py in (oy - r - half - 1.0).floor() as i32..=(oy + 1.0).ceil() as i32 {
            for px in (ox - r - half - 1.0).floor() as i32..=(ox + r + half + 1.0).ceil() as i32 {
                let (qx, qy) = (px as f32 + 0.5 - ox, py as f32 + 0.5 - oy);
                if qy > 0.0 {
                    continue;
                }
                if qx.atan2(-qy).abs() > lim {
                    continue;
                }
                let d = (qx * qx + qy * qy).sqrt();
                let a = (half + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.c.blend_pixel(px, py, self.grey, a);
                }
            }
        }
    }
    /// A crescent: a disc less a disc of about the same size up and to the right.
    fn moon(&mut self) {
        let u = self.u;
        for py in 0..(28.0 * u).ceil() as i32 {
            for px in 0..(28.0 * u).ceil() as i32 {
                let far = |cx: f32, cy: f32| ((px as f32 + 0.5 - cx * u).powi(2) + (py as f32 + 0.5 - cy * u).powi(2)).sqrt();
                let a = (11.0 * u + 0.5 - far(13.0, 15.0)).clamp(0.0, 1.0) * (far(18.5, 10.5) - 9.5 * u + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let (x, y) = (self.px(self.x) + px, self.px(self.y) + py);
                    self.c.blend_pixel(x, y, self.grey, a);
                }
            }
        }
    }
    /// The cloud raised to the top half, for rain, snow and thunder below it.
    fn high_cloud(&mut self) {
        self.disc(8.5, 12.5, 5.0);
        self.disc(14.5, 8.5, 6.5);
        self.disc(20.0, 12.5, 5.0);
        self.fill(8.5, 12.5, 11.5, 5.0);
    }
    fn wifi_arcs(&mut self) {
        self.arc_up(14.0, 24.0, 17.0, 3.0, 45.0);
        self.arc_up(14.0, 24.0, 11.0, 3.0, 45.0);
        self.arc_up(14.0, 24.0, 5.0, 3.0, 45.0);
        self.disc(14.0, 23.5, 2.3);
    }
}

/// Draws `icon` centred in `r` with ink `grey` (0 black .. 255 white).
pub fn draw_icon(c: &mut Canvas, icon: Icon, r: Rect, grey: u8) {
    // On a screen laid out from the right an icon moves over but keeps its face.
    if c.mirrored {
        c.mirrored = false;
        draw_icon(c, icon, Rect { x: c.frame.width as i32 - r.x - r.w, ..r }, grey);
        c.mirrored = true;
        return;
    }
    let s = r.w.min(r.h);
    let (x, y) = ((r.x + (r.w - s) / 2) as f32, (r.y + (r.h - s) / 2) as f32);
    let mut g = Ctx { c, x, y, u: s as f32 / 28.0, grey };
    match icon {
        Icon::Home => {
            g.line(2.0, 13.0, 14.0, 3.0, 2.6);
            g.line(14.0, 3.0, 26.0, 13.0, 2.6);
            g.line(5.0, 12.0, 5.0, 25.0, 2.6);
            g.line(23.0, 12.0, 23.0, 25.0, 2.6);
            g.line(4.0, 25.0, 24.0, 25.0, 2.6);
            g.fill(11.0, 16.0, 6.0, 9.0);
        }
        Icon::Books => {
            g.outline(2.0, 5.0, 24.0, 19.0, 2.5, 2.0);
            g.fill(13.0, 5.0, 2.2, 19.0);
            g.fill(5.0, 10.0, 6.0, 2.0);
            g.fill(5.0, 15.0, 6.0, 2.0);
            g.fill(17.0, 10.0, 6.0, 2.0);
            g.fill(17.0, 15.0, 6.0, 2.0);
        }
        Icon::Calendar => {
            g.outline(3.0, 5.0, 22.0, 20.0, 2.5, 3.0);
            g.fill(3.0, 5.0, 22.0, 6.0);
            g.fill(8.0, 2.0, 2.6, 6.0);
            g.fill(17.4, 2.0, 2.6, 6.0);
            for row in 0..2 {
                for col in 0..3 {
                    g.fill(7.0 + col as f32 * 5.5, 14.0 + row as f32 * 5.0, 3.0, 3.0);
                }
            }
        }
        Icon::Tasks => {
            g.outline(3.0, 3.0, 22.0, 22.0, 2.6, 4.0);
            g.line(8.0, 14.5, 12.5, 19.0, 3.0);
            g.line(12.5, 19.0, 20.5, 9.0, 3.0);
        }
        Icon::More => {
            g.disc(5.0, 14.0, 2.8);
            g.disc(14.0, 14.0, 2.8);
            g.disc(23.0, 14.0, 2.8);
        }
        Icon::Settings => {
            // A gear: eight teeth around a ring.
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                g.line(14.0 + 9.0 * cos, 14.0 + 9.0 * sin, 14.0 + 11.8 * cos, 14.0 + 11.8 * sin, 4.4);
            }
            g.outline(4.5, 4.5, 19.0, 19.0, 3.8, 9.5);
        }
        Icon::Wifi => g.wifi_arcs(),
        Icon::WifiOff => {
            g.wifi_arcs();
            g.line(3.0, 3.0, 25.0, 25.0, 2.6);
        }
        Icon::Battery => {
            g.outline(1.0, 7.0, 23.0, 14.0, 2.4, 2.0);
            g.fill(24.5, 11.0, 2.5, 6.0);
            g.fill(4.5, 10.5, 12.0, 7.0);
        }
        Icon::Charging => {
            g.line(16.0, 2.0, 7.0, 15.5, 3.0);
            g.line(7.0, 15.5, 20.0, 15.5, 3.0);
            g.line(20.0, 15.5, 11.0, 26.0, 3.0);
        }
        Icon::Cloud => {
            g.disc(9.0, 17.0, 5.5);
            g.disc(15.5, 12.0, 7.0);
            g.disc(21.5, 17.5, 5.0);
            g.fill(9.0, 17.0, 12.5, 5.5);
        }
        Icon::Sun => {
            g.disc(14.0, 14.0, 5.5);
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                g.line(14.0 + 8.5 * cos, 14.0 + 8.5 * sin, 14.0 + 12.0 * cos, 14.0 + 12.0 * sin, 2.4);
            }
        }
        Icon::Moon => g.moon(),
        Icon::Rain => {
            g.high_cloud();
            for x in [9.0, 14.5, 20.0] {
                g.line(x, 21.0, x - 2.0, 26.0, 2.2);
            }
        }
        Icon::Snow => {
            g.high_cloud();
            for (x, y) in [(8.5, 22.5), (14.5, 25.0), (20.5, 22.5)] {
                g.disc(x, y, 1.9);
            }
        }
        Icon::Fog => {
            g.high_cloud();
            g.fill(3.0, 20.5, 22.0, 2.4);
            g.fill(7.0, 25.0, 16.0, 2.4);
        }
        Icon::Thunder => {
            g.high_cloud();
            g.line(15.5, 19.0, 11.5, 23.5, 2.4);
            g.line(11.5, 23.5, 16.5, 23.5, 2.4);
            g.line(16.5, 23.5, 12.5, 27.0, 2.4);
        }
        Icon::Folder => {
            g.fill(2.0, 5.0, 11.0, 5.0);
            g.outline(2.0, 8.0, 24.0, 16.0, 2.5, 2.0);
        }
        Icon::Clock => {
            g.outline(3.0, 3.0, 22.0, 22.0, 2.5, 11.0);
            g.line(14.0, 14.5, 14.0, 8.0, 2.4);
            g.line(14.0, 14.5, 18.5, 17.0, 2.4);
        }
    }
    g.c.mark_dirty(r);
}
