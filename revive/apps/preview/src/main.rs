//! Host-only tool: renders a screen to a PNG so layouts can be checked without a Kindle.
//! Usage: revive-preview [--language it] [--font "Geist Pixel"] [--koreader <folder>] [--file <file.md>] [--sheet <n>] --screen <topbar|tabbar|today|today-empty|today-arabic|today-book|today-focused|today-crowded|keyboard|list|tasks|task-edit|calendar|event-edit|settings|settings-language|settings-advanced|books|books-folder|books-menu|books-covers|books-covers-folder|blueprint|blueprint-night|blueprint-contents|blueprint-menu|blueprint-home|blueprint-covers|chess|chess-picked|chess-new|chess-menu|chess-become|chess-puzzle|chess-solved|chess-puzzles|chess-home|sleep|sleep-text|boot|shutdown> --out <file.png>
use ink_ui::lang::turned;
use ink_ui::{Family, Language, TextStyle, Weight, draw_tab_bar, Keyboard, KEYBOARD_H, draw_header, ListRow, ListView, draw_top_bar, save_png, Canvas, Fonts, Icon, TabItem, TopBarModel, SCREEN_H, SCREEN_W};
use k4_platform::{DeviceStatus, Rect, System, WifiState};
use k4_platform::Key;
use revive_cal::{Date, Event, Freq, Rule, Task, Time};
use revive_core::weather::{Day, Weather};
use revive_core::{AppManifest, Gesture, LocalTime, Paths, Placement, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::blueprint::sheet::{Look, NIGHT};
use revive_home::blueprint::{draw_block, draw_frame};
use revive_home::shell::Shell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::OnceLock;

/// Same as the `text_darkness` default.
const DARKNESS: u8 = 9;

/// `--language`, `--font` and `--koreader` (its folder, for Japanese and Chinese letters).
static LOOK: OnceLock<(Language, Family, Option<PathBuf>)> = OnceLock::new();

const CHESS: &str = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. c3 Nf6 5. O-O O-O 6. d3 d6";

/// `--file` and `--sheet` for the blueprint screens.
static FILE: OnceLock<(Option<PathBuf>, usize)> = OnceLock::new();

/// The default settings in the language and font asked for.
fn chosen() -> Settings {
    let (language, font, _) = LOOK.get().cloned().unwrap_or_default();
    Settings { language, font, ..Settings::default() }
}

/// `installer/splash.png`: the Kindle 4 as a blueprint, 1 : 2.5. The strip at y 660–704 stays
/// empty, the Kindle's display driver draws its progress bar there (x 88–512, on black).
fn draw_boot(c: &mut Canvas, f: &Fonts) {
    let look = Look { paper: 0, ..NIGHT };
    let (ink, soft) = (look.ink, look.soft);
    draw_frame(c, f, &look, DARKNESS);
    let style = |weight, size, grey| TextStyle { weight, size, grey };
    let text = |c: &mut Canvas, s: &TextStyle, middle: i32, y: i32, t: &str| f.draw(c, s, middle - f.measure(s, t) / 2, y, t, DARKNESS);
    let (body, screen) = (Rect { x: 150, y: 104, w: 300, h: 436 }, Rect { x: 180, y: 136, w: 240, h: 320 });
    c.rounded_rect(body, 22, Some(look.paper), Some((3, ink)));
    c.rounded_rect(screen, 3, Some(look.paper), Some((2, ink)));
    text(c, &style(Weight::Bold, 64.0, ink), 300, 300, "Revive");
    c.hline(250, 326, 100, 2, soft);
    // Page buttons, then Back, keyboard, the five-way pad, Menu and Home.
    for x in [body.x - 6, body.x + body.w - 1] {
        for (y, h) in [(200, 76), (284, 40)] {
            c.rounded_rect(Rect { x, y, w: 7, h }, 2, Some(look.paper), Some((2, ink)));
        }
    }
    for x in [184, 232, 340, 388] {
        c.rounded_rect(Rect { x, y: 490, w: 28, h: 14 }, 5, None, Some((2, ink)));
    }
    c.rounded_rect(Rect { x: 280, y: 477, w: 40, h: 40 }, 8, None, Some((2, ink)));
    c.rounded_rect(Rect { x: 291, y: 488, w: 18, h: 18 }, 3, None, Some((2, ink)));
    // Its size in millimetres.
    let small = style(Weight::Regular, 16.0, ink);
    c.hline(body.x, 76, body.w, 1, soft);
    c.fill_rect(Rect { x: 104, y: body.y, w: 1, h: body.h }, soft);
    for (x, y) in [(body.x, 76), (body.x + body.w - 1, 76)] {
        c.fill_rect(Rect { x, y: y - 8, w: 1, h: 24 }, soft);
        c.fill_rect(Rect { x: x - 1, y: y - 3, w: 3, h: 7 }, ink);
    }
    for (x, y) in [(104, body.y), (104, body.y + body.h - 1)] {
        c.hline(x - 8, y, 42, 1, soft);
        c.fill_rect(Rect { x: x - 3, y: y - 1, w: 7, h: 3 }, ink);
    }
    c.fill_rect(Rect { x: 278, y: 66, w: 44, h: 20 }, look.paper);
    text(c, &small, 300, 82, "114");
    c.fill_rect(Rect { x: 86, y: 310, w: 36, h: 24 }, look.paper);
    text(c, &small, 104, 328, "166");
    // The one thing to know while it starts.
    c.fill_rect(Rect { x: 198, y: 504, w: 1, h: 80 }, soft);
    c.hline(198, 584, 16, 1, soft);
    f.draw(c, &small, 222, 590, "Hold Back for Amazon\u{2019}s screen", DARKNESS);
    draw_block(c, f, &look, vec![(150, "PROJECT", "Revive".into()), (0, "DRAWING", "Starting…".into()), (110, "SCALE", "1 : 2.5".into())], DARKNESS);
}

/// `n` times Down, then `keys`.
fn downs(n: usize, keys: &[Key]) -> Vec<Key> {
    [vec![Key::Down; n], keys.to_vec()].concat()
}

/// The fixed moment of the shell screens: 14:32, Sunday 6 December 2026.
const NOW: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };

/// A temporary `REVIVE_ROOT` holding the sample data; removed on drop.
struct SampleRoot(PathBuf);
impl SampleRoot {
    fn new() -> SampleRoot {
        let p = std::env::temp_dir().join(format!("revive-preview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        if let Some(koreader) = LOOK.get().and_then(|l| l.2.as_ref()) {
            let _ = std::fs::create_dir_all(&p).and_then(|()| std::os::unix::fs::symlink(koreader, p.join("koreader")));
        }
        SampleRoot(p)
    }
    fn paths(&self) -> Paths {
        Paths::from_root(Some(&self.0))
    }
    fn agenda(&self) -> SharedAgenda {
        Agenda::load(&self.paths()).shared()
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
    let mut shell = Shell::new(f, chosen(), &[], NOW, status, agenda, &root.paths(), System::unavailable());
    shell.weather = Some(sample_weather());
    shell.render();
    for &k in [Key::Right, Key::Right, Key::Right, Key::Down].iter().chain(keys) {
        shell.on_gesture(Gesture::Tap(turned(k)));
    }
    shell.render();
    Ok(shell.canvas)
}

/// 08:15, Monday 14 December 2026: the Calendar screens' moment.
const CAL_NOW: LocalTime = LocalTime { year: 2026, month: 12, day: 14, weekday: 1, hour: 8, minute: 15 };

/// A weekly Mon+Wed "Gym" at 18:00, an all-day "Holiday" on 24 Dec, "Dentist" on Mon 14 Dec
/// 09:00–10:00, and a task due 14 Dec.
fn sample_calendar(agenda: &SharedAgenda) -> Result<(), String> {
    let day = |d| Date::new(2026, 12, d).ok_or("bad sample date");
    let time = |h| Time::new(h, 0).ok_or("bad sample time");
    let mut a = agenda.borrow_mut();
    let err = |e: std::io::Error| format!("cannot write sample calendar: {e}");
    let mut mon_wed = [false; 7];
    mon_wed[0] = true;
    mon_wed[2] = true;
    let events = [
        ("Gym", day(2)?, Some((time(18)?, time(19)?)), Some(Rule { freq: Freq::Weekly { days: mon_wed }, until: None })),
        ("Holiday", day(24)?, None, None),
        ("Dentist", day(14)?, Some((time(9)?, time(10)?)), None),
    ];
    for (summary, date, time, rule) in events {
        a.calendar.add(Event { uid: String::new(), summary: summary.into(), date, time, rule, exdates: Vec::new() }).map_err(err)?;
    }
    a.tasks
        .add(Task { uid: String::new(), summary: "Buy milk".into(), due: Some(day(14)?), done: false, completed_stamp: None })
        .map_err(err)?;
    Ok(())
}

/// The home shell on the Calendar tab with the grid focused, after `keys`.
fn calendar_shell(f: Fonts, keys: &[Key]) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    let agenda = root.agenda();
    sample_calendar(&agenda)?;
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let mut shell = Shell::new(f, chosen(), &[], CAL_NOW, status, agenda, &root.paths(), System::unavailable());
    shell.weather = Some(sample_weather());
    shell.render();
    for &k in [Key::Right, Key::Right, Key::Down].iter().chain(keys) {
        shell.on_gesture(Gesture::Tap(turned(k)));
    }
    shell.render();
    Ok(shell.canvas)
}

/// Today (Sun 6 Dec): all-day "Holiday", "Standup" at 09:00, "Taxes" overdue, "Milk" due.
fn sample_today(agenda: &SharedAgenda) -> Result<(), String> {
    let day = |d| Date::new(2026, 12, d).ok_or("bad sample date");
    let time = |h, m| Time::new(h, m).ok_or("bad sample time");
    let mut a = agenda.borrow_mut();
    let err = |e: std::io::Error| format!("cannot write sample data: {e}");
    a.calendar.add(Event { uid: String::new(), summary: "Holiday".into(), date: day(6)?, time: None, rule: None, exdates: Vec::new() }).map_err(err)?;
    let standup = Some((time(9, 0)?, time(9, 15)?));
    a.calendar.add(Event { uid: String::new(), summary: "Standup".into(), date: day(6)?, time: standup, rule: None, exdates: Vec::new() }).map_err(err)?;
    for (summary, due) in [("Taxes", day(1)?), ("Milk", day(6)?)] {
        a.tasks.add(Task { uid: String::new(), summary: summary.into(), due: Some(due), done: false, completed_stamp: None }).map_err(err)?;
    }
    Ok(())
}

/// Sun 6 Dec: a weekly repeating event, an all-day one with a long title, an overdue
/// task, and five tasks due today (one done).
fn sample_crowded(agenda: &SharedAgenda) -> Result<(), String> {
    let day = |d| Date::new(2026, 12, d).ok_or("bad sample date");
    let time = |h, m| Time::new(h, m).ok_or("bad sample time");
    let mut a = agenda.borrow_mut();
    let err = |e: std::io::Error| format!("cannot write sample data: {e}");
    let mut sundays = [false; 7];
    sundays[6] = true;
    let weekly = Some(Rule { freq: Freq::Weekly { days: sundays }, until: None });
    let long = "Family lunch at grandma's house with everyone from the north side of the family".to_string();
    a.calendar.add(Event { uid: String::new(), summary: long, date: day(6)?, time: None, rule: None, exdates: Vec::new() }).map_err(err)?;
    let run = Some((time(8, 0)?, time(9, 0)?));
    a.calendar.add(Event { uid: String::new(), summary: "Long run".into(), date: day(6)?, time: run, rule: weekly, exdates: Vec::new() }).map_err(err)?;
    let tasks = [("Taxes", day(1)?), ("Milk", day(6)?), ("Bread", day(6)?), ("Call the plumber about the kitchen tap", day(6)?), ("Post the parcel", day(6)?), ("Water plants", day(6)?)];
    for (summary, due) in tasks {
        let uid = a.tasks.add(Task { uid: String::new(), summary: summary.into(), due: Some(due), done: false, completed_stamp: None }).map_err(err)?;
        if summary == "Bread" {
            a.tasks.set_done(&uid, true, 1_796_900_000).map_err(err)?;
        }
    }
    Ok(())
}

/// KOReader as installed on the Kindle.
fn koreader() -> AppManifest {
    AppManifest {
        id: "koreader".into(),
        name: "KOReader".into(),
        exec: PathBuf::from("/mnt/us/koreader/koreader.sh"),
        args: Vec::new(),
        icon: None,
        placement: Placement::Tab,
        handles_power: true,
    }
}

/// Ten free classics under `documents` in three folders, four read in KOReader (one finished, one
/// with an Arabic title the fonts cannot draw), a note that is not a book and Amazon's
/// dictionaries.
fn sample_books(paths: &Paths) -> Result<(), String> {
    let docs = paths.documents_dir();
    let err = |e: std::io::Error| format!("cannot write sample books in {}: {e}", docs.display());
    let write = |rel: &str, body: &str| -> Result<PathBuf, String> {
        let p = docs.join(rel);
        std::fs::create_dir_all(p.parent().unwrap_or(&docs)).map_err(err)?;
        std::fs::write(&p, body).map_err(err)?;
        Ok(p)
    };
    let read = [
        ("The_Time_Machine", "pdf", Some(("The Time Machine", "H. G. Wells")), "0.42", 600),
        ("Classics/The Republic", "pdf", None, "1", 86_400),
        ("Arabic/Al_Muqaddimah", "epub", Some(("المقدمة", "ابن خلدون")), "0.18", 3 * 86_400),
        ("Want to Read/Confessions", "pdf", None, "0.07", 9 * 86_400),
    ];
    for (stem, ext, props, percent, age_s) in read {
        write(&format!("{stem}.{ext}"), "")?;
        let props = props.map_or(String::new(), |(t, a)| format!("        [\"authors\"] = \"{a}\",\n        [\"title\"] = \"{t}\",\n"));
        let meta = write(
            &format!("{stem}.sdr/metadata.{ext}.lua"),
            &format!("return {{\n    [\"doc_props\"] = {{\n{props}    }},\n    [\"percent_finished\"] = {percent},\n}}\n"),
        )?;
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age_s);
        std::fs::File::options().write(true).open(&meta).and_then(|f| f.set_modified(when)).map_err(err)?;
    }
    let unread = [
        "Want to Read/Meditations.epub",
        "Want to Read/Pride_and_Prejudice.epub",
        "Want to Read/Moby Dick.mobi",
        "Want to Read/Sci-Fi/The War of the Worlds.epub",
        "Classics/Don Quixote.epub",
        "Frankenstein.epub",
        "Flatland.epub",
        "Walden.epub",
        "You are Jailbroken.txt",
        "dictionaries/Oxford.mobi",
    ];
    for rel in unread {
        write(rel, "")?;
    }
    Ok(())
}

/// The sample blueprint, or `--file` at `--sheet`, opened from the covers of its folder; then `keys`.
fn blueprint_shell(f: Fonts, night: bool, keys: &[Key]) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    let paths = root.paths();
    let folder = paths.documents_dir().join("Blueprints");
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../blueprints/Bird house.md");
    let (file, sheet) = FILE.get().cloned().unwrap_or((None, 1));
    let file = file.unwrap_or(sample.into());
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    // Its pictures too.
    for e in std::fs::read_dir(file.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?.flatten() {
        if e.path().is_file() && (e.path() == file || e.path().extension().is_some_and(|x| x != "md")) {
            std::fs::copy(e.path(), folder.join(e.file_name())).map_err(|e| e.to_string())?;
        }
    }
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let settings = Settings { books_covers: true, blueprint_night: night, ..chosen() };
    let mut shell = Shell::new(f, settings, &[koreader()], NOW, status, root.agenda(), &paths, System::unavailable());
    shell.weather = Some(sample_weather());
    let open = [Key::Right, Key::Down, Key::Select, Key::Select];
    let turns = vec![Key::RightNext; sheet - 1];
    for &k in open.iter().chain(&turns).chain(keys) {
        shell.on_gesture(Gesture::Tap(turned(k)));
        shell.render();
    }
    Ok(shell.canvas)
}

/// A game in the middle, opened from Home; then `keys`.
fn chess_shell(f: Fonts, moves: &str, keys: &[Key]) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    let paths = root.paths();
    let file = paths.chess_file();
    std::fs::create_dir_all(file.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let game = format!("[White \"You\"]\n[Black \"Kindle\"]\n[Level \"3\"]\n[PlayedBefore \"12\"]\n[WonBefore \"5\"]\n\n{moves}\n");
    std::fs::write(file, game).map_err(|e| e.to_string())?;
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let mut shell = Shell::new(f, chosen(), &[], NOW, status, root.agenda(), &paths, System::unavailable());
    shell.weather = Some(sample_weather());
    shell.render();
    for &k in keys {
        shell.on_gesture(Gesture::Tap(turned(k)));
        shell.render();
    }
    Ok(shell.canvas)
}

/// Puts the made-up covers in the cache.
fn store_covers(f: &Fonts, paths: &Paths) {
    for (rel, title, author, picture, dark) in [
        ("The_Time_Machine.pdf", "THE TIME MACHINE", "H. G. WELLS", 1, true),
        ("Flatland.epub", "FLATLAND", "EDWIN A. ABBOTT", 0, false),
        ("Frankenstein.epub", "FRANKENSTEIN", "MARY SHELLEY", 2, false),
        ("Walden.epub", "WALDEN", "HENRY DAVID THOREAU", 0, true),
        ("Classics/The Republic.pdf", "THE REPUBLIC", "PLATO", 3, false),
        ("Want to Read/Confessions.pdf", "CONFESSIONS", "LEO TOLSTOY", 1, false),
        ("Want to Read/Meditations.epub", "MEDITATIONS", "MARCUS AURELIUS", 3, true),
        ("Want to Read/Pride_and_Prejudice.epub", "PRIDE & PREJUDICE", "JANE AUSTEN", 0, false),
    ] {
        revive_core::covers::store_cover(&paths.covers_dir(), &paths.documents_dir().join(rel), &cover_art(f, title, author, picture, dark));
    }
}

/// Made-up cover art for the sample books (they are empty files): one of four pictures over
/// the title, light on dark or dark on light.
fn cover_art(f: &Fonts, title: &str, author: &str, picture: usize, dark: bool) -> k4_platform::GrayFrame {
    use k4_platform::Rect;
    use revive_core::covers::{COVER_H, COVER_W};
    let (w, h) = (COVER_W as i32, COVER_H as i32);
    let mut c = Canvas::new(COVER_W, COVER_H);
    let (bg, art, ink) = if dark { (34, 153, 255) } else { (238, 85, 0) };
    c.fill_rect(Rect { x: 0, y: 0, w, h }, bg);
    match picture {
        // A sun over the sea.
        0 => {
            c.rounded_rect(Rect { x: 38, y: 22, w: 56, h: 56 }, 28, Some(art), None);
            for i in 0..6 {
                c.fill_rect(Rect { x: 0, y: 92 + i * 4, w, h: 2 }, art);
            }
        }
        // Rings.
        1 => {
            for i in 0..5 {
                let r = 44 - i * 9;
                c.rounded_rect(Rect { x: w / 2 - r, y: 62 - r, w: 2 * r, h: 2 * r }, r, None, Some((3, art)));
            }
        }
        // A mountain.
        2 => {
            for y in 0..76 {
                c.fill_rect(Rect { x: w / 2 - y * 3 / 4, y: 32 + y, w: y * 3 / 2, h: 1 }, if y < 20 { ink } else { art });
            }
        }
        // Columns.
        _ => {
            c.fill_rect(Rect { x: 22, y: 28, w: 88, h: 8 }, art);
            for i in 0..5 {
                c.fill_rect(Rect { x: 27 + i * 17, y: 40, w: 10, h: 58 }, art);
            }
            c.fill_rect(Rect { x: 18, y: 102, w: 96, h: 8 }, art);
        }
    }
    let mut size = 19.0;
    while f.measure(&TextStyle { weight: Weight::Bold, size, grey: ink }, title) > w - 12 && size > 11.0 {
        size -= 1.0;
    }
    for (y, style, text) in [(138, TextStyle { weight: Weight::Bold, size, grey: ink }, title), (157, TextStyle { weight: Weight::Regular, size: 10.0, grey: ink }, author)] {
        let tw = f.measure(&style, text).min(w - 8);
        f.draw_fit(&mut c, &style, (w - tw) / 2, y, w - 8, text, DARKNESS);
    }
    c.frame
}

/// The Books tab with the sample books, the list (or with `covers`, the grid) focused,
/// after `keys`. In the grid, most books have cover art in the cache; the worker finds no
/// cover in the others (they are empty files) before the last frame is drawn.
fn books_shell_view(f: Fonts, keys: &[Key], covers: bool) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    let paths = root.paths();
    sample_books(&paths)?;
    store_covers(&f, &paths);
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let settings = Settings { books_covers: covers, ..chosen() };
    let mut shell = Shell::new(f, settings, &[koreader()], NOW, status, root.agenda(), &paths, System::unavailable());
    shell.weather = Some(sample_weather());
    shell.render();
    for &k in [Key::Right, Key::Down].iter().chain(keys) {
        shell.on_gesture(Gesture::Tap(turned(k)));
        shell.render();
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while shell.busy() && std::time::Instant::now() < end {
        if shell.tick(true) {
            shell.render();
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    shell.render();
    Ok(shell.canvas)
}

fn books_shell(f: Fonts, keys: &[Key]) -> Result<Canvas, String> {
    books_shell_view(f, keys, false)
}

/// Cloudy 12° (H 14° L 6°) in Torino, just fetched, with rain tomorrow.
fn sample_weather() -> Weather {
    let fetched_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // The days of `NOW` and `CAL_NOW`.
    let days = (6..=15)
        .map(|d| Day { date: format!("2026-12-{d:02}"), code: if d % 2 == 0 { 3 } else { 61 }, high_c: 14.0 - (d % 2) as f64, low_c: 6.0 + (d % 2) as f64 })
        .collect();
    Weather { temp_c: 12.0, code: 3, days, daylight: Some((8 * 60, 16 * 60 + 50)), fetched_unix, place: "Torino".into(), ..Weather::default() }
}

/// The home shell on the Home tab with "Alex", Cloudy 12° (H 14° L 6°, just fetched),
/// rendered, after `fill` wrote the sample data (and the sample books, with `books`).
fn today_shell_with(f: Fonts, fill: fn(&SharedAgenda) -> Result<(), String>, books: bool) -> Result<Shell, String> {
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let root = SampleRoot::new();
    let agenda = root.agenda();
    fill(&agenda)?;
    if books {
        sample_books(&root.paths())?;
        store_covers(&f, &root.paths());
    }
    let settings = Settings { user_name: "Alex".into(), ..chosen() };
    let mut shell = Shell::new(f, settings, &[koreader()], NOW, status, agenda, &root.paths(), System::unavailable());
    shell.weather = Some(sample_weather());
    shell.render();
    Ok(shell)
}

/// Arabic events and tasks, one with a Latin word and a number.
fn sample_arabic(agenda: &SharedAgenda) -> Result<(), String> {
    let day = Date::new(2026, 12, 6).ok_or("bad sample date")?;
    let time = Time::new(18, 0).zip(Time::new(19, 0));
    let mut a = agenda.borrow_mut();
    let err = |e: std::io::Error| format!("cannot write sample data: {e}");
    a.calendar.add(Event { uid: String::new(), summary: "موعد مع الطبيب".into(), date: day, time, rule: None, exdates: Vec::new() }).map_err(err)?;
    for summary in ["شراء الحليب والخبز", "قراءة 20 صفحة من Walden", "الاتصال بالأهل"] {
        a.tasks.add(Task { uid: String::new(), summary: summary.into(), due: Some(day), done: false, completed_stamp: None }).map_err(err)?;
    }
    Ok(())
}

/// The home shell on the Home tab, with or without the sample data and books.
fn today_shell(f: Fonts, with_data: bool) -> Result<Canvas, String> {
    let shell = today_shell_with(f, if with_data { sample_today } else { |_| Ok(()) }, with_data)?;
    Ok(shell.canvas)
}

/// A system whose Wi-Fi is on, with some networks around; other commands do nothing.
fn wifi_on() -> System {
    let looked = std::cell::Cell::new(false);
    System::new(Rc::new(move |p: &str, a: &[&str]| {
        let net = |name: &str, more: &str| format!("Hash Index: 0\n\tessid = \"{name}\"\n{more}");
        Ok(match a.last() {
            Some(&"scanList") => {
                net("Home", "\tsecured = \"yes\"\n\tknown = \"yes\"\n\tsignal = (5)\n")
                    + &net("Alex's phone", "\tsecured = \"yes\"\n\tknown = \"yes\"\n\tsignal = (4)\n")
                    + &net("Library", "\tsecured = \"no\"\n\tsignal = (3)\n")
                    + &net("Neighbour 2.4 GHz", "\tsecured = \"yes\"\n\tsignal = (1)\n")
            }
            Some(&"currentEssid") => net("Home", "\tconnected = \"yes\"\n"),
            Some(&"scanState") if !looked.replace(true) => "scanning".into(),
            _ if p.ends_with("lipc-get-prop") => "1".into(),
            _ => String::new(),
        })
    }))
}

/// The Settings tab, focused, for "Alex" in Torino with one plugin, after `keys`.
fn settings_shell(f: Fonts, keys: &[Key]) -> Result<Canvas, String> {
    let root = SampleRoot::new();
    // About measures the free space where the sample data lives; Revive is enabled, as on
    // a Kindle running it.
    let paths = root.paths();
    std::fs::create_dir_all(&paths.var)
        .and_then(|_| std::fs::write(paths.enabled_flag(), ""))
        .map_err(|e| format!("cannot write the sample root {}: {e}", root.0.display()))?;
    let settings = Settings {
        user_name: "Alex".into(),
        location_name: "Torino".into(),
        weather_lat: Some(45.0705),
        weather_lon: Some(7.68682),
        text_darkness: 9,
        time_zone: "Europe/Rome".into(),
        ..chosen()
    };
    let chess = AppManifest {
        id: "chess".into(),
        name: "Chess".into(),
        exec: PathBuf::from("/mnt/us/revive/apps/chess/run.sh"),
        args: Vec::new(),
        icon: None,
        placement: Placement::More,
        handles_power: false,
    };
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
    let mut shell = Shell::new(f, settings, &[chess], NOW, status, root.agenda(), &root.paths(), wifi_on());
    shell.weather = Some(sample_weather());
    shell.render();
    for &k in [Key::Left, Key::Down].iter().chain(keys) {
        shell.on_gesture(Gesture::Tap(turned(k)));
        shell.tick(true);
    }
    shell.render();
    Ok(shell.canvas)
}

/// 21:14, Sunday 20 December 2026: the sleep screen's moment.
const NEXT: Option<&str> = Some("Mon 21 Dec · 09:00   Dentist");
const SLEEP_NOW: LocalTime = LocalTime { year: 2026, month: 12, day: 20, weekday: 0, hour: 21, minute: 14 };

/// A made-up night scene standing in for a wallpaper: sky, moon and two hills, in greys.
fn sample_wallpaper() -> k4_platform::GrayFrame {
    let mut f = k4_platform::GrayFrame::new(SCREEN_W as u32, SCREEN_H as u32, 255);
    for y in 0..SCREEN_H {
        for x in 0..SCREEN_W {
            let (fx, fy) = (x as f32, y as f32);
            let moon = (fx - 420.0).hypot(fy - 210.0) < 70.0;
            let v = if fy > 640.0 + 30.0 * (fx / 60.0 + 1.0).sin() {
                17
            } else if fy > 560.0 + 45.0 * (fx / 95.0).sin() {
                68
            } else if moon {
                238
            } else {
                (40.0 + fy * 0.15) as u8
            };
            f.set(x as u32, y as u32, v);
        }
    }
    f
}

fn render(screen: &str) -> Result<Canvas, String> {
    let f = Fonts::embedded();
    let mut c = Canvas::new(SCREEN_W as u32, SCREEN_H as u32);
    match screen {
        "topbar" => {
            let m = TopBarModel {
                title: "REVIVE".into(),
                time: "14:32".into(),
                weather: Some((Icon::Cloud, "4°".into())),
                wifi: WifiState::Connected,
                battery_pct: 72,
                charging: false,
            };
            draw_top_bar(&mut c, &f, &m, DARKNESS);
        }
        "tabbar" => {
            let tabs: Vec<TabItem> = [("Home", Icon::Home), ("Books", Icon::Books), ("Calendar", Icon::Calendar), ("Tasks", Icon::Tasks), ("Settings", Icon::Settings)]
                .into_iter()
                .map(|(label, icon)| TabItem { label: label.into(), icon })
                .collect();
            draw_tab_bar(&mut c, &f, &tabs, 0, true, DARKNESS);
        }
        // The real home shell, at a fixed moment, with sample events, tasks and books.
        "today" => return today_shell(f, true),
        // The same with no data: "Nothing planned today".
        "today-empty" => return today_shell(f, false),
        // The sample card focused, the cursor on "Milk".
        "today-arabic" => return Ok(today_shell_with(f, sample_arabic, true)?.canvas),
        // The cursor on the book.
        "today-book" => {
            let mut shell = today_shell_with(f, sample_today, true)?;
            shell.on_gesture(Gesture::Tap(Key::Down));
            shell.render();
            return Ok(shell.canvas);
        }
        "today-focused" => {
            let mut shell = today_shell_with(f, sample_today, false)?;
            for k in [Key::Down, Key::Down] {
                shell.on_gesture(Gesture::Tap(turned(k)));
            }
            shell.render();
            return Ok(shell.canvas);
        }
        // Eight things today with long titles: four rows and "+4 more", focused on it.
        "today-crowded" => {
            let mut shell = today_shell_with(f, sample_crowded, false)?;
            for k in [Key::Down, Key::Down, Key::Down] {
                shell.on_gesture(Gesture::Tap(turned(k)));
            }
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
                    ..Default::default()
                })
                .collect();
            ListView { selected: 3, top: 0 }.draw(&mut c, &f, body, &rows, true, DARKNESS);
        }
        // The Tasks tab with sample tasks, the cursor on the second row.
        "tasks" => return tasks_shell(f, &[Key::Down]),
        // Editing "Buy milk" (due tomorrow) with the keyboard open on its title.
        "task-edit" => return tasks_shell(f, &[Key::Down, Key::Down, Key::Menu, Key::Select, Key::Select]),
        // December 2026 with sample events and a task; Mon 14 Dec selected in the grid.
        "calendar" => return calendar_shell(f, &[]),
        // Editing "Gym" (weekly, Mon + Wed) from Mon 14 Dec, the cursor on the On row.
        "event-edit" => {
            return calendar_shell(f, &[Key::Select, Key::Down, Key::Select, Key::Down, Key::Down, Key::Down, Key::Down, Key::Down])
        }
        // Settings for "Alex", Wi-Fi on, the cursor on Text darkness.
        "settings" => return settings_shell(f, &downs(3, &[])),
        // Settings → Time zone, the cursor on the zone in use.
        "settings-zones" => return settings_shell(f, &downs(8, &[Key::Select])),
        // Settings → Language.
        "settings-language" => return settings_shell(f, &downs(1, &[Key::Select])),
        // Settings → Wi-Fi: the networks around, then typing the password of one.
        "settings-wifi" => return settings_shell(f, &downs(6, &[Key::Select, Key::Down, Key::Down])),
        "settings-wifi-password" => {
            return settings_shell(f, &downs(6, &[Key::Select, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]))
        }
        // Settings → Advanced, the cursor on the Amazon interface.
        "settings-advanced" => return settings_shell(f, &downs(13, &[Key::Select])),
        // The Books tab's top level with the sample books, the cursor on "Want to Read".
        "books" => return books_shell(f, &[Key::Down, Key::Down, Key::Down]),
        // Inside "Want to Read", the cursor on "Confessions".
        "blueprint" => return blueprint_shell(f, false, &[]),
        "blueprint-night" => return blueprint_shell(f, true, &[Key::RightNext]),
        "blueprint-contents" => return blueprint_shell(f, false, &[Key::Menu, Key::Select]),
        "blueprint-menu" => return blueprint_shell(f, false, &[Key::Menu]),
        "blueprint-home" => return blueprint_shell(f, false, &[Key::RightNext, Key::Home]),
        "chess" => return chess_shell(f, CHESS, &[Key::Down, Key::Select]),
        "chess-picked" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Up, Key::Up, Key::Select]),
        "chess-new" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Menu, Key::Up, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]),
        "chess-menu" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Menu]),
        "chess-become" => return chess_shell(f, "1. a4 b5 2. axb5 a6 3. bxa6 Nc6 4. a7 h6 5. h3 Rb8", &[Key::Down, Key::Select, Key::RightNext, Key::RightNext, Key::RightNext, Key::RightNext, Key::Select, Key::Select]),
        "chess-puzzle" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Menu, Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]),
        "chess-solved" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Menu, Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select, Key::Menu, Key::Down, Key::Select]),
        "chess-puzzles" => return chess_shell(f, CHESS, &[Key::Down, Key::Select, Key::Menu, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select, Key::Down, Key::Down, Key::Down, Key::Down, Key::Down]),
        "chess-home" => return chess_shell(f, CHESS, &[Key::Down]),
        "blueprint-covers" => return blueprint_shell(f, false, &[Key::Back]),
        "books-folder" => return books_shell(f, &[Key::Down, Key::Down, Key::Down, Key::Select, Key::Down]),
        // The Books menu over the top level.
        "books-menu" => return books_shell(f, &[Key::Menu]),
        // The cover grid's top level, the cursor on "Flatland".
        "books-covers" => return books_shell_view(f, &[Key::Right, Key::Right, Key::Right, Key::Right, Key::Right], true),
        // Inside "Want to Read" as covers, the cursor on "Meditations".
        "books-covers-folder" => return books_shell_view(f, &[Key::Down, Key::Select, Key::Right, Key::Right], true),
        // The sleep screen with a wallpaper, then without one, and powerd's shutdown screen.
        "sleep" => revive_home::sleep::draw_sleep_screen(&mut c, &f, Some(&sample_wallpaper()), &SLEEP_NOW, true, 89, NEXT, DARKNESS),
        "sleep-text" => revive_home::sleep::draw_sleep_screen(&mut c, &f, None, &SLEEP_NOW, true, 89, NEXT, DARKNESS),
        // The picture at a restart and while the Kindle starts: installer/splash.png.
        "boot" => draw_boot(&mut c, &f),
        "shutdown" => revive_home::sleep::draw_shutdown_screen(&mut c, &f, DARKNESS),
        other => {
            return Err(format!(
                "unknown screen '{other}' (expected topbar, tabbar, today, today-empty, today-arabic, today-book, today-focused, today-crowded, keyboard, list, tasks, task-edit, calendar, event-edit, settings, settings-advanced, books, books-folder, books-menu, books-covers, books-covers-folder, sleep, sleep-text, boot or shutdown)"
            ))
        }
    }
    Ok(c)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut screen, mut out) = (None, None);
    let mut look = (Language::English, Family::Sans, None);
    let mut file = (None, 1);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--screen" => screen = args.get(i + 1).cloned(),
            "--out" => out = args.get(i + 1).cloned(),
            "--language" => look.0 = Language::parse(args.get(i + 1).map_or("", String::as_str)),
            "--font" => look.1 = Family::parse(args.get(i + 1).map_or("", String::as_str)),
            "--file" => file.0 = args.get(i + 1).map(PathBuf::from),
            "--sheet" => file.1 = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(1).max(1),
            "--koreader" => look.2 = args.get(i + 1).map(PathBuf::from),
            other => {
                eprintln!("unexpected argument '{other}'");
                return ExitCode::from(2);
            }
        }
        i += 2;
    }
    let (Some(screen), Some(out)) = (screen, out) else {
        eprintln!("usage: revive-preview --screen <topbar|tabbar|today|today-empty|today-arabic|today-book|today-focused|today-crowded|keyboard|list|tasks|task-edit|calendar|event-edit|settings|settings-language|settings-advanced|books|books-folder|books-menu|books-covers|books-covers-folder|blueprint|blueprint-night|blueprint-contents|blueprint-menu|blueprint-home|blueprint-covers|chess|chess-picked|chess-new|chess-menu|chess-become|chess-puzzle|chess-solved|chess-puzzles|chess-home|sleep|sleep-text|shutdown> --out <file.png> [--language it] [--font \"Geist Pixel\"] [--koreader <folder>] [--file <file.md>] [--sheet <n>]");
        return ExitCode::from(2);
    };
    let _ = LOOK.set(look);
    let _ = FILE.set(file);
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
