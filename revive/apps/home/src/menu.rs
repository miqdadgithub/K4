//! The actions card that Menu opens over a tab: one look and one set of keys everywhere.
//! Up/Down move, Select chooses, Back or Menu closes.
use ink_ui::{draw_card, Canvas, Fonts, ListRow, ListView, ROW_H, tr};
use k4_platform::{Key, Rect};

/// The header hint of every tab with a menu.
pub const HINT: &str = "Menu: options";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    /// The cursor moved.
    Moved,
    Chosen(usize),
    Closed,
    None,
}

/// The open menu's cursor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Menu {
    at: usize,
}

impl Menu {
    pub fn on_key(&mut self, key: Key, len: usize) -> MenuEvent {
        match key {
            Key::Up | Key::Down => {
                let to = if key == Key::Up { self.at.saturating_sub(1) } else { (self.at + 1).min(len.saturating_sub(1)) };
                if std::mem::replace(&mut self.at, to) == to { MenuEvent::None } else { MenuEvent::Moved }
            }
            Key::Select => MenuEvent::Chosen(self.at),
            Key::Back | Key::Menu => MenuEvent::Closed,
            _ => MenuEvent::None,
        }
    }

    /// Draws the card at the bottom of `body`.
    pub fn draw(&self, c: &mut Canvas, f: &Fonts, body: Rect, rows: &[ListRow], dark: u8) {
        let h = rows.len() as i32 * ROW_H + 32;
        let card = Rect { x: body.x + 12, y: body.y + body.h - h - 12, w: body.w - 24, h };
        let inner = draw_card(c, card);
        ListView { selected: self.at, top: 0 }.draw(c, f, inner, rows, true, dark);
    }
}

/// A plain action row; `text` in English.
pub fn action(text: &'static str) -> ListRow {
    ListRow { text: tr(text).into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_chooses_and_closes() {
        let mut m = Menu::default();
        assert_eq!(m.on_key(Key::Up, 2), MenuEvent::None);
        assert_eq!(m.on_key(Key::Down, 2), MenuEvent::Moved);
        assert_eq!(m.on_key(Key::Down, 2), MenuEvent::None);
        assert_eq!(m.on_key(Key::Select, 2), MenuEvent::Chosen(1));
        assert_eq!(m.on_key(Key::Right, 2), MenuEvent::None);
        assert_eq!(m.on_key(Key::Back, 2), MenuEvent::Closed);
        assert_eq!(m.on_key(Key::Menu, 2), MenuEvent::Closed);
    }
}
