//! Host-only tool: renders a screen to a PNG so layouts can be checked without a Kindle.
//! Usage: revive-preview --screen <topbar|tabbar|today|keyboard|list|tasks|task-edit> --out <file.png>
use ink_ui::{draw_tab_bar, Keyboard, KEYBOARD_H, draw_header, ListRow, ListView, draw_top_bar, save_png, Canvas, Fonts, Icon, TabItem, TopBarModel, SCREEN_H, SCREEN_W};
use k4_platform::{DeviceStatus, WifiState};
use k4_platform::Key;
use revive_cal::{Date, Task};
use revive_core::{Gesture, LocalTime, Paths, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::shell::Shell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Same as the `text_darkness` default.
const DARKNESS: u8 = 8;

/// The fixed moment of the shell screens: 14:32, Sunday 6 December 2026.
const NOW: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };

/// A temporary `REVIVE_ROOT` holding the sample data; removed on drop.
struct SampleRoot(PathBuf);
impl SampleRoot {
    fn new() -> SampleRoot {
        let p = std::env::temp_dir().join(format!("revive-preview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        SampleRoot(p)
    }
    fn agenda(&self) -> SharedAgenda {
        Agenda::load(&Paths::from_root(Some(&self.0))).shared()
    }
}
impl Drop for SampleRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two dated open tasks (one overdue), one undated, two done.
fn sample_tasks(agenda: &SharedAgenda) -> Result<(), String> {
    let day = |d| Date::new(2026, 12, d);
    let mut a = agenda.borrow_mut();
    let mut add = |summary: &str, due: Option<Date>| {
        a.tasks
            .add(Task { uid: String::new(), summary: summary.into(), due, done: false, completed_stamp: None })
            .map_err(|e| format!("cannot write sample tasks: {e}"))
    };
    add("Pay the electricity bill", day(2))?;
    add("Buy milk", day(7))?;
    add("Fix the bike light", None)?;
    let returned = add("Return library books", day(5))?;
    let booked = add("Book train tickets to Lyon", None)?;
    for (uid, at) in [(returned, 1_796_900_000), (booked, 1_796_950_000)] {
        a.tasks.set_done(&uid, true, at).map_err(|e| format!("cannot write sample tasks: {e}"))?;
    }
    Ok(())
}

/// The home shell on the Tasks tab, after `keys` (the Tasks list is focused first).
fn tasks_shell(f: Fonts, keys: &[Key]) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    let agenda = root.agenda();
    sample_tasks(&agenda)?;
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let mut shell = Shell::new(f, Settings::default(), &[], NOW, status, agenda);
    shell.render();
    for &k in [Key::Right, Key::Right, Key::Right, Key::Down].iter().chain(keys) {
        shell.on_gesture(Gesture::Tap(k));
    }
    shell.render();
    Ok(shell.canvas)
}

fn render(screen: &str) -> Result<Canvas, String> {
    let f = Fonts::embedded();
    let mut c = Canvas::new(SCREEN_W as u32, SCREEN_H as u32);
    match screen {
        "topbar" => {
            let m = TopBarModel {
                title: "REVIVE".into(),
                time: "14:32".into(),
                weather: Some("4°".into()),
                wifi: WifiState::Connected,
                battery_pct: 72,
                charging: false,
            };
            draw_top_bar(&mut c, &f, &m, DARKNESS);
        }
        "tabbar" => {
            let tabs: Vec<TabItem> = [("Home", Icon::Home), ("Read", Icon::Read), ("Calendar", Icon::Calendar), ("Tasks", Icon::Tasks), ("More", Icon::More)]
                .into_iter()
                .map(|(label, icon)| TabItem { label: label.into(), icon })
                .collect();
            draw_tab_bar(&mut c, &f, &tabs, 0, DARKNESS);
        }
        "today" => {
            // The real home shell, at a fixed moment, with no data.
            let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
            let root = SampleRoot::new();
            let mut shell = Shell::new(f, Settings::default(), &[], NOW, status, root.agenda());
            shell.render();
            return Ok(shell.canvas);
        }
        "keyboard" => {
            let area = k4_platform::Rect { x: 0, y: 44 + 30, w: SCREEN_W, h: KEYBOARD_H };
            Keyboard::new("Dentist").draw(&mut c, &f, area, DARKNESS);
        }
        "list" => {
            let area = k4_platform::Rect { x: 0, y: 44, w: SCREEN_W, h: 670 };
            let body = draw_header(&mut c, &f, area, "Tasks", "Menu: New task", DARKNESS);
            let rows: Vec<ListRow> = (0..14)
                .map(|i| ListRow {
                    text: if i == 2 { "x".repeat(120) } else { format!("Task number {i}") },
                    detail: (i % 3 == 0).then(|| "14:00".to_string()),
                    checkbox: Some(i % 4 == 1),
                    muted: i % 4 == 1,
                    style: Default::default(),
                })
                .collect();
            ListView { selected: 3, top: 0 }.draw(&mut c, &f, body, &rows, true, DARKNESS);
        }
        // The Tasks tab with sample tasks, the cursor on the second row.
        "tasks" => return tasks_shell(f, &[Key::Down]),
        // Editing "Buy milk" (due tomorrow) with the keyboard open on its title.
        "task-edit" => return tasks_shell(f, &[Key::Down, Key::Down, Key::Right, Key::Select]),
        other => return Err(format!("unknown screen '{other}' (expected topbar, tabbar, today, keyboard, list, tasks or task-edit)")),
    }
    Ok(c)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut screen, mut out) = (None, None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--screen" => screen = args.get(i + 1).cloned(),
            "--out" => out = args.get(i + 1).cloned(),
            other => {
                eprintln!("unexpected argument '{other}'");
                return ExitCode::from(2);
            }
        }
        i += 2;
    }
    let (Some(screen), Some(out)) = (screen, out) else {
        eprintln!("usage: revive-preview --screen <topbar|tabbar|today|keyboard|list|tasks|task-edit> --out <file.png>");
        return ExitCode::from(2);
    };
    match render(&screen) {
        Ok(c) => match save_png(&c.frame, Path::new(&out)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cannot write {out}: {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
