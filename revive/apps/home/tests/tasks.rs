use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, WifiState};
use revive_cal::{Date, Task};
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, Gesture, LocalTime, Paths, RenderCx, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::shell::{Presenter, Shell, Update};
use revive_home::tasks::TasksApp;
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
        let p = std::env::temp_dir().join(format!("revive-home-tasks-{}-{name}-{n}", std::process::id()));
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
fn tap(k: Key) -> Gesture { Gesture::Tap(k) }
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }

fn agenda(root: &TempRoot) -> SharedAgenda { Rc::new(RefCell::new(Agenda::load(&root.paths()))) }
fn add(a: &SharedAgenda, summary: &str, due: Option<Date>) {
    a.borrow_mut().tasks.add(Task { uid: String::new(), summary: summary.into(), due, done: false, completed_stamp: None }).unwrap();
}
fn press(app: &mut TasksApp, keys: &[Key]) {
    for &k in keys {
        app.on_gesture(tap(k));
    }
}
fn render(app: &mut TasksApp) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: FRIDAY, status: &st, weather: None }, CONTENT);
    c
}
/// From the keyboard's start key `q`: type "milk".
const MILK: [Key; 18] = [
    Key::Down, Key::Down, Key::Right, Key::Right, Key::Right, Key::Right, Key::Right, Key::Right, Key::Select, // m
    Key::Up, Key::Up, Key::Right, Key::Select, // i
    Key::Down, Key::Right, Key::Select, // l
    Key::Left, Key::Select, // k
];

#[test]
fn agenda_today_falls_back_for_impossible_time() {
    assert_eq!(Agenda::today(&FRIDAY), d(2026, 12, 11));
    let bad = LocalTime { month: 13, ..FRIDAY };
    assert_eq!(Agenda::today(&bad), d(1970, 1, 1));
}

#[test]
fn add_task_through_the_ui() {
    let root = TempRoot::new("add");
    let paths = root.paths();
    let agenda = agenda(&root);
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), agenda.clone(), &root.paths(), System::unavailable());
    for k in [Key::Right, Key::Right, Key::Right] {
        shell.on_gesture(tap(k));
    }
    assert_eq!(shell.tab_titles()[shell.selected()], "Tasks");
    shell.render();
    shell.on_gesture(tap(Key::Down)); // focus the list, on "New task"
    shell.on_gesture(tap(Key::Select)); // editor
    shell.on_gesture(tap(Key::Select)); // Title → keyboard
    for k in MILK {
        assert_ne!(shell.on_gesture(tap(k)), AppAction::None);
    }
    shell.on_gesture(tap(Key::Menu)); // Done
    shell.on_gesture(tap(Key::Down)); // Due
    shell.on_gesture(tap(Key::Down)); // Save
    shell.on_gesture(tap(Key::Select));
    assert_eq!(agenda.borrow().tasks.tasks()[0].summary, "Milk");
    assert!(fs::read_to_string(paths.tasks_file()).unwrap().contains("SUMMARY:Milk"));
    shell.render();
}

#[test]
fn due_choice_steps_from_none() {
    let root = TempRoot::new("due");
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    render(&mut app); // learns today = Fri 11 Dec
    app.set_focused(true);
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &MILK);
    press(&mut app, &[Key::Menu, Key::Down, Key::Left, Key::Right, Key::Right, Key::Right, Key::Left, Key::Down, Key::Select]);
    assert_eq!(agenda.borrow().tasks.tasks()[0].due, Some(d(2026, 12, 12)));
}

#[test]
fn select_ticks_and_unticks() {
    let root = TempRoot::new("tick");
    let agenda = agenda(&root);
    add(&agenda, "bread", None);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    app.on_gesture(tap(Key::Down));
    app.on_gesture(tap(Key::Select));
    assert!(agenda.borrow().tasks.tasks()[0].done);
    // The last open task was ticked: the cursor goes back up to "New task".
    assert_eq!(app.selected_uid(), None);
    app.on_gesture(tap(Key::Down)); // skips "No tasks" and "Done"
    let uid = agenda.borrow().tasks.tasks()[0].uid.clone();
    assert_eq!(app.selected_uid(), Some(uid.clone()));
    app.on_gesture(tap(Key::Select));
    assert!(!agenda.borrow().tasks.tasks()[0].done);
    // Unticking follows the task back into the open list.
    assert_eq!(app.selected_uid(), Some(uid));
}

fn uid_of(a: &SharedAgenda, summary: &str) -> String {
    a.borrow().tasks.tasks().iter().find(|t| t.summary == summary).unwrap().uid.clone()
}

#[test]
fn tick_moves_to_next_open_task_then_previous() {
    let root = TempRoot::new("ticknext");
    let agenda = agenda(&root);
    for s in ["a", "b", "c"] {
        add(&agenda, s, None);
    }
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    press(&mut app, &[Key::Down, Key::Down]); // on "b"
    app.on_gesture(tap(Key::Select));
    assert_eq!(app.selected_uid(), Some(uid_of(&agenda, "c")));
    app.on_gesture(tap(Key::Select)); // "c" was the last open task
    assert_eq!(app.selected_uid(), Some(uid_of(&agenda, "a")));
}

#[test]
fn cursor_is_clamped_when_the_list_shrinks_outside() {
    let root = TempRoot::new("shrink");
    let agenda = agenda(&root);
    for s in ["a", "b", "c"] {
        add(&agenda, s, None);
    }
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    press(&mut app, &[Key::Down, Key::Down, Key::Down]); // on "c"
    for s in ["b", "c"] {
        let uid = uid_of(&agenda, s);
        agenda.borrow_mut().tasks.delete(&uid).unwrap();
    }
    app.on_gesture(tap(Key::Select)); // acts on the last row left: "a"
    assert!(agenda.borrow().tasks.tasks()[0].done);
    assert!(!app.editing());
}

#[test]
fn editor_survives_leaving_the_tab() {
    let root = TempRoot::new("home");
    let agenda = agenda(&root);
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), agenda.clone(), &root.paths(), System::unavailable());
    shell.render();
    for k in [Key::Right, Key::Right, Key::Right, Key::Down, Key::Select, Key::Select] {
        shell.on_gesture(tap(k));
    }
    for k in MILK {
        shell.on_gesture(tap(k));
    }
    shell.on_gesture(tap(Key::Home));
    assert_eq!(shell.selected(), 0);
    shell.render();
    for k in [Key::Right, Key::Right, Key::Right, Key::Down] {
        shell.on_gesture(tap(k));
    }
    shell.render();
    // Still in the keyboard with "milk": Done, then Save.
    for k in [Key::Menu, Key::Down, Key::Down, Key::Select] {
        shell.on_gesture(tap(k));
    }
    assert_eq!(agenda.borrow().tasks.tasks()[0].summary, "Milk");
}

struct FakeDisplay(Vec<(Rect, Refresh)>);
impl Display for FakeDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> { self.0.push((rect, mode)); Ok(()) }
}

#[test]
fn typing_and_list_moves_never_flash() {
    let root = TempRoot::new("quiet");
    let agenda = agenda(&root);
    for s in ["a", "b", "c"] {
        add(&agenda, s, None);
    }
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], FRIDAY, status(), agenda.clone(), &root.paths(), System::unavailable());
    let mut presenter = Presenter::new(8);
    let mut d = FakeDisplay(Vec::new());
    shell.render();
    presenter.update(&mut d, &shell.canvas.frame, Update::Counted).unwrap();
    let step = |shell: &mut Shell, k: Key, presenter: &mut Presenter, d: &mut FakeDisplay| {
        let a = shell.on_gesture(tap(k));
        shell.render();
        let u = match a {
            AppAction::Redraw => Update::Counted,
            AppAction::RedrawQuiet => Update::Quiet,
            _ => Update::None,
        };
        presenter.update(d, &shell.canvas.frame, u).unwrap();
        a
    };
    for k in [Key::Right, Key::Right, Key::Right, Key::Down] {
        step(&mut shell, k, &mut presenter, &mut d);
    }
    let setup = d.0.len();
    // List cursor moves are quiet.
    for k in [Key::Down, Key::Down, Key::Up, Key::Up, Key::Down, Key::Down, Key::Down, Key::Up, Key::Up, Key::Up] {
        assert_eq!(step(&mut shell, k, &mut presenter, &mut d), AppAction::RedrawQuiet);
    }
    step(&mut shell, Key::Select, &mut presenter, &mut d); // New task → editor (counted)
    step(&mut shell, Key::Select, &mut presenter, &mut d); // Title → keyboard (counted)
    for i in 0..20 {
        let k = [Key::Right, Key::Down, Key::Select, Key::Left, Key::Up][i % 5];
        assert_eq!(step(&mut shell, k, &mut presenter, &mut d), AppAction::RedrawQuiet);
    }
    let fulls = d.0[setup..].iter().filter(|(_, m)| *m == Refresh::Full).count();
    assert_eq!(fulls, 0, "{:?}", &d.0[setup..]);
}

#[test]
fn menu_edits_and_delete_needs_confirmation() {
    let root = TempRoot::new("edit");
    let agenda = agenda(&root);
    add(&agenda, "bread", None);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Right)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw); // Edit task
    assert!(app.editing());
    press(&mut app, &[Key::Down, Key::Down, Key::Down, Key::Select]); // Delete
    assert_eq!(agenda.borrow().tasks.tasks().len(), 1);
    assert_eq!(app.message(), Some("Delete? Select again to confirm"));
    app.on_gesture(tap(Key::Select));
    assert!(agenda.borrow().tasks.tasks().is_empty());
    assert!(!app.editing());
}

#[test]
fn back_in_editor_discards() {
    let root = TempRoot::new("discard");
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &MILK);
    // Back in the keyboard returns to the form; Back in the form discards.
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::RedrawQuiet, "typed text: asks first");
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    assert!(app.editing());
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw, "nothing kept: leaves at once");
    assert!(!app.editing());
    assert!(agenda.borrow().tasks.tasks().is_empty());
    // Back in the list is left to the layout (unfocus); so are Up at the top and Left.
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Left)), AppAction::None);
}

#[test]
fn empty_title_is_not_saved() {
    let root = TempRoot::new("empty");
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    press(&mut app, &[Key::Menu, Key::Select, Key::Down, Key::Down, Key::Select]); // New task → Save
    assert!(agenda.borrow().tasks.tasks().is_empty());
    assert!(app.editing());
    assert_eq!(app.message(), Some("Title is empty"));
}

#[test]
fn failed_save_keeps_the_editor() {
    let root = TempRoot::new("fail");
    let paths = root.paths();
    // A directory where the temporary file goes: loading works, saving cannot.
    fs::create_dir_all(paths.data_dir().join("tasks.ics.tmp")).unwrap();
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &MILK);
    press(&mut app, &[Key::Menu, Key::Down, Key::Down, Key::Select]);
    assert!(app.editing());
    assert!(app.message().unwrap().starts_with("Could not save: "), "{:?}", app.message());
    render(&mut app);
}

#[test]
fn read_only_tasks_file_turns_editing_off() {
    let root = TempRoot::new("ro");
    let paths = root.paths();
    fs::create_dir_all(paths.data_dir()).unwrap();
    fs::write(paths.tasks_file(), [0xff, 0xfe, 0x00]).unwrap(); // not UTF-8
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    assert_eq!(app.message(), Some("tasks.ics could not be read; editing is off"));
    app.on_gesture(tap(Key::Select));
    app.on_gesture(tap(Key::Menu));
    assert!(!app.editing());
    assert_eq!(app.message(), Some("tasks.ics could not be read; editing is off"));
    render(&mut app);
    assert_eq!(fs::read(paths.tasks_file()).unwrap(), vec![0xff, 0xfe, 0x00]);
}

#[test]
fn many_long_tasks_render_inside_content() {
    let empty_root = TempRoot::new("render0");
    let mut empty = TasksApp::new(agenda(&empty_root));
    empty.set_focused(true);
    let base = render(&mut empty);

    let root = TempRoot::new("render30");
    let agenda = agenda(&root);
    for i in 0..30 {
        let title: String = format!("{i:02} ").chars().chain("w".repeat(120).chars()).take(120).collect();
        add(&agenda, &title, (i % 2 == 0).then(|| d(2026, 12, 1 + i as u32 % 28)));
    }
    let first5: Vec<String> = agenda.borrow().tasks.tasks().iter().take(5).map(|t| t.uid.clone()).collect();
    for t in first5 {
        agenda.borrow_mut().tasks.set_done(&t, true, 1_797_000_000).unwrap();
    }
    let mut app = TasksApp::new(agenda.clone());
    app.set_focused(true);
    for step in 0..40 {
        app.on_gesture(tap(Key::Down));
        if step % 6 != 0 && step != 39 {
            continue;
        }
        let c = render(&mut app);
        for y in 0..800u32 {
            for x in 0..600u32 {
                let (x_, y_) = (x as i32, y as i32);
                let inside = (CONTENT.x..CONTENT.x + CONTENT.w).contains(&x_) && (CONTENT.y..CONTENT.y + CONTENT.h).contains(&y_);
                if !inside {
                    assert_eq!(c.frame.get(x, y), base.frame.get(x, y), "pixel ({x},{y}) outside CONTENT");
                }
            }
        }
    }
    // Page keys move a page at a time.
    assert_eq!(app.on_gesture(tap(Key::LeftPrev)), AppAction::RedrawQuiet);
    // Editing a 120-character title renders inside CONTENT too.
    press(&mut app, &[Key::Up, Key::Up, Key::Up, Key::Up]);
    press(&mut app, &[Key::Menu, Key::Select, Key::Select]);
    assert!(app.editing());
    let c = render(&mut app);
    for y in (0..CONTENT.y as u32).chain((CONTENT.y + CONTENT.h) as u32..800) {
        for x in 0..600u32 {
            assert_eq!(c.frame.get(x, y), base.frame.get(x, y));
        }
    }
}

#[test]
fn keyboard_sits_inside_content_with_margins() {
    // The keyboard sits inside CONTENT with side margins.
    let root = TempRoot::new("kb");
    let mut app = TasksApp::new(agenda(&root));
    app.set_focused(true);
    press(&mut app, &[Key::Select, Key::Select]);
    let c = render(&mut app);
    let kb_bottom = Rect { x: 0, y: CONTENT.y + CONTENT.h - 1, w: 600, h: 1 };
    assert!((0..600).all(|x| c.frame.get(x, kb_bottom.y as u32) == 255));
    let kb_top = CONTENT.y + CONTENT.h - 12 - ink_ui::KEYBOARD_H;
    assert!((kb_top + 70..kb_top + 140).any(|y| c.frame.get(280, y as u32) == 0), "keyboard drawn");
    assert!((kb_top..CONTENT.y + CONTENT.h).all(|y| c.frame.get(5, y as u32) == 255), "keyboard keeps the left margin");
}

#[test]
fn set_now_gives_today_before_any_render() {
    let root = TempRoot::new("now");
    let agenda = agenda(&root);
    let mut app = TasksApp::new(agenda.clone());
    app.set_now(&FRIDAY);
    app.set_focused(true);
    press(&mut app, &[Key::Select, Key::Select]);
    press(&mut app, &MILK);
    press(&mut app, &[Key::Menu, Key::Down, Key::Right, Key::Down, Key::Select]);
    assert_eq!(agenda.borrow().tasks.tasks()[0].due, Some(d(2026, 12, 11)));
}
