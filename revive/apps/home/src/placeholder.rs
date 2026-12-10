//! Tabs whose apps arrive in a later plan (Calendar, Tasks).
use ink_ui::{TextStyle, Weight, MARGIN};
use k4_platform::Rect;
use revive_core::{App, AppAction, Gesture, RenderCx};

use crate::today::MUTED;

pub const COMING_SOON: &str = "Coming in the next update";

/// Bold page title at the top of a tab's content area; returns the baseline used.
pub fn draw_page_title(cx: &mut RenderCx, area: Rect, title: &str) -> i32 {
    let style = TextStyle { weight: Weight::Bold, size: 30.0, grey: 0 };
    let baseline = area.y + 26 + 22;
    cx.fonts.draw_fit(cx.canvas, &style, area.x + MARGIN, baseline, area.w - 2 * MARGIN, title, cx.settings.text_darkness);
    baseline
}

/// One line of secondary (grey) text.
pub fn draw_muted(cx: &mut RenderCx, x: i32, baseline: i32, max_w: i32, text: &str) {
    let style = TextStyle { weight: Weight::Regular, size: 19.0, grey: MUTED };
    cx.fonts.draw_fit(cx.canvas, &style, x, baseline, max_w, text, cx.settings.text_darkness);
}

pub struct PlaceholderApp {
    id: String,
    title: String,
}

impl PlaceholderApp {
    pub fn new(id: &str, title: &str) -> Self {
        PlaceholderApp { id: id.into(), title: title.into() }
    }
}

impl App for PlaceholderApp {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let y = draw_page_title(cx, area, &self.title);
        draw_muted(cx, area.x + MARGIN, y + 36, area.w - 2 * MARGIN, COMING_SOON);
    }

    fn on_gesture(&mut self, _g: Gesture) -> AppAction {
        AppAction::None
    }
}
