//! Reusable screen furniture: top bar, tab bar, card, icons.
pub mod card;
pub mod form;
pub mod icons;
pub mod keyboard;
pub mod list;
pub mod tab_bar;
pub mod top_bar;

pub const SCREEN_W: i32 = 600;
pub const SCREEN_H: i32 = 800;
pub const TOP_BAR_H: i32 = 44;
pub const TAB_BAR_H: i32 = 86;
pub const MARGIN: i32 = 22;
/// Secondary text grey (same as the home app's muted text).
pub const MUTED: u8 = 40;

pub use card::draw_card;
pub use form::{draw_form, draw_header, FormRow, FORM_ROW_H, HEADER_H, HEADER_HINT, HEADER_TITLE};
pub use icons::{draw_icon, Icon};
pub use keyboard::{Caps, Keyboard, KeyboardEvent, KEYBOARD_H};
pub use list::{ListRow, ListView, RowStyle, ROW_H};
pub use tab_bar::{draw_tab_bar, TabItem};
pub use top_bar::{draw_top_bar, top_bar_title_max_x, TopBarModel};
