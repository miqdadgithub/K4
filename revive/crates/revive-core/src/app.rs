//! Apps shown inside the home shell, and turning raw key events into gestures.
use crate::books::BooksPlace;
use crate::clock::LocalTime;
use crate::handoff::Handoff;
use crate::settings::Settings;
use crate::weather::Weather;
use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Key, KeyAction, KeyEvent, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Tap(Key),
    Hold(Key),
}

/// Used when the configured long press is 0 (settings accept 0, which would make every
/// press a hold).
pub const DEFAULT_LONG_PRESS_MS: u32 = 800;

/// Turns key events into taps and holds. Only the most recently pressed key is tracked:
/// pressing another key abandons the first one, and its later Repeat/Release events are
/// ignored. Events for a key that was never pressed are ignored too.
pub struct GestureTracker {
    long_press_ms: u32,
    /// (key, press time, hold already reported)
    down: Option<(Key, u64, bool)>,
}

impl GestureTracker {
    pub fn new(long_press_ms: u32) -> Self {
        let long_press_ms = if long_press_ms == 0 { DEFAULT_LONG_PRESS_MS } else { long_press_ms };
        GestureTracker { long_press_ms, down: None }
    }

    /// Press → remember; Release before `long_press_ms` → `Tap`; the first Repeat or a
    /// Release at/after `long_press_ms` → `Hold` (once; nothing more until the next Press).
    pub fn feed(&mut self, ev: &KeyEvent) -> Option<Gesture> {
        if ev.action == KeyAction::Press {
            self.down = Some((ev.key, ev.time_ms, false));
            return None;
        }
        let (key, t0, held) = match self.down {
            Some(d) if d.0 == ev.key => d,
            _ => return None,
        };
        let long = ev.time_ms.saturating_sub(t0) >= self.long_press_ms as u64;
        match ev.action {
            KeyAction::Release => {
                self.down = None;
                match (held, long) {
                    (true, _) => None,
                    (false, true) => Some(Gesture::Hold(key)),
                    (false, false) => Some(Gesture::Tap(key)),
                }
            }
            _ if !held && long => {
                self.down = Some((key, t0, true));
                Some(Gesture::Hold(key))
            }
            _ => None,
        }
    }
}

/// What the Restart and Turn off actions ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Restart,
    Off,
}

#[derive(Debug, PartialEq)]
pub enum AppAction {
    None,
    /// Something changed: redraw, counted toward the periodic full refresh.
    Redraw,
    /// A small change (a cursor move, a typed character): redraw as a quiet partial update
    /// that never brings on the periodic full-screen flash.
    RedrawQuiet,
    Handoff(Handoff),
    /// Show tab `n` (the layout leaves the app's content and switches, like Left/Right).
    SwitchTab(usize),
    /// The settings changed (already saved): the shell draws everything with them from now
    /// on, as a counted redraw.
    SettingsChanged(Settings),
    /// The shell draws a full-screen message, then restarts or turns off the Kindle.
    Power(Power),
}

pub struct RenderCx<'a> {
    pub canvas: &'a mut Canvas,
    pub fonts: &'a Fonts,
    pub settings: &'a Settings,
    pub now: LocalTime,
    pub status: &'a DeviceStatus,
    /// The latest weather (perhaps old, from the cache); `None` until there is any.
    pub weather: Option<&'a Weather>,
}

pub trait App {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn render(&mut self, cx: &mut RenderCx, area: Rect);
    fn on_gesture(&mut self, g: Gesture) -> AppAction;
    /// True if the app has content the user can move into (Down/Select from the tab bar).
    /// Apps that return false get `Tap(Select)` directly while their tab is shown.
    fn takes_focus(&self) -> bool { false }
    /// Told the local time before gestures are handled (and whenever it changes), so the
    /// app's idea of "today" is fresh even before its next render.
    fn set_now(&mut self, _now: &LocalTime) {}
    /// Told when keyboard focus enters (true) or leaves (false) the app's content.
    fn set_focused(&mut self, _focused: bool) {}
    /// Told whenever the shell's settings change (from the Settings tab or a background
    /// update), so an app that edits them always starts from the latest values.
    fn settings_changed(&mut self, _settings: &Settings) {}
    /// A line for the owner from the shell (a failed save, a restart that did not happen).
    fn show_message(&mut self, _text: String) {}
    /// Told the typed city the weather could not find (`None` once it changes).
    fn location_not_found(&mut self, _city: Option<&str>) {}
    /// The Books tab's place in the library, kept across a hand-off (other apps: `None`).
    fn books_place(&self) -> Option<BooksPlace> { None }
    /// Goes back to a place from `books_place`.
    fn restore_books_place(&mut self, _place: &BooksPlace) {}
    /// Background work, once per main-loop tick while the app is shown; `idle` when no key
    /// was pressed for a moment. True if it changed something to show (a quiet update).
    fn tick(&mut self, _idle: bool) -> bool { false }
    /// Background work is waiting, so the main loop ticks more often.
    fn busy(&self) -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(key: Key, action: KeyAction, time_ms: u64) -> KeyEvent { KeyEvent { key, action, time_ms } }
    fn press(k: Key, t: u64) -> KeyEvent { ev(k, KeyAction::Press, t) }
    fn release(k: Key, t: u64) -> KeyEvent { ev(k, KeyAction::Release, t) }
    fn repeat(k: Key, t: u64) -> KeyEvent { ev(k, KeyAction::Repeat, t) }

    #[test] fn tap_vs_hold() { let mut g = GestureTracker::new(800); assert_eq!(g.feed(&press(Key::Select, 0)), None); assert_eq!(g.feed(&release(Key::Select, 200)), Some(Gesture::Tap(Key::Select))); g.feed(&press(Key::Select, 1000)); assert_eq!(g.feed(&repeat(Key::Select, 1900)), Some(Gesture::Hold(Key::Select))); assert_eq!(g.feed(&release(Key::Select, 2000)), None); }
    #[test] fn late_release_without_repeat_is_hold() { let mut g = GestureTracker::new(800); g.feed(&press(Key::Back, 0)); assert_eq!(g.feed(&release(Key::Back, 800)), Some(Gesture::Hold(Key::Back))); }
    #[test] fn early_repeat_is_ignored_and_hold_fires_once() {
        let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 0));
        assert_eq!(g.feed(&repeat(Key::Select, 300)), None);
        assert_eq!(g.feed(&repeat(Key::Select, 900)), Some(Gesture::Hold(Key::Select)));
        assert_eq!(g.feed(&repeat(Key::Select, 1000)), None);
        assert_eq!(g.feed(&release(Key::Select, 1100)), None);
    }
    #[test] fn events_without_press_are_ignored() { let mut g = GestureTracker::new(800); assert_eq!(g.feed(&release(Key::Up, 10)), None); assert_eq!(g.feed(&repeat(Key::Up, 2000)), None); }
    #[test] fn new_press_takes_over_from_other_key() {
        let mut g = GestureTracker::new(800); g.feed(&press(Key::Left, 0)); g.feed(&press(Key::Right, 100));
        assert_eq!(g.feed(&release(Key::Left, 150)), None);
        assert_eq!(g.feed(&release(Key::Right, 200)), Some(Gesture::Tap(Key::Right)));
    }
    #[test] fn zero_long_press_uses_default() { let mut g = GestureTracker::new(0); g.feed(&press(Key::Select, 0)); assert_eq!(g.feed(&release(Key::Select, 10)), Some(Gesture::Tap(Key::Select))); }
    #[test] fn clock_going_backwards_is_a_tap() { let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 5000)); assert_eq!(g.feed(&release(Key::Select, 10)), Some(Gesture::Tap(Key::Select))); }
}
