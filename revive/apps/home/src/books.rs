//! The Books tab. Until the library lands it only opens KOReader (installed as a plugin
//! with id `koreader`) with Select.
use ink_ui::{draw_card, TextStyle, Weight, MARGIN};
use k4_platform::{Key, Rect};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, RenderCx};

use crate::placeholder::{draw_muted, draw_page_title};

pub const KOREADER_ID: &str = "koreader";
pub const NOT_INSTALLED: &str = "KOReader is not installed";
pub const INSTALL_HINT: &str = "Install KOReader to /mnt/us/koreader";
pub const OPEN_KOREADER: &str = "Open KOReader";
pub const OPEN_HINT: &str = "Press Select";
pub const LIBRARY_SOON: &str = "Your library is coming soon";

pub struct BooksApp {
    koreader: Option<AppManifest>,
    message: Option<&'static str>,
}

impl BooksApp {
    pub fn new(koreader: Option<AppManifest>) -> Self {
        BooksApp { koreader, message: None }
    }

    /// The message shown after the last Select (tests and logging).
    pub fn last_message(&self) -> Option<&str> {
        self.message
    }
}

impl App for BooksApp {
    fn id(&self) -> &str {
        "books"
    }

    fn title(&self) -> &str {
        "Books"
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let y = draw_page_title(cx, area, "Books");
        draw_muted(cx, area.x + MARGIN, y + 36, area.w - 2 * MARGIN, LIBRARY_SOON);
        let card = Rect { x: area.x + MARGIN, y: y + 62, w: area.w - 2 * MARGIN, h: 92 };
        let inner = draw_card(cx.canvas, card);
        let head = TextStyle { weight: Weight::Bold, size: 22.0, grey: 0 };
        let (title, hint) = match &self.koreader {
            Some(_) => (OPEN_KOREADER, OPEN_HINT),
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
