use ink_ui::{Canvas, Fonts, ListRow};
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_cal::{Date, Event, Freq, Rule, Task, Time};
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, Gesture, LocalTime, Paths, RenderCx, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::calendar::CalendarApp;
use revive_home::shell::Shell;
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-cal-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths { Paths::from_root(Some(&self.0)) }
}
impl Drop for TempRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
fn t(h: u32, m: u32) -> Time { Time::new(h, m).unwrap() }
fn tap(k: Key) -> Gesture { Gesture::Tap(k) }
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }
/// Local time on `day` at `hour`:00 (weekday 0 = Sunday, as `LocalTime` counts).
fn at(day: Date, hour: u32) -> LocalTime {
    LocalTime { year: day.year, month: day.month, day: day.day, weekday: (day.weekday() + 1) % 7, hour, minute: 0 }
}

fn agenda(root: &TempRoot) -> SharedAgenda { Rc::new(RefCell::new(Agenda::load(&root.paths()))) }
fn event(summary: &str, date: Date, time: Option<(Time, Time)>, rule: Option<Rule>) -> Event {
    Event { uid: String::new(), summary: summary.into(), date, time, rule, exdates: Vec::new() }
}
fn daily() -> Option<Rule> { Some(Rule { freq: Freq::Daily, until: None }) }

/// A focused Calendar app whose "now" is `now`.
fn app_at(agenda: &SharedAgenda, now: LocalTime) -> CalendarApp {
    let mut app = CalendarApp::new(agenda.clone());
    app.set_now(&now);
    app.set_focused(true);
    app
}
fn press(app: &mut CalendarApp, keys: &[Key]) {
    for &k in keys {
        app.on_gesture(tap(k));
    }
}
fn render_at(app: &mut CalendarApp, now: LocalTime) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now, status: &st, weather: None }, CONTENT);
    c
}

/// Simulates the on-screen keyboard's cursor (letters page) to produce key presses.
struct KbSim { row: usize, col: usize }
const BOTTOM_CENTRES: [f32; 5] = [0.75, 2.25, 5.0, 7.75, 9.25];
const LETTER_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
impl KbSim {
    /// The keyboard opens with the cursor on `q`.
    fn new() -> KbSim { KbSim { row: 1, col: 0 } }
    fn centre(&self) -> f32 { if self.row == 4 { BOTTOM_CENTRES[self.col] } else { self.col as f32 + 0.5 } }
    fn goto(&mut self, row: usize, col: usize, out: &mut Vec<Key>) {
        while self.row != row {
            let x = self.centre();
            if self.row < row {
                out.push(Key::Down);
                self.row += 1;
            } else {
                out.push(Key::Up);
                self.row -= 1;
            }
            self.col = if self.row == 4 {
                (0..5).min_by(|&a, &b| (BOTTOM_CENTRES[a] - x).abs().partial_cmp(&(BOTTOM_CENTRES[b] - x).abs()).unwrap()).unwrap()
            } else {
                (0..10).min_by(|&a, &b| ((a as f32 + 0.5) - x).abs().partial_cmp(&((b as f32 + 0.5) - x).abs()).unwrap()).unwrap()
            };
        }
        while self.col < col {
            out.push(Key::Right);
            self.col += 1;
        }
        while self.col > col {
            out.push(Key::Left);
            self.col -= 1;
        }
    }
    /// Deletes the `n` characters there are, then types `text` (letters; the first is a
    /// capital by itself, later capitals via Shift).
    fn keys(&mut self, delete: usize, text: &str) -> Vec<Key> {
        let mut out = Vec::new();
        if delete > 0 {
            self.goto(4, 3, &mut out);
            out.extend(std::iter::repeat_n(Key::Select, delete));
        }
        for (i, ch) in text.chars().enumerate() {
            if i > 0 && ch.is_ascii_uppercase() {
                self.goto(4, 0, &mut out);
                out.push(Key::Select);
            }
            let lower = ch.to_ascii_lowercase();
            let (row, col) = LETTER_ROWS.iter().enumerate().find_map(|(r, s)| s.find(lower).map(|c| (r, c))).unwrap();
            self.goto(row, col, &mut out);
            out.push(Key::Select);
        }
        out
    }
}

/// Opens the title keyboard (cursor on Title), replaces `old_len` chars with `text`, Done.
fn retitle(app: &mut CalendarApp, old_len: usize, text: &str) {
    app.on_gesture(tap(Key::Select));
    press(app, &KbSim::new().keys(old_len, text));
    app.on_gesture(tap(Key::Menu));
}

#[test]
fn add_weekly_event_through_the_ui() {
    let root = TempRoot::new("weekly");
    let paths = root.paths();
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 7), 9));
    assert_eq!(app.selected_day(), d(2026, 12, 7));
    assert_eq!(app.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    assert!(!app.editing(), "the menu first");
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(app.editing());
    retitle(&mut app, 0, "Gym");
    app.on_gesture(tap(Key::Down)); // Date
    app.on_gesture(tap(Key::Down)); // Time: 10:00 (next full hour)
    for _ in 0..16 {
        assert_eq!(app.on_gesture(tap(Key::Right)), AppAction::RedrawQuiet);
    }
    press(&mut app, &[Key::Down, Key::Down]); // Length, Repeats
    press(&mut app, &[Key::Right, Key::Right]); // Weekly
    app.on_gesture(tap(Key::Down)); // On: M already on (the event's weekday)
    press(&mut app, &[Key::Right, Key::Right, Key::Select]); // + W
    press(&mut app, &[Key::Down, Key::Down]); // Ends, Save
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(!app.editing());
    let a = agenda.borrow();
    let gym = &a.calendar.on(d(2026, 12, 9));
    assert!(gym.iter().any(|o| o.summary == "Gym" && o.time == Some((t(18, 0), t(19, 0)))), "{gym:?}");
    assert!(a.calendar.on(d(2026, 12, 8)).is_empty());
    let text = fs::read_to_string(paths.calendar_file()).unwrap();
    assert!(text.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE"), "{text}");
}

fn series(agenda: &SharedAgenda, summary: &str) -> String {
    agenda.borrow_mut().calendar.add(event(summary, d(2026, 12, 1), None, daily())).unwrap()
}

#[test]
fn edit_one_occurrence() {
    let root = TempRoot::new("one");
    let agenda = agenda(&root);
    series(&agenda, "Original");
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::RedrawQuiet); // into the agenda
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw); // editor
    retitle(&mut app, "Original".len(), "Changed");
    // Title, Date, Time (All day), Repeats, Ends, Save.
    press(&mut app, &[Key::Down; 5]);
    app.on_gesture(tap(Key::Select));
    assert!(app.asking());
    assert!(app.editing());
    app.on_gesture(tap(Key::Select)); // This event only
    assert!(!app.editing());
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.on(d(2026, 12, 10))[0].summary, "Changed");
    assert!(!cal.on(d(2026, 12, 10))[0].repeating);
    assert_eq!(cal.on(d(2026, 12, 10)).len(), 1);
    assert_eq!(cal.on(d(2026, 12, 11))[0].summary, "Original");
    assert_eq!(cal.on(d(2026, 12, 9))[0].summary, "Original");
}

#[test]
fn all_events_keeps_the_series_start() {
    let root = TempRoot::new("start");
    let agenda = agenda(&root);
    series(&agenda, "Original");
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    press(&mut app, &[Key::Select, Key::Select]);
    retitle(&mut app, "Original".len(), "Renamed");
    press(&mut app, &[Key::Down; 5]);
    app.on_gesture(tap(Key::Select));
    press(&mut app, &[Key::Down, Key::Select]); // All events in the series
    assert!(!app.editing());
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.events().len(), 1);
    assert_eq!(cal.events()[0].date, d(2026, 12, 1));
    for day in 1..=12 {
        let on = cal.on(d(2026, 12, day));
        assert_eq!(on.len(), 1, "Dec {day}");
        assert_eq!(on[0].summary, "Renamed", "Dec {day}");
    }
}

#[test]
fn all_events_with_a_new_date_moves_the_series_start() {
    let root = TempRoot::new("move");
    let agenda = agenda(&root);
    series(&agenda, "Original");
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    press(&mut app, &[Key::Select, Key::Select, Key::Down, Key::Right]); // Date: Fri 11 Dec
    press(&mut app, &[Key::Down; 4]);
    app.on_gesture(tap(Key::Select));
    press(&mut app, &[Key::Down, Key::Select]);
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.events()[0].date, d(2026, 12, 11));
    assert!(cal.on(d(2026, 12, 10)).is_empty());
}

#[test]
fn delete_all_in_series() {
    let root = TempRoot::new("delall");
    let agenda = agenda(&root);
    series(&agenda, "Original");
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &[Key::Down; 6]); // Delete
    app.on_gesture(tap(Key::Select));
    assert!(app.asking());
    // Back closes the question, not the editor.
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    assert!(app.editing() && !app.asking());
    app.on_gesture(tap(Key::Select));
    press(&mut app, &[Key::Down, Key::Select]); // All events in the series
    assert!(agenda.borrow().calendar.events().is_empty());
    assert!(!app.editing());
}

#[test]
fn delete_one_occurrence() {
    let root = TempRoot::new("delone");
    let agenda = agenda(&root);
    series(&agenda, "Original");
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &[Key::Down; 6]);
    press(&mut app, &[Key::Select, Key::Select]); // This event only
    let cal = &agenda.borrow().calendar;
    assert!(cal.on(d(2026, 12, 10)).is_empty());
    assert_eq!(cal.on(d(2026, 12, 11)).len(), 1);
}

#[test]
fn single_event_never_asks() {
    let root = TempRoot::new("single");
    let agenda = agenda(&root);
    agenda.borrow_mut().calendar.add(event("Dentist", d(2026, 12, 14), Some((t(9, 0), t(10, 0))), None)).unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    press(&mut app, &[Key::Select, Key::Select]);
    retitle(&mut app, 7, "Doctor");
    // Title, Date, Time, Length, Repeats, Ends? (hidden), Save.
    press(&mut app, &[Key::Down; 5]);
    app.on_gesture(tap(Key::Select));
    assert!(!app.asking());
    assert!(!app.editing());
    {
        let cal = &agenda.borrow().calendar;
        assert_eq!(cal.events().len(), 1);
        assert_eq!(cal.events()[0].summary, "Doctor");
        assert_eq!(cal.events()[0].time, Some((t(9, 0), t(10, 0))));
    }
    // Delete asks for a second Select, not the series question (the agenda kept focus).
    assert!(app.agenda_focused());
    app.on_gesture(tap(Key::Select));
    press(&mut app, &[Key::Down; 6]);
    app.on_gesture(tap(Key::Select));
    assert!(!app.asking());
    assert_eq!(app.message(), Some("Delete? Select again to confirm"));
    app.on_gesture(tap(Key::Select));
    assert!(agenda.borrow().calendar.events().is_empty());
}

#[test]
fn navigation_crosses_months() {
    let root = TempRoot::new("nav");
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 31), 9));
    assert_eq!(app.header(), "December 2026");
    assert_eq!(app.on_gesture(tap(Key::Right)), AppAction::Redraw);
    assert_eq!(app.selected_day(), d(2027, 1, 1));
    assert_eq!(app.header(), "January 2027");
    assert_eq!(app.on_gesture(tap(Key::RightNext)), AppAction::Redraw);
    assert_eq!(app.header(), "February 2027");
    assert_eq!(app.selected_day(), d(2027, 2, 1));
    // Within the month: quiet.
    assert_eq!(app.on_gesture(tap(Key::Right)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.selected_day(), d(2027, 2, 9));
    // Up from the first week goes to the previous week (January).
    press(&mut app, &[Key::Up]);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::Redraw);
    assert_eq!(app.selected_day(), d(2027, 1, 26));
    assert_eq!(app.on_gesture(tap(Key::LeftPrev)), AppAction::Redraw);
    assert_eq!(app.header(), "December 2026");
    assert_eq!(app.on_gesture(tap(Key::Left)), AppAction::RedrawQuiet);
    // Back on the grid is the layout's (unfocus).
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::None);
    // Focus enters again: back on today.
    app.set_focused(false);
    app.set_focused(true);
    assert_eq!(app.selected_day(), d(2026, 12, 31));
}

#[test]
fn agenda_moves_and_back_to_grid() {
    let root = TempRoot::new("agenda");
    let agenda = agenda(&root);
    agenda.borrow_mut().calendar.add(event("A", d(2026, 12, 14), Some((t(9, 0), t(10, 0))), None)).unwrap();
    agenda.borrow_mut().calendar.add(event("B", d(2026, 12, 14), None, None)).unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::RedrawQuiet);
    assert!(app.agenda_focused());
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.agenda_selected(), 1);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::RedrawQuiet); // first row → grid
    assert!(!app.agenda_focused());
    app.on_gesture(tap(Key::Select));
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::RedrawQuiet);
    assert!(!app.agenda_focused());
    // An empty day: Select stays on the grid.
    app.on_gesture(tap(Key::Right));
    app.on_gesture(tap(Key::Select));
    assert!(!app.agenda_focused());
}

#[test]
fn agenda_rows_show_times_and_repeats() {
    let root = TempRoot::new("rows");
    let agenda = agenda(&root);
    agenda.borrow_mut().calendar.add(event("Dentist", d(2026, 12, 14), Some((t(9, 0), t(10, 0))), None)).unwrap();
    agenda.borrow_mut().calendar.add(event("Holiday", d(2026, 12, 14), None, None)).unwrap();
    agenda.borrow_mut().calendar.add(event("Run", d(2026, 12, 1), Some((t(18, 0), t(19, 0))), daily())).unwrap();
    let app = app_at(&agenda, at(d(2026, 12, 14), 8));
    let rows = app.agenda_rows(d(2026, 12, 14));
    let shown: Vec<(&str, Option<&str>)> = rows.iter().map(|r| (r.text.as_str(), r.detail.as_deref())).collect();
    assert_eq!(shown, vec![("Holiday", Some("All day")), ("Dentist", Some("09:00–10:00")), ("Run", Some("18:00–19:00 ↻"))]);
}

#[test]
fn tasks_show_on_their_day() {
    let root = TempRoot::new("tasks");
    let agenda = agenda(&root);
    agenda.borrow_mut().calendar.add(event("Dentist", d(2026, 12, 14), Some((t(9, 0), t(10, 0))), None)).unwrap();
    agenda
        .borrow_mut()
        .tasks
        .add(Task { uid: String::new(), summary: "Buy milk".into(), due: Some(d(2026, 12, 14)), done: false, completed_stamp: None })
        .unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    let agenda_rows_for = |app: &CalendarApp, day| -> Vec<ListRow> { app.agenda_rows(day) };
    let rows = agenda_rows_for(&app, d(2026, 12, 14));
    assert!(rows.iter().any(|r| r.text == "Buy milk" && r.checkbox == Some(false)));
    assert_eq!(rows.last().unwrap().text, "Buy milk"); // events first
    assert!(agenda_rows_for(&app, d(2026, 12, 15)).is_empty());
    // Select on the task ticks it (a counted redraw); the cursor stays on it.
    press(&mut app, &[Key::Select, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(agenda.borrow().tasks.tasks()[0].done);
    assert!(!app.editing());
    assert_eq!(agenda_rows_for(&app, d(2026, 12, 14)).last().unwrap().checkbox, Some(true));
    app.on_gesture(tap(Key::Select));
    assert!(!agenda.borrow().tasks.tasks()[0].done);
}

#[test]
fn crowded_day_and_unset_clock() {
    const EPOCH: LocalTime = LocalTime { year: 1970, month: 1, day: 1, weekday: 4, hour: 0, minute: 0 };
    let empty_root = TempRoot::new("crowd0");
    let mut empty = app_at(&agenda(&empty_root), EPOCH);
    let base = render_at(&mut empty, EPOCH);

    let root = TempRoot::new("crowd");
    let agenda = agenda(&root);
    for i in 0..12u32 {
        let title: String = format!("{i:02} ").chars().chain("w".repeat(120).chars()).take(120).collect();
        agenda.borrow_mut().calendar.add(event(&title, d(1970, 1, 1), Some((t(6 + i, 0), t(7 + i, 0))), None)).unwrap();
    }
    let mut app = app_at(&agenda, EPOCH);
    assert_eq!(app.selected_day(), d(1970, 1, 1));
    render_at(&mut app, EPOCH);
    app.on_gesture(tap(Key::Select));
    for _ in 0..11 {
        assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    }
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::None); // last row
    assert_eq!(app.agenda_selected(), 11);
    let c = render_at(&mut app, EPOCH);
    assert!(app.agenda_top() > 0, "the list scrolled");
    // The 120-character titles are cut with "…" before the time.
    let f = Fonts::embedded();
    let style = ink_ui::TextStyle { weight: ink_ui::Weight::Regular, size: 24.0, grey: 0 };
    let row = &app.agenda_rows(d(1970, 1, 1))[11];
    let detail_w = f.measure(&ink_ui::TextStyle { size: 20.0, ..style }, row.detail.as_deref().unwrap());
    let text_w = 600 - 2 * 14 - detail_w - 8;
    let mut scratch = Canvas::new(600, 100);
    let drawn = f.draw_fit(&mut scratch, &style, 14, 40, text_w, &row.text, 8);
    assert!(drawn > 0 && drawn <= text_w && drawn < f.measure(&style, &row.text));
    assert!(f.measure(&style, &row.text) > text_w);
    for y in (0..CONTENT.y as u32).chain((CONTENT.y + CONTENT.h) as u32..800) {
        for x in 0..600u32 {
            assert_eq!(c.frame.get(x, y), base.frame.get(x, y), "pixel ({x},{y}) outside CONTENT");
        }
    }
    // The grid goes back before 1970 without trouble; an editor opens and renders.
    press(&mut app, &[Key::Back, Key::Left, Key::Up, Key::LeftPrev, Key::Menu, Key::Select]);
    assert!(app.editing());
    render_at(&mut app, EPOCH);
}

#[test]
fn new_event_defaults() {
    let root = TempRoot::new("defaults");
    let agenda = agenda(&root);
    // Today at 14:32 → 15:00; length 1 h; not repeating.
    let mut now = at(d(2026, 12, 14), 14);
    now.minute = 32;
    let mut app = app_at(&agenda, now);
    press(&mut app, &[Key::Menu, Key::Select]); // Menu → New event
    retitle(&mut app, 0, "a");
    press(&mut app, &[Key::Down; 5]); // Date, Time, Length, Repeats, Save
    app.on_gesture(tap(Key::Select));
    // Another day → 09:00.
    press(&mut app, &[Key::Right, Key::Menu, Key::Select]);
    retitle(&mut app, 0, "b");
    press(&mut app, &[Key::Down; 5]);
    app.on_gesture(tap(Key::Select));
    let cal = &agenda.borrow().calendar;
    let a = &cal.on(d(2026, 12, 14))[0];
    assert_eq!((a.summary.as_str(), a.time, a.repeating), ("A", Some((t(15, 0), t(16, 0))), false));
    let b = &cal.on(d(2026, 12, 15))[0];
    assert_eq!((b.summary.as_str(), b.time), ("B", Some((t(9, 0), t(10, 0)))));
}

#[test]
fn read_only_calendar_turns_editing_off() {
    let root = TempRoot::new("ro");
    let paths = root.paths();
    fs::create_dir_all(paths.data_dir()).unwrap();
    fs::write(paths.calendar_file(), [0xff, 0xfe, 0x00]).unwrap();
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    assert_eq!(app.message(), Some("calendar.ics could not be read; editing is off"));
    press(&mut app, &[Key::Menu, Key::Select]); // Menu → New event
    assert!(!app.editing());
    render_at(&mut app, at(d(2026, 12, 14), 8));
    assert_eq!(fs::read(paths.calendar_file()).unwrap(), vec![0xff, 0xfe, 0x00]);
}

#[test]
fn back_in_editor_discards() {
    let root = TempRoot::new("discard");
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    press(&mut app, &[Key::Menu, Key::Select]); // Menu → New event
    retitle(&mut app, 0, "x");
    // A changed form asks first.
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::RedrawQuiet);
    assert!(app.editing() && app.message().is_some());
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    assert!(!app.editing());
    assert!(agenda.borrow().calendar.events().is_empty());
}

#[test]
fn the_menu_goes_back_to_today_and_closes() {
    let root = TempRoot::new("menu");
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 8));
    press(&mut app, &[Key::RightNext, Key::Down]);
    assert_ne!(app.selected_day(), d(2026, 12, 14));
    press(&mut app, &[Key::Menu, Key::Back]);
    assert_ne!(app.selected_day(), d(2026, 12, 14), "closed, nothing chosen");
    press(&mut app, &[Key::Menu, Key::Down, Key::Select]);
    assert_eq!(app.selected_day(), d(2026, 12, 14));
    render_at(&mut app, at(d(2026, 12, 14), 8));
}

#[test]
fn calendar_tab_in_the_shell() {
    let root = TempRoot::new("shell");
    let agenda = agenda(&root);
    let now = at(d(2026, 12, 14), 8);
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], now, status(), agenda.clone(), &root.paths(), System::unavailable());
    shell.on_gesture(tap(Key::Right));
    shell.on_gesture(tap(Key::Right));
    assert_eq!(shell.tab_titles()[shell.selected()], "Calendar");
    shell.render();
    shell.on_gesture(tap(Key::Down)); // focus the grid
    shell.on_gesture(tap(Key::Right)); // moves the day, not the tab
    assert_eq!(shell.tab_titles()[shell.selected()], "Calendar");
    shell.on_gesture(tap(Key::Menu));
    shell.on_gesture(tap(Key::Select)); // New event
    shell.render();
    // Home keeps the editor; coming back finds it.
    shell.on_gesture(tap(Key::Home));
    shell.render();
    shell.on_gesture(tap(Key::Right));
    shell.on_gesture(tap(Key::Right));
    shell.on_gesture(tap(Key::Down));
    shell.on_gesture(tap(Key::Select)); // Title → keyboard
    shell.on_gesture(tap(Key::Select)); // q
    shell.on_gesture(tap(Key::Menu));
    for _ in 0..5 {
        shell.on_gesture(tap(Key::Down));
    }
    shell.on_gesture(tap(Key::Select));
    shell.render();
    {
        let cal = &agenda.borrow().calendar;
        assert_eq!(cal.events().len(), 1);
        assert_eq!(cal.events()[0].summary, "Q");
        assert_eq!(cal.events()[0].date, d(2026, 12, 15));
    }
    // Back on the grid unfocuses; Left/Right switch tabs again.
    shell.on_gesture(tap(Key::Back));
    shell.on_gesture(tap(Key::Right));
    assert_eq!(shell.tab_titles()[shell.selected()], "Tasks");
}

#[test]
fn all_events_to_never_makes_a_single_event_on_the_opened_day() {
    let root = TempRoot::new("never");
    let agenda = agenda(&root);
    let uid = series(&agenda, "Walk");
    agenda.borrow_mut().calendar.delete_one(&uid, d(2026, 12, 1)).unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 10), 9));
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &[Key::Down, Key::Down, Key::Down, Key::Left]); // Repeats: Never
    press(&mut app, &[Key::Down, Key::Select]); // Save → question
    press(&mut app, &[Key::Down, Key::Select]); // All events in the series
    assert!(!app.editing(), "{:?}", app.message());
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.events().len(), 1);
    assert_eq!((cal.events()[0].date, cal.events()[0].rule.clone()), (d(2026, 12, 10), None));
    assert_eq!(cal.on(d(2026, 12, 10))[0].summary, "Walk");
}

#[test]
fn all_events_onto_an_excluded_day_still_shows_it() {
    let root = TempRoot::new("ontoex");
    let agenda = agenda(&root);
    let uid = series(&agenda, "Walk");
    agenda.borrow_mut().calendar.delete_one(&uid, d(2026, 12, 5)).unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 4), 9));
    press(&mut app, &[Key::Select, Key::Select, Key::Down, Key::Right]); // Date: Sat 5 Dec
    press(&mut app, &[Key::Down; 4]); // Time, Repeats, Ends, Save
    press(&mut app, &[Key::Select, Key::Down, Key::Select]);
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.events()[0].date, d(2026, 12, 5));
    assert_eq!(cal.on(d(2026, 12, 5)).len(), 1);
}

#[test]
fn all_events_unticking_the_start_weekday_moves_the_start() {
    let root = TempRoot::new("untick");
    let agenda = agenda(&root);
    let mut mon = [false; 7];
    mon[0] = true;
    let rule = Some(Rule { freq: Freq::Weekly { days: mon }, until: None });
    agenda.borrow_mut().calendar.add(event("Choir", d(2026, 12, 7), None, rule)).unwrap();
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 9));
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &[Key::Down; 4]); // On (cursor on M)
    press(&mut app, &[Key::Select, Key::Right, Key::Right, Key::Select]); // M off, W on
    press(&mut app, &[Key::Down, Key::Down, Key::Select, Key::Down, Key::Select]); // Save → All
    let cal = &agenda.borrow().calendar;
    assert_eq!(cal.events()[0].date, d(2026, 12, 9));
    assert!(cal.on(d(2026, 12, 7)).is_empty());
    assert!(cal.on(d(2026, 12, 14)).is_empty());
    assert_eq!(cal.on(d(2026, 12, 16)).len(), 1);
}

#[test]
fn failed_save_keeps_the_editor_with_the_reason() {
    let root = TempRoot::new("fail");
    let paths = root.paths();
    fs::create_dir_all(paths.data_dir().join("calendar.ics.tmp")).unwrap();
    let agenda = agenda(&root);
    let mut app = app_at(&agenda, at(d(2026, 12, 14), 9));
    press(&mut app, &[Key::Menu, Key::Select]); // Menu → New event
    retitle(&mut app, 0, "x");
    press(&mut app, &[Key::Down; 5]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(app.editing());
    assert!(app.message().unwrap().starts_with("Could not save: "), "{:?}", app.message());
    render_at(&mut app, at(d(2026, 12, 14), 9));
}

#[test]
fn an_event_from_another_calendar_is_shown_but_not_edited() {
    let root = TempRoot::new("other");
    let dir = root.paths().calendars_dir();
    fs::create_dir_all(&dir).unwrap();
    // Within the range laid out around the real today.
    let now = revive_core::local_now();
    let day = Agenda::today(&now);
    fs::write(dir.join("g.ics"), format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:g\r\nSUMMARY:Fair\r\nDTSTART;VALUE=DATE:{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", day.to_ymd())).unwrap();
    let mut app = CalendarApp::new(agenda(&root));
    app.set_now(&now);
    app.set_focused(true);
    assert_eq!(app.agenda_rows(day)[0].text, "Fair");
    app.on_gesture(Gesture::Tap(Key::Select));
    app.on_gesture(Gesture::Tap(Key::Select));
    assert!(!app.editing());
    assert_eq!(app.message(), Some(revive_home::calendar::OTHER_CALENDAR));
}
