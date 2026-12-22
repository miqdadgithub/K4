use super::icons::{draw_icon, Icon};
use super::{MARGIN, SCREEN_W, TOP_BAR_H};
use crate::{Canvas, Fonts, TextStyle, Weight};
use k4_platform::{Rect, WifiState};

pub struct TopBarModel {
    pub title: String,
    /// Empty: left out (Home has a big clock).
    pub time: String,
    /// The weather's icon and temperature (`12°`).
    pub weather: Option<(Icon, String)>,
    pub wifi: WifiState,
    pub battery_pct: u8,
    pub charging: bool,
}

const GAP: i32 = 16;
const BATT_W: i32 = 36; // outline 33 + nub 3
const BATT_H: i32 = 16;
const WIFI: i32 = 24;
const BOLT_W: i32 = 14;
const CLOUD: i32 = 22;
const BASELINE: i32 = 28;

fn status_style() -> TextStyle {
    TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 }
}

fn title_style() -> TextStyle {
    TextStyle { weight: Weight::Bold, size: 22.0, grey: 0 }
}

/// Left edge of the status cluster.
fn cluster_left(f: &Fonts, m: &TopBarModel) -> i32 {
    let mut w = BATT_W + GAP + WIFI;
    if !m.time.is_empty() {
        w += GAP + f.measure(&status_style(), &m.time);
    }
    if m.charging {
        w += BOLT_W + GAP;
    }
    if let Some((_, t)) = &m.weather {
        w += CLOUD + 4 + f.measure(&status_style(), t) + GAP;
    }
    SCREEN_W - MARGIN - w
}

/// Rightmost x the title may use: the status cluster's left edge minus 16 px.
pub fn top_bar_title_max_x(f: &Fonts, m: &TopBarModel) -> i32 {
    cluster_left(f, m) - GAP
}

pub fn draw_top_bar(c: &mut Canvas, f: &Fonts, m: &TopBarModel, darkness: u8) -> Rect {
    let bar = Rect { x: 0, y: 0, w: SCREEN_W, h: TOP_BAR_H };
    c.fill_rect(bar, 255);
    c.hline(0, TOP_BAR_H - 2, SCREEN_W, 2, 0);

    let max_x = top_bar_title_max_x(f, m);
    f.draw_fit(c, &title_style(), MARGIN, BASELINE + 1, max_x - MARGIN, &m.title, darkness);

    let st = status_style();
    let mut x = cluster_left(f, m);
    if let Some((icon, t)) = &m.weather {
        draw_icon(c, *icon, Rect { x, y: 10, w: CLOUD, h: CLOUD }, 0);
        x += CLOUD + 4;
        x += f.draw(c, &st, x, BASELINE, t, darkness) + GAP;
    }
    if !m.time.is_empty() {
        x += f.draw(c, &st, x, BASELINE, &m.time, darkness) + GAP;
    }
    let (wicon, wgrey) = match m.wifi {
        WifiState::Off => (Icon::WifiOff, 0),
        WifiState::On => (Icon::Wifi, 150),
        WifiState::Connected => (Icon::Wifi, 0),
    };
    draw_icon(c, wicon, Rect { x, y: 9, w: WIFI, h: WIFI }, wgrey);
    x += WIFI + GAP;
    if m.charging {
        draw_icon(c, Icon::Charging, Rect { x, y: 9, w: BOLT_W, h: 24 }, 0);
        x += BOLT_W + GAP;
    }
    draw_battery(c, x, (TOP_BAR_H - 2 - BATT_H) / 2, m.battery_pct);
    c.mark_dirty(bar);
    bar
}

fn draw_battery(c: &mut Canvas, x: i32, y: i32, pct: u8) {
    let body = Rect { x, y, w: BATT_W - 3, h: BATT_H };
    c.rounded_rect(body, 3, None, Some((2, 0)));
    c.fill_rect(Rect { x: x + BATT_W - 3, y: y + 4, w: 3, h: BATT_H - 8 }, 0);
    let inner = Rect { x: x + 4, y: y + 4, w: body.w - 8, h: BATT_H - 8 };
    let fw = inner.w * pct.min(100) as i32 / 100;
    if fw > 0 {
        c.fill_rect(Rect { w: fw, ..inner }, 0);
    }
}
