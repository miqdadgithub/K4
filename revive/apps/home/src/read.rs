//! The Read tab: hands over to KOReader (installed as a plugin with id `koreader`).
use ink_ui::{draw_card, TextStyle, Weight, MARGIN};
use k4_platform::{Key, Rect};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, RenderCx};

use crate::placeholder::{draw_muted, draw_page_title};

pub const KOREADER_ID: &str = "koreader";
pub const NOT_INSTALLED: &str = "KOReader is not installed";
pub const INSTALL_HINT: &str = "Install KOReader to /mnt/us/koreader";
pub const OPEN_HINT: &str = "Press Select to open your books";

pub struct ReadApp {
    koreader: Option<AppManifest>,
    message: Option<&'static str>,
}

impl ReadApp {
    pub fn new(koreader: Option<AppManifest>) -> Self {
        ReadApp { koreader, message: None }
    }

    /// The message shown after the last Select (tests and logging).
    pub fn last_message(&self) -> Option<&str> {
        self.message
    }
}

impl App for ReadApp {
    fn id(&self) -> &str {
        "read"
    }

    fn title(&self) -> &str {
        "Read"
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let y = draw_page_title(cx, area, "Read");
        let card = Rect { x: area.x + MARGIN, y: y + 26, w: area.w - 2 * MARGIN, h: 92 };
        let inner = draw_card(cx.canvas, card);
        let head = TextStyle { weight: Weight::Bold, size: 22.0, grey: 0 };
        let (title, hint) = match &self.koreader {
            Some(m) => (m.name.as_str(), OPEN_HINT),
            None => (NOT_INSTALLED, INSTALL_HINT),
        };
        cx.fonts.draw_fit(cx.canvas, &head, inner.x, inner.y + 17, inner.w, title, cx.settings.text_darkness);
        draw_muted(cx, inner.x, inner.y + 17 + 30, inner.w, hint);
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        if g != Gesture::Tap(Key::Select) {
            return AppAction::None;
        }
        match &self.koreader {
            Some(m) => AppAction::Handoff(Handoff::LaunchExternal {
                program: m.exec.to_string_lossy().into_owned(),
                args: m.args.clone(),
                handles_power: m.handles_power,
            }),
            None => {
                self.message = Some(NOT_INSTALLED);
                AppAction::Redraw
            }
        }
    }
}
