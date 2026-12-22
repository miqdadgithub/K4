use super::icons::{draw_icon, Icon};
use super::{SCREEN_H, SCREEN_W, TAB_BAR_H};
use crate::{Canvas, Fonts, TextStyle, Weight};
use k4_platform::Rect;

pub struct TabItem {
    pub label: String,
    pub icon: Icon,
}

/// The mark over the selected tab while the cursor is in its page.
const MARK_H: i32 = 6;

/// Bottom tab bar: 2 px top rule, equal-width cells, icon above label. Black is where the
/// cursor is: the selected cell while the bar is `focused`; else it has a thick line on top.
pub fn draw_tab_bar(c: &mut Canvas, f: &Fonts, tabs: &[TabItem], selected: usize, focused: bool, darkness: u8) -> Rect {
    let bar = Rect { x: 0, y: SCREEN_H - TAB_BAR_H, w: SCREEN_W, h: TAB_BAR_H };
    c.fill_rect(bar, 255);
    c.hline(0, bar.y, SCREEN_W, 2, 0);
    let n = tabs.len() as i32;
    for (i, tab) in tabs.iter().enumerate() {
        let (x0, x1) = (i as i32 * SCREEN_W / n, (i as i32 + 1) * SCREEN_W / n);
        let cell = Rect { x: x0, y: bar.y, w: x1 - x0, h: TAB_BAR_H };
        let on = i == selected && focused;
        let ink = if on { 255 } else { 0 };
        if on {
            c.fill_rect(cell, 0);
        } else if i == selected {
            c.fill_rect(Rect { h: MARK_H, ..cell }, 0);
        }
        let icon_y = bar.y + 2 + 19;
        draw_icon(c, tab.icon, Rect { x: cell.x + (cell.w - 28) / 2, y: icon_y, w: 28, h: 28 }, ink);
        let style = TextStyle { weight: Weight::Bold, size: 17.0, grey: ink };
        let w = f.measure(&style, &tab.label).min(cell.w - 4);
        f.draw_fit(c, &style, cell.x + (cell.w - w) / 2, icon_y + 28 + 8 + 13, cell.w - 4, &tab.label, darkness);
    }
    c.mark_dirty(bar);
    bar
}
