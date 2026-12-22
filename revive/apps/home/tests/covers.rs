use ink_ui::{Canvas, Fonts, HEADER_H};
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::Agenda;
use revive_home::books::{BooksApp, Library};
use revive_home::shell::Shell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

#[path = "../../../crates/revive-core/tests/support/mod.rs"]
mod support;

struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("revive-home-covers-{}-{name}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths {
        Paths::from_root(Some(&self.0))
    }
    fn book(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.paths().documents_dir().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }
    fn app(&self, settings: &Settings) -> BooksApp {
        self.app_with(settings, Some(koreader()))
    }
    fn app_with(&self, settings: &Settings, koreader: Option<AppManifest>) -> BooksApp {
        let library = Library::new(self.paths().documents_dir(), koreader, Rc::new(Fonts::embedded())).shared();
        let mut app = BooksApp::new(library, settings, self.paths().covers_dir());
        render(&mut app);
        app.set_focused(true);
        render(&mut app);
        app
    }
    fn cache_files(&self, ext: &str) -> usize {
        fs::read_dir(self.paths().covers_dir()).map_or(0, |d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == ext)).count())
    }
}
impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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

const SUNDAY: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };
fn status() -> DeviceStatus {
    DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected }
}
fn covers() -> Settings {
    Settings { books_covers: true, ..Settings::default() }
}
fn render(app: &mut BooksApp) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    app.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: SUNDAY, status: &st, weather: None }, CONTENT);
    c
}
fn tap(app: &mut BooksApp, k: Key) -> AppAction {
    app.on_gesture(Gesture::Tap(k))
}

/// Ticks as an idle owner would until the covers are done (at most 10 s).
fn settle(app: &mut BooksApp) {
    let end = Instant::now() + Duration::from_secs(10);
    while app.busy() && Instant::now() < end {
        if app.tick(true) {
            render(app);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.busy(), "covers did not finish");
}

#[test]
fn the_menu_switches_between_list_and_covers() {
    let root = TempRoot::new("view");
    for i in 0..4 {
        root.book(&format!("Book {i}.pdf"), b"x");
    }
    let mut app = root.app(&Settings::default());
    assert_eq!(tap(&mut app, Key::Right), AppAction::None, "the list leaves Right to the layout");
    assert_eq!(tap(&mut app, Key::Menu), AppAction::Redraw);
    assert_eq!(tap(&mut app, Key::Select), AppAction::SettingsChanged(covers()), "View: List → Covers");
    app.settings_changed(&covers());
    tap(&mut app, Key::Back);
    render(&mut app);
    assert_eq!(tap(&mut app, Key::Right), AppAction::RedrawQuiet, "the grid moves right");
    assert_eq!(app.selected(), 1);
}

#[test]
fn arrows_move_in_the_grid_and_page_keys_page() {
    let root = TempRoot::new("grid");
    for i in 0..20 {
        root.book(&format!("Book {i:02}.pdf"), b"x");
    }
    let mut app = root.app(&covers());
    let mut go = |k: Key| (tap(&mut app, k), app.selected());
    assert_eq!(go(Key::Right), (AppAction::RedrawQuiet, 1));
    assert_eq!(go(Key::Down), (AppAction::RedrawQuiet, 4));
    assert_eq!(go(Key::Left), (AppAction::RedrawQuiet, 3));
    assert_eq!(go(Key::Left), (AppAction::RedrawQuiet, 2), "Left wraps to the row above");
    assert_eq!(go(Key::Up), (AppAction::None, 2), "Up from the top row is the layout's");
    assert_eq!(go(Key::RightNext), (AppAction::RedrawQuiet, 11));
    assert_eq!(go(Key::LeftPrev), (AppAction::RedrawQuiet, 2));
    assert_eq!(go(Key::LeftNext), (AppAction::RedrawQuiet, 11));
    assert_eq!(go(Key::RightNext), (AppAction::RedrawQuiet, 19));
    assert_eq!(go(Key::Right), (AppAction::None, 19), "Right after the last is the layout's");
    assert_eq!(go(Key::Down), (AppAction::None, 19));
    assert_eq!(go(Key::Up), (AppAction::RedrawQuiet, 16));
    assert_eq!(go(Key::Left), (AppAction::RedrawQuiet, 15));
    assert_eq!(go(Key::Down), (AppAction::RedrawQuiet, 18));
    for _ in 0..6 {
        go(Key::Up);
    }
    assert_eq!(go(Key::Left), (AppAction::None, 0), "Left before the first is the layout's");
}

#[test]
fn select_and_back_work_in_the_grid() {
    let root = TempRoot::new("enter");
    let book = root.book("Shelf/Inside.pdf", b"x");
    root.book("Top.pdf", b"x");
    let mut app = root.app(&covers());
    assert_eq!(tap(&mut app, Key::Select), AppAction::Redraw);
    assert_eq!(app.header(), "Books › Shelf");
    render(&mut app);
    assert_eq!(
        tap(&mut app, Key::Select),
        AppAction::Handoff(Handoff::LaunchExternal { program: "/mnt/us/koreader/koreader.sh".into(), args: vec![book.to_string_lossy().into_owned()], handles_power: true })
    );
    assert_eq!(tap(&mut app, Key::Back), AppAction::Redraw);
    assert_eq!((app.header().as_str(), app.selected()), ("Books", 0));
}

#[test]
fn covers_are_built_in_the_background_only_when_idle() {
    let root = TempRoot::new("build");
    root.book("A Book.epub", &support::epub(support::JPEG));
    root.book("Broken.epub", b"not a zip");
    root.book("Paper.pdf", b"x");
    let reader = AppManifest { exec: support::fake_koreader(&root.0).join("koreader.sh"), ..koreader() };
    let mut app = root.app_with(&covers(), Some(reader));
    let before = render(&mut app);
    assert!(app.busy(), "three covers to build");
    assert!(!app.tick(false));
    std::thread::sleep(Duration::from_millis(50));
    assert!(!app.tick(false));
    assert!(!root.paths().covers_dir().exists(), "nothing is built while keys are pressed");
    settle(&mut app);
    assert_eq!((root.cache_files("png"), root.cache_files("none")), (2, 1), "an EPUB's cover, a PDF's and a no-cover marker");
    let after = render(&mut app);
    // The first tile shows the JPEG's black box in the middle of its cover.
    let (x, y) = (CONTENT.x as u32 + 34 + 66, (CONTENT.y + HEADER_H) as u32 + 6 + 66);
    assert_eq!(after.frame.get(x, y), 0);
    assert_ne!(before.frame.get(x, y), after.frame.get(x, y));
    // Another start finds them all in the cache: no work.
    let mut again = root.app(&covers());
    render(&mut again);
    assert!(!again.busy());
    // Without KOReader nothing can draw a PDF: no work.
    let root = TempRoot::new("no-koreader");
    root.book("Paper.pdf", b"x");
    assert!(!root.app_with(&covers(), None).busy());
}

#[test]
fn the_shell_ticks_only_the_tab_shown() {
    let root = TempRoot::new("shell");
    root.book("A Book.epub", &support::epub(&support::png(40, 60, 0)));
    let agenda = Agenda::load(&root.paths()).shared();
    let mut shell = Shell::new(Fonts::embedded(), covers(), &[koreader()], SUNDAY, status(), agenda, &root.paths(), System::unavailable());
    shell.render();
    assert!(!shell.busy());
    shell.on_gesture(Gesture::Tap(Key::Right));
    shell.render();
    assert!(shell.busy());
    let end = Instant::now() + Duration::from_secs(10);
    let mut redraws = 0;
    while shell.busy() && Instant::now() < end {
        if shell.tick(true) {
            redraws += 1;
            shell.render();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((shell.busy(), redraws), (false, 1));
}

#[test]
fn an_unwritable_cache_is_tried_once_per_book_then_made_up_covers() {
    let root = TempRoot::new("readonly");
    root.book("A Book.epub", &support::epub(support::JPEG));
    fs::create_dir_all(root.paths().cache_dir()).unwrap();
    fs::write(root.paths().covers_dir(), b"a file, not a folder").unwrap();
    let mut app = root.app(&covers());
    assert!(app.busy());
    let end = Instant::now() + Duration::from_secs(10);
    let mut arrived = 0;
    while app.busy() && Instant::now() < end {
        if app.tick(true) {
            arrived += 1;
            render(&mut app);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((app.busy(), arrived), (false, 1), "one attempt, then a made-up cover");
    for _ in 0..20 {
        render(&mut app);
        assert!(!app.tick(true));
    }
    assert!(!app.busy());
}
