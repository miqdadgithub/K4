//! Host-only tool: renders a screen to a PNG so layouts can be checked without a Kindle.
//! Usage: revive-preview --screen <topbar|tabbar|today|keyboard|list> --out <file.png>
use ink_ui::{draw_tab_bar, Keyboard, KEYBOARD_H, draw_header, ListRow, ListView, draw_top_bar, save_png, Canvas, Fonts, Icon, TabItem, TopBarModel, SCREEN_H, SCREEN_W};
use k4_platform::{DeviceStatus, WifiState};
use revive_core::{LocalTime, Settings};
use revive_home::shell::Shell;
use std::path::Path;
use std::process::ExitCode;

/// Same as the `text_darkness` default.
const DARKNESS: u8 = 8;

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
            // The real home shell, at a fixed moment: 14:32, Sunday 6 December 2026.
            let now = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };
            let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
            let mut shell = Shell::new(f, Settings::default(), &[], now, status);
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
                })
                .collect();
            ListView { selected: 3, top: 0 }.draw(&mut c, &f, body, &rows, true, DARKNESS);
        }
        other => return Err(format!("unknown screen '{other}' (expected topbar, tabbar, today, keyboard or list)")),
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
        eprintln!("usage: revive-preview --screen <topbar|tabbar|today|keyboard|list> --out <file.png>");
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
