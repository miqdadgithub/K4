//! Drawing primitives and refresh policy for the Kindle 4 UI.
pub mod canvas;
mod face;
pub mod lang;
#[cfg(feature = "host")]
pub mod png_out;
pub mod refresh;
mod rtl;
pub mod text;
pub mod widgets;

pub use canvas::Canvas;
#[cfg(feature = "host")]
pub use png_out::save_png;
pub use refresh::RefreshPolicy;
pub use lang::{fill, set_language, tr, Language};
pub use text::{coverage_to_grey, Family, Fonts, TextStyle, Weight};
pub use widgets::{
    draw_card, draw_form, draw_header, draw_icon, draw_tab_bar, draw_top_bar, top_bar_title_max_x, Caps, Icon, Keyboard, KeyboardEvent, KEYBOARD_H, TabItem, TopBarModel, ListRow, ListView, RowStyle, FormRow, FORM_ROW_H, HEADER_H, HEADER_HINT, HEADER_TITLE, ROW_H, MARGIN, MUTED, SCREEN_H,
    SCREEN_W, TAB_BAR_H, TOP_BAR_H,
};
