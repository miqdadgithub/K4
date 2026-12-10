//! The More tab: plugins placed in "more", then "Return to Amazon UI" (hold Select).
use ink_ui::{TextStyle, Weight, MARGIN};
use k4_platform::{Key, Rect};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, RenderCx};

use crate::placeholder::draw_page_title;
use crate::today::MUTED;

pub const RETURN_LABEL: &str = "Return to Amazon UI";
pub const RETURN_HINT: &str = "Hold Select to return to the Amazon UI";

const ROW_H: i32 = 64;
const ROW_GAP: i32 = 10;

pub struct MoreApp {
    plugins: Vec<AppManifest>,
    cursor: usize,
    focused: bool,
}

impl MoreApp {
    pub fn new(plugins: Vec<AppManifest>) -> Self {
        MoreApp { plugins, cursor: 0, focused: false }
    }

    /// Row labels in display order.
    pub fn items(&self) -> Vec<String> {
        let mut v: Vec<String> = self.plugins.iter().map(|p| p.name.clone()).collect();
        v.push(RETURN_LABEL.into());
        v
    }

    fn last(&self) -> usize {
        self.plugins.len()
    }
}

impl App for MoreApp {
    fn id(&self) -> &str {
        "more"
    }

    fn title(&self) -> &str {
        "More"
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let dark = cx.settings.text_darkness;
        let top = draw_page_title(cx, area, "More") + 26;
        let rows_fit = (((area.y + area.h - top) + ROW_GAP) / (ROW_H + ROW_GAP)).max(1) as usize;
        let first = (self.cursor + 1).saturating_sub(rows_fit);
        let (x, w) = (area.x + MARGIN, area.w - 2 * MARGIN);
        for (i, label) in self.items().iter().enumerate().skip(first).take(rows_fit) {
            let r = Rect { x, y: top + (i - first) as i32 * (ROW_H + ROW_GAP), w, h: ROW_H };
            let on = self.focused && i == self.cursor;
            let (fill, ink, sub) = if on { (0, 255, 255) } else { (255, 0, MUTED) };
            cx.canvas.rounded_rect(r, 14, Some(fill), Some((2, 0)));
            let label_style = TextStyle { weight: Weight::Bold, size: 22.0, grey: ink };
            // The hint is shown only on the row Hold(Select) would act on right now.
            if i == self.last() && i == self.cursor {
                cx.fonts.draw_fit(cx.canvas, &label_style, r.x + 20, r.y + 28, r.w - 40, label, dark);
                let hint = TextStyle { weight: Weight::Regular, size: 17.0, grey: sub };
                cx.fonts.draw_fit(cx.canvas, &hint, r.x + 20, r.y + 52, r.w - 40, RETURN_HINT, dark);
            } else {
                cx.fonts.draw_fit(cx.canvas, &label_style, r.x + 20, r.y + 40, r.w - 40, label, dark);
            }
        }
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        match g {
            Gesture::Tap(Key::Up) if self.cursor > 0 => {
                self.cursor -= 1;
                AppAction::Redraw
            }
            Gesture::Tap(Key::Down) if self.cursor < self.last() => {
                self.cursor += 1;
                AppAction::Redraw
            }
            Gesture::Tap(Key::Select) => match self.plugins.get(self.cursor) {
                Some(p) => AppAction::Handoff(Handoff::LaunchExternal {
                    program: p.exec.to_string_lossy().into_owned(),
                    args: p.args.clone(),
                    handles_power: p.handles_power,
                }),
                None => AppAction::None, // the hint on the row says to hold
            },
            Gesture::Hold(Key::Select) if self.cursor == self.last() => AppAction::Handoff(Handoff::ReturnToStock),
            _ => AppAction::None,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.cursor = 0;
        }
    }
}
