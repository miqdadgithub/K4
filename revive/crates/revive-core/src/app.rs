//! Apps shown inside the home shell, and turning raw key events into gestures.
use crate::books::BooksPlace;
use crate::clock::LocalTime;
use crate::handoff::Handoff;
use crate::settings::Settings;
use crate::weather::Weather;
use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Key, KeyAction, KeyEvent, Rect};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Tap(Key),
    Hold(Key),
}

/// Used when the configured long press is 0 (settings accept 0, which would make every
/// press a hold).
pub const DEFAULT_LONG_PRESS_MS: u32 = 800;

/// How long a key is held before it starts repeating, and the time between two repeats
/// (about what the panel can show).
pub const REPEAT_AFTER: Duration = Duration::from_millis(400);
pub const REPEAT_EVERY: Duration = Duration::from_millis(200);

/// Turns key events into gestures. Select has a long press, so it is a tap or a hold only
/// once released (or held long enough). Every other key is a tap as soon as it is pressed,
/// and `repeat` gives that tap again while it stays down (the five-way sends no repeats).
/// Only the most recently pressed key is tracked: pressing another key abandons the first
/// one, and its later events are ignored, like those of a key that was never pressed.
pub struct GestureTracker {
    long_press_ms: u32,
    /// Select is down: (press time, hold already reported).
    select: Option<(u64, bool)>,
    /// Another key is down, and when it repeats next (`None` until first asked).
    held: Option<(Key, Option<Instant>)>,
}

impl GestureTracker {
    pub fn new(long_press_ms: u32) -> Self {
        let long_press_ms = if long_press_ms == 0 { DEFAULT_LONG_PRESS_MS } else { long_press_ms };
        GestureTracker { long_press_ms, select: None, held: None }
    }

    pub fn feed(&mut self, ev: &KeyEvent) -> Option<Gesture> {
        if ev.action == KeyAction::Press {
            self.reset();
            if ev.key == Key::Select {
                self.select = Some((ev.time_ms, false));
                return None;
            }
            self.held = Some((ev.key, None));
            return Some(Gesture::Tap(ev.key));
        }
        if ev.key != Key::Select {
            if ev.action == KeyAction::Release && self.held() == Some(ev.key) {
                self.held = None;
            }
            return None;
        }
        let (t0, reported) = self.select?;
        let long = ev.time_ms.saturating_sub(t0) >= self.long_press_ms as u64;
        self.select = (ev.action != KeyAction::Release).then_some((t0, reported || long));
        match (reported, long) {
            (false, true) => Some(Gesture::Hold(Key::Select)),
            (false, false) if ev.action == KeyAction::Release => Some(Gesture::Tap(Key::Select)),
            _ => None,
        }
    }

    /// The key that is down and may repeat.
    pub fn held(&self) -> Option<Key> {
        self.held.map(|(key, _)| key)
    }

    /// Forgets the key that is down.
    pub fn reset(&mut self) {
        self.select = None;
        self.held = None;
    }

    /// Time until the held key repeats.
    pub fn repeat_in(&mut self, now: Instant) -> Option<Duration> {
        let (_, next) = self.held.as_mut()?;
        Some(next.get_or_insert(now + REPEAT_AFTER).saturating_duration_since(now))
    }

    /// The held key's next tap, if it is due. A late look gives one tap, never a backlog.
    pub fn repeat(&mut self, now: Instant) -> Option<Gesture> {
        if !self.repeat_in(now)?.is_zero() {
            return None;
        }
        let (key, next) = self.held.as_mut()?;
        *next = Some(now + REPEAT_EVERY);
        Some(Gesture::Tap(*key))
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
    /// Show this Markdown file over everything.
    Blueprint(PathBuf),
    /// Show the chess board over everything.
    Chess,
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
    /// Left/Right may repeat while held: they move along something, or do no more than that.
    /// False where a repeat would change and save a value.
    fn slides(&self) -> bool { true }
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
    /// Told whether a chess game waits for the owner's move.
    fn chess_waits(&mut self, _waits: bool) {}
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
    #[test] fn late_release_without_repeat_is_hold() { let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 0)); assert_eq!(g.feed(&release(Key::Select, 800)), Some(Gesture::Hold(Key::Select))); }
    #[test] fn early_repeat_is_ignored_and_hold_fires_once() {
        let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 0));
        assert_eq!(g.feed(&repeat(Key::Select, 300)), None);
        assert_eq!(g.feed(&repeat(Key::Select, 900)), Some(Gesture::Hold(Key::Select)));
        assert_eq!(g.feed(&repeat(Key::Select, 1000)), None);
        assert_eq!(g.feed(&release(Key::Select, 1100)), None);
    }
    #[test] fn events_without_press_are_ignored() { let mut g = GestureTracker::new(800); assert_eq!(g.feed(&release(Key::Up, 10)), None); assert_eq!(g.feed(&repeat(Key::Up, 2000)), None); }
    #[test] fn keys_without_a_long_press_act_at_once() {
        let mut g = GestureTracker::new(800);
        for k in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Back, Key::Home, Key::Menu, Key::LeftNext, Key::RightPrev, Key::Keyboard] {
            assert_eq!(g.feed(&press(k, 0)), Some(Gesture::Tap(k)));
            assert_eq!(g.feed(&repeat(k, 900)), None, "the driver's own repeats are not used");
            assert_eq!(g.feed(&release(k, 1000)), None);
        }
    }
    #[test] fn new_press_takes_over_from_other_key() {
        let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 0));
        assert_eq!(g.feed(&press(Key::Right, 100)), Some(Gesture::Tap(Key::Right)));
        assert_eq!(g.feed(&release(Key::Select, 150)), None);
        assert_eq!(g.held(), Some(Key::Right));
        assert_eq!(g.feed(&release(Key::Right, 200)), None);
        assert_eq!(g.held(), None);
    }
    #[test] fn a_held_key_repeats_after_a_pause_and_stops_on_release() {
        let mut g = GestureTracker::new(800);
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        assert_eq!((g.repeat_in(at(0)), g.repeat(at(0))), (None, None), "nothing held");
        g.feed(&press(Key::Down, 0));
        // The pause runs from the first look, right after the press was handled.
        assert_eq!(g.repeat_in(at(0)), Some(REPEAT_AFTER));
        assert_eq!(g.repeat(at(399)), None);
        assert_eq!(g.repeat(at(400)), Some(Gesture::Tap(Key::Down)));
        assert_eq!(g.repeat_in(at(450)), Some(REPEAT_EVERY - Duration::from_millis(50)));
        assert_eq!(g.repeat(at(500)), None);
        // One move however late the look: a slow screen never builds up a queue.
        assert_eq!(g.repeat(at(2000)), Some(Gesture::Tap(Key::Down)));
        assert_eq!(g.repeat(at(2001)), None);
        g.feed(&release(Key::Down, 2100));
        assert_eq!((g.repeat_in(at(9000)), g.repeat(at(9000))), (None, None));
    }
    #[test] fn select_never_repeats_and_reset_forgets_the_key() {
        let mut g = GestureTracker::new(800);
        let t0 = Instant::now();
        g.feed(&press(Key::Select, 0));
        assert_eq!((g.repeat_in(t0), g.held()), (None, None));
        g.feed(&press(Key::Down, 10));
        g.repeat_in(t0);
        g.reset();
        assert_eq!(g.repeat(t0 + Duration::from_secs(5)), None);
        assert_eq!(g.feed(&release(Key::Down, 20)), None);
    }
    #[test] fn zero_long_press_uses_default() { let mut g = GestureTracker::new(0); g.feed(&press(Key::Select, 0)); assert_eq!(g.feed(&release(Key::Select, 10)), Some(Gesture::Tap(Key::Select))); }
    #[test] fn clock_going_backwards_is_a_tap() { let mut g = GestureTracker::new(800); g.feed(&press(Key::Select, 5000)); assert_eq!(g.feed(&release(Key::Select, 10)), Some(Gesture::Tap(Key::Select))); }
}
