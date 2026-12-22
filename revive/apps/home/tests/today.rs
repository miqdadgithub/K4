use ink_ui::{Canvas, Fonts, SCREEN_H, TAB_BAR_H};
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_cal::{Date, Event, Freq, Rule, Task, Time};
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::books::{Library, SharedLibrary, NOT_INSTALLED};
use revive_home::shell::Shell;
use revive_home::today::TodayApp;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-today-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths { Paths::from_root(Some(&self.0)) }
}
impl Drop for TempRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

const FRIDAY: LocalTime = LocalTime { year: 2026, month: 12, day: 11, weekday: 4, hour: 9, minute: 0 };
fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
fn t(h: u32, m: u32) -> Time { Time::new(h, m).unwrap() }
fn tap(k: Key) -> Gesture { Gesture::Tap(k) }
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }

fn agenda(root: &TempRoot) -> SharedAgenda { Rc::new(RefCell::new(Agenda::load(&root.paths()))) }
fn add_task(a: &SharedAgenda, summary: &str, due: Option<Date>) -> String {
    a.borrow_mut().tasks.add(Task { uid: String::new(), summary: summary.into(), due, done: false, completed_stamp: None }).unwrap()
}
fn add_event(a: &SharedAgenda, summary: &str, date: Date, time: Option<(Time, Time)>, rule: Option<Rule>) {
    a.borrow_mut().calendar.add(Event { uid: String::new(), summary: summary.into(), date, time, rule, exdates: vec![] }).unwrap();
}
/// Event 09:00 "Standup", all-day "Holiday", overdue "Taxes", due today "Milk".
fn sample(a: &SharedAgenda) {
    add_event(a, "Standup", d(2026, 12, 11), Some((t(9, 0), t(9, 15))), None);
    add_event(a, "Holiday", d(2026, 12, 11), None, None);
    add_task(a, "Taxes", Some(d(2026, 12, 1)));
    add_task(a, "Milk", Some(d(2026, 12, 11)));
    add_task(a, "Later", Some(d(2026, 12, 20)));
    add_task(a, "Someday", None);
}
/// No books: the documents folder does not exist.
fn no_books() -> SharedLibrary { Library::new(PathBuf::from("/nonexistent/revive-documents"), None, Rc::new(Fonts::embedded())).shared() }
fn today_app(a: &SharedAgenda) -> TodayApp {
    let mut app = TodayApp::new(a.clone(), no_books(), PathBuf::from("/nonexistent/revive-covers"));
    app.set_now(&FRIDAY);
    app
}
fn card_texts(app: &TodayApp) -> Vec<String> { app.card_rows().into_iter().map(|r| r.text).collect() }
fn render(app: &mut TodayApp) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: FRIDAY, status: &st, weather: None }, CONTENT);
    c
}
fn render_named(app: &mut TodayApp, name: &str) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings { user_name: name.into(), ..Settings::default() };
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: FRIDAY, status: &st, weather: None }, CONTENT);
    c
}
fn done(a: &SharedAgenda, summary: &str) -> bool {
    a.borrow().tasks.tasks().iter().find(|t| t.summary == summary).unwrap().done
}

// ---------------------------------------------------------------- brief tests

#[test]
fn greeting_shows_the_name_and_long_names_stay_inside() {
    let root = TempRoot::new("name");
    let a = agenda(&root);
    // The greeting line's band (baseline 181 under the clock and the date).
    let ink = |c: &Canvas| (160..190u32).flat_map(|y| (0..600u32).map(move |x| (x, y))).filter(|&(x, y)| c.frame.get(x, y) < 128).count();
    let plain = render_named(&mut today_app(&a), "");
    let named = render_named(&mut today_app(&a), "Alex");
    assert!(ink(&named) > ink(&plain) + 50, "the name is drawn");
    assert_eq!(ink(&render_named(&mut today_app(&a), "   ")), ink(&plain), "a blank name is no name");
    let long = render_named(&mut today_app(&a), &"Alex ".repeat(30));
    for y in 155..195 {
        for x in 600 - 22..600 {
            assert_eq!(long.frame.get(x, y), 255, "pixel {x},{y} past the margin");
        }
    }
    // The cut name runs to the right margin.
    let right = (160..190u32).flat_map(|y| (0..600u32).map(move |x| (x, y))).filter(|&(x, y)| long.frame.get(x, y) < 128).map(|(x, _)| x).max();
    assert!(right.unwrap() > 540, "line runs to the right margin: {right:?}");
}

#[test]
fn today_lists_events_then_tasks() {
    let root = TempRoot::new("list");
    let a = agenda(&root);
    sample(&a);
    let app = today_app(&a);
    assert_eq!(card_texts(&app), ["Holiday", "Standup", "Taxes", "Milk"]);
    let rows = app.card_rows();
    assert_eq!(rows[0].detail.as_deref(), Some("All day"));
    assert_eq!(rows[1].detail.as_deref(), Some("09:00–09:15"));
    assert_eq!(rows[2].detail.as_deref(), Some("overdue"));
    assert_eq!(rows[2].checkbox, Some(false));
    assert_eq!((rows[3].checkbox, rows[3].muted), (Some(false), false));
    assert_eq!((rows[0].checkbox, rows[1].checkbox), (None, None));
}

#[test]
fn what_is_over_is_grey_and_the_next_event_is_named() {
    let root = TempRoot::new("next");
    let a = agenda(&root);
    let mut app = today_app(&a);
    app.set_now(&LocalTime { hour: 12, minute: 0, ..FRIDAY });
    add_event(&a, "Standup", d(2026, 12, 11), Some((t(9, 0), t(9, 15))), None);
    add_event(&a, "Dentist", d(2026, 12, 14), Some((t(10, 0), t(11, 0))), None);
    let rows: Vec<_> = app.card_rows().into_iter().map(|r| (r.text, r.detail.unwrap_or_default(), r.muted)).collect();
    assert_eq!(rows, [("Standup".to_string(), "09:00–09:15".to_string(), true), ("Next: Dentist".into(), "Mon 14 Dec · 10:00".into(), true)]);
    // Something still to come today: that is enough. A party lasts into the night.
    add_event(&a, "Party", d(2026, 12, 11), Some((t(22, 0), t(2, 0))), None);
    let rows: Vec<_> = app.card_rows().into_iter().map(|r| (r.text, r.muted)).collect();
    assert_eq!(rows, [("Standup".to_string(), true), ("Party".into(), false)]);
}

#[test]
fn tick_from_today() {
    let root = TempRoot::new("tick");
    let a = agenda(&root);
    sample(&a);
    let mut app = today_app(&a);
    assert!(app.takes_focus());
    app.set_focused(true);
    assert_eq!(app.cursor(), Some(2), "starts on the first task, skipping events");
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.cursor(), Some(3));
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(done(&a, "Milk"));
    // Done today: still listed, ticked and muted.
    let milk = app.card_rows().into_iter().find(|r| r.text == "Milk").unwrap();
    assert_eq!((milk.checkbox, milk.muted), (Some(true), true));
    render(&mut app);
}

#[test]
fn more_than_five_shows_more_row() {
    let root = TempRoot::new("more");
    let a = agenda(&root);
    for i in 0..8 {
        add_task(&a, &format!("Task {i}"), Some(d(2026, 12, 11)));
    }
    let app = today_app(&a);
    let rows = app.card_rows();
    assert_eq!(rows.len(), 5);
    assert_eq!(card_texts(&app).last().unwrap(), "+4 more");
    assert!(rows[4].muted);
    // Exactly five fit without a "more" row.
    let root = TempRoot::new("five");
    let a = agenda(&root);
    for i in 0..5 {
        add_task(&a, &format!("Task {i}"), Some(d(2026, 12, 11)));
    }
    assert_eq!(card_texts(&today_app(&a)), ["Task 0", "Task 1", "Task 2", "Task 3", "Task 4"]);
}

#[test]
fn more_row_switches_to_calendar() {
    let root = TempRoot::new("switch");
    let a = agenda(&root);
    for i in 0..6 {
        add_event(&a, &format!("Event {i}"), d(2026, 12, 11), Some((t(8 + i, 0), t(9 + i, 0))), None);
    }
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), a.clone(), &root.paths(), System::unavailable());
    shell.render();
    // Only the "+2 more" row can take the cursor.
    shell.on_gesture(tap(Key::Down));
    assert_eq!(shell.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(shell.selected(), 2);
    shell.render();
    // Focus went back to the tab bar: Right moves on to Tasks.
    shell.on_gesture(tap(Key::Right));
    assert_eq!(shell.selected(), 3);
}

#[test]
fn empty_card_unchanged() {
    let root = TempRoot::new("empty");
    let a = agenda(&root);
    let mut app = today_app(&a);
    assert_eq!(card_texts(&app), ["Nothing planned today"]);
    assert!(!app.takes_focus());
    render(&mut app);
}

#[test]
fn card_never_leaves_content() {
    let empty_root = TempRoot::new("empty-render");
    let mut empty = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), agenda(&empty_root), &empty_root.paths(), System::unavailable());
    empty.render();
    let root = TempRoot::new("crowded");
    let a = agenda(&root);
    for i in 0..25 {
        add_event(&a, &"x".repeat(120 - i), d(2026, 12, 11), None, None);
        add_task(&a, &format!("Task {i} {}", "y".repeat(110)), Some(d(2026, 12, 11)));
    }
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), a.clone(), &root.paths(), System::unavailable());
    shell.render();
    let (w, top) = (600usize, (SCREEN_H - TAB_BAR_H) as usize);
    let full = &shell.canvas.frame.pixels;
    assert_eq!(&full[top * w..], &empty.canvas.frame.pixels[top * w..], "tab bar untouched");
    // Nothing drawn in the right margin, outside the card.
    for y in CONTENT.y as usize..top {
        assert_eq!(full[y * w + 599], 255, "right edge at y={y}");
    }
}

// ---------------------------------------------------------------- more

#[test]
fn repeating_events_and_12_hour_clock() {
    let root = TempRoot::new("repeat");
    let a = agenda(&root);
    let rule = Rule { freq: Freq::Daily, until: None };
    add_event(&a, "Walk", d(2026, 12, 1), Some((t(14, 0), t(15, 30))), Some(rule));
    add_event(&a, "Fair", d(2026, 12, 11), None, Some(Rule { freq: Freq::Yearly, until: None }));
    let mut app = today_app(&a);
    assert_eq!(app.card_rows()[0].detail.as_deref(), Some("All day ↻"));
    assert_eq!(app.card_rows()[1].detail.as_deref(), Some("14:00–15:30 ↻"));
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings { clock_24h: false, ..Settings::default() };
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: FRIDAY, status: &st, weather: None }, CONTENT);
    let detail = app.card_rows()[1].detail.clone().unwrap();
    assert!(detail.contains("PM") || detail.contains("pm"), "{detail}");
    assert!(!app.takes_focus(), "events alone cannot take the cursor");
}

#[test]
fn up_down_skip_events_and_leave_at_the_top() {
    let root = TempRoot::new("nav");
    let a = agenda(&root);
    add_task(&a, "Taxes", Some(d(2026, 12, 1)));
    add_event(&a, "Standup", d(2026, 12, 11), Some((t(9, 0), t(9, 15))), None);
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(card_texts(&app), ["Standup", "Taxes", "Milk"]);
    assert_eq!(app.cursor(), Some(1));
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::None, "already on the last row");
    assert_eq!(app.cursor(), Some(2));
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::None, "Up past the first task leaves");
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::None);
    for k in [Key::Left, Key::Right, Key::Menu] {
        assert_eq!(app.on_gesture(tap(k)), AppAction::None);
    }
}

#[test]
fn cursor_after_ticking() {
    let root = TempRoot::new("after");
    let a = agenda(&root);
    add_task(&a, "Taxes", Some(d(2026, 12, 1)));
    add_task(&a, "Bills", Some(d(2026, 12, 2)));
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(card_texts(&app), ["Taxes", "Bills", "Milk"]);
    // Ticking an overdue task drops it; the cursor stays on row 0 (now "Bills").
    app.on_gesture(tap(Key::Select));
    assert!(done(&a, "Taxes"));
    assert_eq!(card_texts(&app), ["Bills", "Milk"]);
    assert_eq!(app.cursor(), Some(0));
    // Last row: ticked "Milk" stays (done today) and the cursor stays on it; untick.
    app.on_gesture(tap(Key::Down));
    app.on_gesture(tap(Key::Select));
    assert!(done(&a, "Milk"));
    assert_eq!(app.cursor(), Some(1));
    app.on_gesture(tap(Key::Select));
    assert!(!done(&a, "Milk"));
    // Ticking the last overdue task when it is the last row moves to the previous row.
    let root = TempRoot::new("after2");
    let a = agenda(&root);
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    add_task(&a, "Taxes", Some(d(2026, 12, 1)));
    add_task(&a, "Bills", Some(d(2026, 12, 2)));
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(card_texts(&app), ["Taxes", "Bills", "Milk"]);
    app.on_gesture(tap(Key::Down));
    app.on_gesture(tap(Key::Select)); // Bills done → gone; cursor stays on index 1 ("Milk")
    assert_eq!(card_texts(&app), ["Taxes", "Milk"]);
    assert_eq!(app.cursor(), Some(1));
}

#[test]
fn ticking_the_only_task_away_leaves_no_cursor() {
    let root = TempRoot::new("only");
    let a = agenda(&root);
    add_event(&a, "Standup", d(2026, 12, 11), Some((t(9, 0), t(9, 15))), None);
    add_task(&a, "Taxes", Some(d(2026, 12, 1)));
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(card_texts(&app), ["Standup"]);
    assert_eq!(app.cursor(), None);
    assert!(!app.takes_focus());
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::None);
    render(&mut app);
}

#[test]
fn failed_save_shows_a_message_under_the_card() {
    let root = TempRoot::new("fail");
    let a = agenda(&root);
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    // A directory where the temporary file goes: saving cannot work any more.
    fs::create_dir_all(root.paths().data_dir().join("tasks.ics.tmp")).unwrap();
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(!done(&a, "Milk"));
    assert!(app.message().unwrap().starts_with("Could not save: "), "{:?}", app.message());
    let with = render(&mut app);
    // Any key clears it; leaving the card does too.
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::Redraw);
    assert_eq!(app.message(), None);
    let without = render(&mut app);
    assert_ne!(with.frame.pixels, without.frame.pixels);
    app.on_gesture(tap(Key::Select));
    assert!(app.message().is_some());
    app.set_focused(false);
    assert_eq!(app.message(), None);
}

#[test]
fn read_only_tasks_cannot_be_ticked() {
    let root = TempRoot::new("ro");
    let a = agenda(&root);
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    // The file turns unreadable after loading: the next edit finds it and refuses.
    fs::write(root.paths().tasks_file(), [0xff, 0xfe, 0x00]).unwrap();
    let mut app = today_app(&a);
    app.set_focused(true);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(!done(&a, "Milk"));
    assert!(app.message().is_some());
}

#[test]
fn card_grows_with_rows() {
    let root = TempRoot::new("grow");
    let a = agenda(&root);
    let mut app = today_app(&a);
    let empty = render(&mut app);
    add_task(&a, "Milk", Some(d(2026, 12, 11)));
    let one = render(&mut app);
    add_task(&a, "Bread", Some(d(2026, 12, 11)));
    let two = render(&mut app);
    // The card's bottom border: the lowest black pixel in the middle column.
    let bottom = |c: &Canvas| (CONTENT.y..SCREEN_H - TAB_BAR_H).rev().find(|&y| c.frame.get(300, y as u32) == 0).unwrap();
    assert_eq!(bottom(&two) - bottom(&one), 44);
    assert!(bottom(&one) > bottom(&empty));
    // The greeting and clock above the card do not move.
    let w = 600usize;
    let card_top = (CONTENT.y + 163) as usize;
    assert_eq!(&empty.frame.pixels[..card_top * w], &two.frame.pixels[..card_top * w]);
}

#[test]
fn down_from_home_tab_focuses_the_card() {
    let root = TempRoot::new("shell");
    let a = agenda(&root);
    sample(&a);
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), a.clone(), &root.paths(), System::unavailable());
    shell.render();
    assert_eq!(shell.on_gesture(tap(Key::Down)), AppAction::Redraw);
    assert_eq!(shell.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(shell.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(done(&a, "Milk"));
    shell.render();
    // Up twice: to "Taxes", then out to the tab bar; Right goes to Read.
    shell.on_gesture(tap(Key::Up));
    shell.on_gesture(tap(Key::Up));
    shell.on_gesture(tap(Key::Right));
    assert_eq!(shell.selected(), 1);
}

#[test]
fn ticking_the_last_task_from_the_shell_leaves_the_card() {
    let root = TempRoot::new("shell-last");
    let a = agenda(&root);
    add_event(&a, "Standup", d(2026, 12, 11), Some((t(9, 0), t(9, 15))), None);
    add_task(&a, "Taxes", Some(d(2026, 12, 1)));
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), a.clone(), &root.paths(), System::unavailable());
    shell.render();
    shell.on_gesture(tap(Key::Down));
    assert!(shell.focused());
    assert_eq!(shell.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(done(&a, "Taxes"));
    assert!(!shell.focused(), "nothing left to select: back on the tab bar");
    // Down does nothing, Right switches at once.
    assert_eq!(shell.on_gesture(tap(Key::Down)), AppAction::None);
    shell.on_gesture(tap(Key::Right));
    assert_eq!(shell.selected(), 1);
}

// ---------------------------------------------------------------- continue reading

fn koreader() -> AppManifest {
    AppManifest {
        id: "koreader".into(),
        name: "KOReader".into(),
        exec: PathBuf::from("/mnt/us/koreader/koreader.sh"),
        args: vec![],
        icon: None,
        placement: Placement::Tab,
        handles_power: true,
    }
}
/// A book under `root/documents` with a KOReader sidecar at `percent`, read `age_s` ago.
fn read_book(root: &TempRoot, rel: &str, percent: f32, age_s: u64) -> PathBuf {
    let docs = root.paths().documents_dir();
    let book = docs.join(rel);
    fs::create_dir_all(book.parent().unwrap()).unwrap();
    fs::write(&book, b"x").unwrap();
    let (stem, ext) = rel.rsplit_once('.').unwrap();
    let meta = docs.join(format!("{stem}.sdr/metadata.{ext}.lua"));
    fs::create_dir_all(meta.parent().unwrap()).unwrap();
    fs::write(&meta, format!("return {{\n    [\"percent_finished\"] = {percent},\n}}\n")).unwrap();
    fs::File::options().write(true).open(&meta).unwrap().set_modified(SystemTime::now() - Duration::from_secs(age_s)).unwrap();
    book
}
fn reading_app(root: &TempRoot, a: &SharedAgenda, with_koreader: bool) -> TodayApp {
    let library = Library::new(root.paths().documents_dir(), with_koreader.then(koreader), Rc::new(Fonts::embedded())).shared();
    let mut app = TodayApp::new(a.clone(), library, root.paths().covers_dir());
    app.set_now(&FRIDAY);
    app
}
fn opens(path: &Path) -> AppAction {
    AppAction::Handoff(Handoff::LaunchExternal {
        program: "/mnt/us/koreader/koreader.sh".into(),
        args: vec![path.to_string_lossy().into_owned()],
        handles_power: true,
    })
}

#[test]
fn continue_reading_opens_the_latest_unfinished_book() {
    let root = TempRoot::new("continue");
    let a = agenda(&root);
    read_book(&root, "Older.epub", 0.3, 500);
    let latest = read_book(&root, "Books/Latest.pdf", 0.42, 50);
    read_book(&root, "Finished.epub", 1.0, 5);
    let mut app = reading_app(&root, &a, true);
    assert!(!app.takes_focus(), "nothing known before the first render");
    render(&mut app);
    assert_eq!(app.continue_book().map(|b| b.title), Some("Latest".to_string()));
    assert!(app.takes_focus(), "the card alone takes the cursor");
    app.set_focused(true);
    assert_eq!(app.cursor(), None, "on the book, not a task row");
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&latest));
}

#[test]
fn the_cursor_moves_between_the_book_and_the_tasks() {
    let root = TempRoot::new("continue-tasks");
    let a = agenda(&root);
    sample(&a);
    let book = read_book(&root, "Book.epub", 0.5, 50);
    let mut app = reading_app(&root, &a, true);
    render(&mut app);
    app.set_focused(true);
    assert_eq!(app.cursor(), None, "focus starts on the book at the top");
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.cursor(), Some(2), "then the first task");
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(done(&a, "Taxes"), "ticking still works");
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::RedrawQuiet);
    assert_eq!(app.cursor(), None);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::None, "Up from the book leaves for the tab bar");
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&book));
}

#[test]
fn the_card_pushes_today_down_and_never_leaves_content() {
    let root = TempRoot::new("continue-draw");
    let a = agenda(&root);
    sample(&a);
    let plain = render(&mut today_app(&a));
    read_book(&root, "Book.epub", 0.5, 50);
    let mut app = reading_app(&root, &a, true);
    let with_book = render(&mut app);
    let bottom = |c: &Canvas| (0..800u32).rev().find(|&y| (0..600u32).any(|x| c.frame.get(x, y) < 128)).unwrap();
    assert!(bottom(&with_book) > bottom(&plain));
    assert!(bottom(&with_book) < (SCREEN_H - TAB_BAR_H) as u32);
}

#[test]
fn without_koreader_the_book_says_so() {
    let root = TempRoot::new("continue-missing");
    let a = agenda(&root);
    read_book(&root, "Book.epub", 0.5, 50);
    let mut app = reading_app(&root, &a, false);
    render(&mut app);
    app.set_focused(true);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(app.message(), Some(NOT_INSTALLED));
}
