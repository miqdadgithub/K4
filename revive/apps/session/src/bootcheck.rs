use k4_platform::InputReader;
use revive_core::Paths;

use crate::log::Logger;

/// Linux key code of the Back key (keypad, /dev/input/event0).
pub const KEY_BACK: u16 = 158;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootChoice {
    Revive,
    Stock,
}

/// Revive only if it is enabled and Back is not held; anything else boots the stock UI.
pub fn boot_decision(enabled: bool, back_held: bool) -> BootChoice {
    if enabled && !back_held {
        BootChoice::Revive
    } else {
        BootChoice::Stock
    }
}

/// `revive-session --boot-check`: returns the process exit code (0 = Revive).
/// Any error reads as "not enabled" / "not held".
pub fn run(paths: &Paths) -> i32 {
    let enabled = paths.enabled_flag().exists();
    let back_held = InputReader::open(&["/dev/input/event0"])
        .and_then(|r| r.key_held(KEY_BACK))
        .unwrap_or(false);
    let choice = boot_decision(enabled, back_held);
    // Log only if the logs dir already exists: the boot check must not create
    // anything or write to stderr on its own.
    let log_file = paths.log_file();
    if log_file.parent().is_some_and(|d| d.is_dir()) {
        Logger::new(log_file).log(&format!("boot-check: enabled={enabled} back_held={back_held} -> {choice:?}"));
    }
    match choice {
        BootChoice::Revive => 0,
        BootChoice::Stock => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_needs_enabled_and_no_back() {
        assert_eq!(boot_decision(true, false), BootChoice::Revive);
        assert_eq!(boot_decision(true, true), BootChoice::Stock);
        assert_eq!(boot_decision(false, false), BootChoice::Stock);
        assert_eq!(boot_decision(false, true), BootChoice::Stock);
    }
}
