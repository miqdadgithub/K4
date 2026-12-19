use revive_core::books::BooksPlace;
use revive_core::ui_state::{load_ui_state, save_ui_state, UiState, UI_STATE_MAX_AGE_S};
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("revive-ui-state-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d.join("ui-state.json")
}

fn sample(saved_unix: i64) -> UiState {
    let books = BooksPlace { recent: false, folder: "Want to Read/Sci-Fi".into(), selected: "Want to Read/Sci-Fi/Dune.epub".into(), by_title: true };
    UiState { saved_unix, tab: 1, focused: true, books }
}

#[test]
fn round_trip() {
    let p = tmp("rt");
    save_ui_state(&p, &sample(1_000_000)).unwrap();
    assert_eq!(load_ui_state(&p, 1_000_000 + 60), Some(sample(1_000_000)));
    let text = fs::read_to_string(&p).unwrap();
    assert!(text.contains("\"folder\":\"Want to Read/Sci-Fi\""), "{text}");
}

#[test]
fn a_day_old_or_future_state_is_ignored() {
    let p = tmp("stale");
    save_ui_state(&p, &sample(1_000_000)).unwrap();
    assert!(load_ui_state(&p, 1_000_000 + UI_STATE_MAX_AGE_S - 1).is_some());
    assert_eq!(load_ui_state(&p, 1_000_000 + UI_STATE_MAX_AGE_S), None);
    assert_eq!(load_ui_state(&p, 999_000), None, "saved in the future: the clock changed");
}

#[test]
fn missing_or_garbage_is_none_and_missing_keys_take_defaults() {
    let p = tmp("garbage");
    assert_eq!(load_ui_state(&p, 0), None);
    fs::write(&p, b"{\"tab\": \"one\"").unwrap();
    assert_eq!(load_ui_state(&p, 0), None);
    fs::write(&p, b"{\"saved_unix\": -9223372036854775808}").unwrap();
    assert_eq!(load_ui_state(&p, 100), None, "no overflow");
    fs::write(&p, b"{\"saved_unix\": 100, \"tab\": 3}").unwrap();
    assert_eq!(load_ui_state(&p, 100), Some(UiState { saved_unix: 100, tab: 3, ..UiState::default() }));
}
