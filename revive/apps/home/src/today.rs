//! The Home tab: big clock, date, greeting and the TODAY card (mockup A).
use ink_ui::{draw_card, TextStyle, Weight, MARGIN};
use k4_platform::Rect;
use revive_core::layout::NO_WEATHER;
use revive_core::{format_date, format_time, greeting, App, AppAction, Gesture, RenderCx};

/// Secondary text grey. The mockup's #555 (85) looked washed out on the panel; the user
/// asked for higher contrast, so secondary text is 40.
pub const MUTED: u8 = 40;

/// Shown in the TODAY card until events and tasks arrive (Plan 2).
pub const NOTHING_PLANNED: &str = "Nothing planned today";

pub struct TodayApp;

impl TodayApp {
    pub fn new() -> Self {
        TodayApp
    }
}

impl Default for TodayApp {
    fn default() -> Self {
        Self::new()
    }
}

impl App for TodayApp {
    fn id(&self) -> &str {
        "home"
    }

    fn title(&self) -> &str {
        "Home"
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let (f, dark) = (cx.fonts, cx.settings.text_darkness);
        let x = area.x + MARGIN;
        let w = area.w - 2 * MARGIN;
        let clock = TextStyle { weight: Weight::Bold, size: 64.0, grey: 0 };
        let date = TextStyle { weight: Weight::Regular, size: 24.0, grey: 0 };
        let muted = TextStyle { weight: Weight::Regular, size: 19.0, grey: MUTED };

        let mut y = area.y + 26 + 47; // 26 px top padding + cap height of the 64 px clock
        f.draw_fit(cx.canvas, &clock, x, y, w, &format_time(&cx.now, cx.settings.clock_24h), dark);
        y += 42;
        f.draw_fit(cx.canvas, &date, x, y, w, &format_date(&cx.now), dark);
        y += 30;
        let line = format!("{} · {NO_WEATHER}", greeting(cx.now.hour));
        f.draw_fit(cx.canvas, &muted, x, y, w, &line, dark);

        let card = Rect { x, y: y + 26, w, h: 92 };
        let inner = draw_card(cx.canvas, card);
        let head = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
        f.draw_fit(cx.canvas, &head, inner.x, inner.y + 14, inner.w, "TODAY", dark);
        f.draw_fit(cx.canvas, &muted, inner.x, inner.y + 14 + 32, inner.w, NOTHING_PLANNED, dark);
    }

    fn on_gesture(&mut self, _g: Gesture) -> AppAction {
        AppAction::None
    }
}
