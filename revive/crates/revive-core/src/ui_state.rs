//! Where home was when it handed over to another program (KOReader), so it comes back to
//! the same tab, Books folder and book.
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::books::BooksPlace;
use crate::fsutil::write_atomic;

/// An older saved place is not restored.
pub const UI_STATE_MAX_AGE_S: i64 = 24 * 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    /// When it was saved (Unix seconds).
    pub saved_unix: i64,
    /// The selected tab.
    pub tab: usize,
    /// Focus was inside the tab's content.
    pub focused: bool,
    pub books: BooksPlace,
}

pub fn save_ui_state(path: &Path, s: &UiState) -> io::Result<()> {
    let json = serde_json::to_vec(s).map_err(io::Error::other)?;
    write_atomic(path, &json)
}

/// The state saved at `path` if it is younger than `UI_STATE_MAX_AGE_S` at `now_unix`;
/// `None` if missing, unreadable, garbage, too old or from the future.
pub fn load_ui_state(path: &Path, now_unix: i64) -> Option<UiState> {
    let s: UiState = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    now_unix.checked_sub(s.saved_unix).is_some_and(|age| (0..UI_STATE_MAX_AGE_S).contains(&age)).then_some(s)
}
