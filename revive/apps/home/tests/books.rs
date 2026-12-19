use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::Agenda;
use revive_home::books::{BooksApp, Library, SharedLibrary, NOT_INSTALLED, OPEN_LIBRARY};
use revive_home::shell::Shell;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop; books go in `documents`.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-books-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths {
        Paths::from_root(Some(&self.0))
    }
    fn book(&self, rel: &str) -> PathBuf {
        let p = self.paths().documents_dir().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
        p
    }
    /// A KOReader sidecar for `rel` with `percent` and an optional title, `age_s` old.
    fn sidecar(&self, rel: &str, percent: f32, title: Option<&str>, age_s: u64) {
        let (stem, ext) = rel.rsplit_once('.').unwrap();
        let p = self.paths().documents_dir().join(format!("{stem}.sdr/metadata.{ext}.lua"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let props = title.map(|t| format!("        [\"title\"] = \"{t}\",\n")).unwrap_or_default();
        fs::write(&p, format!("return {{\n    [\"doc_props\"] = {{\n{props}    }},\n    [\"percent_finished\"] = {percent},\n}}\n")).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age_s)).unwrap();
    }
    fn library(&self, koreader: bool) -> SharedLibrary {
        Library::new(self.paths().documents_dir(), koreader.then(koreader_manifest)).shared()
    }
}
impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn koreader_manifest() -> AppManifest {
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

const SUNDAY: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };
fn tap(k: Key) -> Gesture {
    Gesture::Tap(k)
}
fn status() -> DeviceStatus {
    DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected }
}
fn render(app: &mut BooksApp) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: SUNDAY, status: &st, weather: None }, CONTENT);
    c
}
fn launch(args: Vec<String>) -> AppAction {
    AppAction::Handoff(Handoff::LaunchExternal { program: "/mnt/us/koreader/koreader.sh".into(), args, handles_power: true })
}
fn texts(app: &BooksApp) -> Vec<(String, Option<String>)> {
    app.rows().into_iter().map(|r| (r.text, r.detail)).collect()
}

/// "The Stranger" read 42 % (newest), "Manifesto" finished, "Fresh" not opened.
fn sample(root: &TempRoot) -> (PathBuf, PathBuf, PathBuf) {
    let stranger = root.book("Books/The_Stranger.pdf");
    root.sidecar("Books/The_Stranger.pdf", 0.42, Some("The Stranger"), 10);
    let manifesto = root.book("Books/Manifesto.pdf");
    root.sidecar("Books/Manifesto.pdf", 1.0, None, 100);
    let fresh = root.book("Fresh.epub");
    (stranger, manifesto, fresh)
}

#[test]
fn lists_books_with_progress_then_the_library_row() {
    let root = TempRoot::new("list");
    sample(&root);
    root.book("You are Jailbroken.txt");
    let mut app = BooksApp::new(root.library(true));
    assert_eq!((app.id(), app.title(), app.takes_focus()), ("books", "Books", true));
    let c = render(&mut app);
    assert!(c.frame.pixels.iter().any(|&p| p < 128));
    assert_eq!(app.header(), "Books · 3");
    let some = |s: &str| Some(s.to_string());
    assert_eq!(
        texts(&app),
        [
            ("The Stranger".into(), some("42 %")),
            ("Manifesto".into(), some("done")),
            ("Fresh".into(), some("new")),
            (OPEN_LIBRARY.into(), None),
        ]
    );
}

#[test]
fn select_opens_the_book_in_koreader() {
    let root = TempRoot::new("open");
    let (_, manifesto, _) = sample(&root);
    let mut app = BooksApp::new(root.library(true));
    render(&mut app);
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::RedrawQuiet);
    assert_eq!(app.on_gesture(tap(Key::Select)), launch(vec![manifesto.to_string_lossy().into_owned()]));
}

#[test]
fn menu_and_the_last_row_open_the_koreader_library() {
    let root = TempRoot::new("library");
    sample(&root);
    let mut app = BooksApp::new(root.library(true));
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.on_gesture(tap(Key::Menu)), launch(vec![]));
    for _ in 0..3 {
        app.on_gesture(tap(Key::Down));
    }
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::None, "the library row is the last");
    assert_eq!(app.on_gesture(tap(Key::Select)), launch(vec![]));
    // Up from the first row leaves the list for the tab bar.
    app.on_gesture(tap(Key::LeftPrev));
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::None);
}

#[test]
fn without_koreader_select_says_it_is_not_installed() {
    let root = TempRoot::new("missing");
    sample(&root);
    let mut app = BooksApp::new(root.library(false));
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(app.message(), Some(NOT_INSTALLED));
    assert_eq!(app.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    assert_eq!(app.message(), Some(NOT_INSTALLED));
}

#[test]
fn page_keys_move_a_page() {
    let root = TempRoot::new("page");
    for i in 0..30 {
        root.book(&format!("Book {i:02}.epub"));
    }
    let mut app = BooksApp::new(root.library(true));
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.on_gesture(tap(Key::RightNext)), AppAction::RedrawQuiet);
    let page = app.selected();
    assert!(page >= 5, "a page is several rows: {page}");
    app.on_gesture(tap(Key::LeftNext));
    assert_eq!(app.selected(), 2 * page);
    app.on_gesture(tap(Key::RightPrev));
    assert_eq!(app.selected(), page);
}

#[test]
fn rescans_when_focused_but_not_on_every_render() {
    let root = TempRoot::new("rescan");
    root.book("One.epub");
    let mut app = BooksApp::new(root.library(true));
    render(&mut app);
    assert_eq!(app.header(), "Books · 1");
    root.book("Two.epub");
    render(&mut app);
    assert_eq!(app.header(), "Books · 1", "not every render");
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.header(), "Books · 2");
}

#[test]
fn titles_the_font_cannot_draw_use_the_file_name() {
    let root = TempRoot::new("glyphs");
    root.book("Arabic/Al_Muqaddimah.epub");
    root.sidecar("Arabic/Al_Muqaddimah.epub", 0.2, Some("المقدمة"), 5);
    root.book("Les.epub");
    root.sidecar("Les.epub", 0.1, Some("Les Misérables"), 10);
    let mut app = BooksApp::new(root.library(true));
    render(&mut app);
    let shown: Vec<String> = texts(&app).into_iter().map(|(t, _)| t).collect();
    assert_eq!(shown, ["Al Muqaddimah", "Les Misérables", OPEN_LIBRARY]);
}

#[test]
fn an_empty_folder_still_offers_the_library() {
    let root = TempRoot::new("empty");
    let mut app = BooksApp::new(root.library(true));
    app.set_focused(true);
    render(&mut app);
    assert_eq!(app.header(), "Books · 0");
    assert_eq!(app.rows().last().map(|r| r.text.as_str()), Some(OPEN_LIBRARY));
    assert_eq!(app.on_gesture(tap(Key::Select)), launch(vec![]));
}

#[test]
fn the_shell_opens_a_book_from_the_books_tab() {
    let root = TempRoot::new("shell");
    let (stranger, _, _) = sample(&root);
    let mans = vec![koreader_manifest()];
    let agenda = Agenda::load(&root.paths()).shared();
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda, &root.paths(), System::unavailable());
    shell.render();
    shell.on_gesture(tap(Key::Right));
    shell.render();
    assert_eq!(shell.on_gesture(tap(Key::Select)), AppAction::Redraw, "Select enters the list");
    shell.render();
    assert_eq!(shell.on_gesture(tap(Key::Select)), launch(vec![stranger.to_string_lossy().into_owned()]));
}
