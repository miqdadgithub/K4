//! Reusable screen furniture: top bar, tab bar, card, icons.
pub mod card;
pub mod icons;
pub mod keyboard;
pub mod tab_bar;
pub mod top_bar;

pub const SCREEN_W: i32 = 600;
pub const SCREEN_H: i32 = 800;
pub const TOP_BAR_H: i32 = 44;
pub const TAB_BAR_H: i32 = 86;
pub const MARGIN: i32 = 22;

pub use card::draw_card;
pub use icons::{draw_icon, Icon};
pub use keyboard::{Keyboard, KeyboardEvent, KEYBOARD_H};
pub use tab_bar::{draw_tab_bar, TabItem};
pub use top_bar::{draw_top_bar, top_bar_title_max_x, TopBarModel};
