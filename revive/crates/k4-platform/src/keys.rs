/// Logical keys of the Kindle 4 keypad and five-way controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Home,
    Menu,
    LeftNext,
    LeftPrev,
    RightNext,
    RightPrev,
    Keyboard,
    Other(u16),
}

pub fn key_from_code(code: u16) -> Key {
    match code {
        103 => Key::Up,
        108 => Key::Down,
        105 => Key::Left,
        106 => Key::Right,
        194 | 28 => Key::Select,
        158 => Key::Back,
        102 => Key::Home,
        139 => Key::Menu,
        104 => Key::LeftNext,
        193 => Key::LeftPrev,
        191 => Key::RightNext,
        109 => Key::RightPrev,
        29 => Key::Keyboard,
        c => Key::Other(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn maps_k4_keys() {
        assert_eq!(key_from_code(103), Key::Up);
        assert_eq!(key_from_code(194), Key::Select);
        assert_eq!(key_from_code(28), Key::Select);
        assert_eq!(key_from_code(158), Key::Back);
        assert_eq!(key_from_code(191), Key::RightNext);
        assert_eq!(key_from_code(999), Key::Other(999));
    }
}
