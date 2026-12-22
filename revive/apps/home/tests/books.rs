use ink_ui::{Canvas, Fonts, Icon};
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_core::books::BooksPlace;
use revive_core::layout::CONTENT;
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::Agenda;
use revive_home::books::{fit_path, BooksApp, Library, SharedLibrary, EMPTY_FOLDER, NOT_INSTALLED, UNTITLED_FOLDER};
use revive_home::shell::Shell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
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
    fn folder(&self, rel: &str) {
        fs::create_dir_all(self.paths().documents_dir().join(rel)).unwrap();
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
        Library::new(self.paths().documents_dir(), koreader.then(koreader_manifest), Rc::new(Fonts::embedded())).shared()
    }
    fn app(&self) -> BooksApp {
        let mut app = BooksApp::new(self.library(true), &Settings::default(), self.paths().covers_dir());
        render(&mut app);
        app.set_focused(true);
        render(&mut app);
        app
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
fn opens(p: &std::path::Path) -> AppAction {
    launch(vec![p.to_string_lossy().into_owned()])
}
fn rows(app: &BooksApp) -> Vec<(Option<Icon>, String, Option<String>)> {
    app.rows().into_iter().map(|r| (r.icon, r.text, r.detail)).collect()
}
fn texts(app: &BooksApp) -> Vec<String> {
    app.rows().into_iter().map(|r| r.text).collect()
}
fn s(t: &str) -> Option<String> {
    Some(t.to_string())
}
fn keys(app: &mut BooksApp, ks: &[Key]) {
    for &k in ks {
        app.on_gesture(tap(k));
    }
}

/// Top level: "The Stranger" read 42 % (newest), "Manifesto" finished, "Fresh" new;
/// "Want to Read" holds "Dune" (10 %, oldest) and the folder "Sci-Fi" (Foundation);
/// "Read" is empty; "dictionaries" is Amazon's and never shown.
struct Sample {
    stranger: PathBuf,
    dune: PathBuf,
    foundation: PathBuf,
}
fn sample(root: &TempRoot) -> Sample {
    let stranger = root.book("The_Stranger.pdf");
    root.sidecar("The_Stranger.pdf", 0.42, Some("The Stranger"), 10);
    root.book("Manifesto.pdf");
    root.sidecar("Manifesto.pdf", 1.0, None, 100);
    root.book("Fresh.epub");
    let dune = root.book("Want to Read/Dune.epub");
    root.sidecar("Want to Read/Dune.epub", 0.1, None, 1000);
    let foundation = root.book("Want to Read/Sci-Fi/Foundation.epub");
    root.folder("Read");
    root.book("dictionaries/Oxford.mobi");
    Sample { stranger, dune, foundation }
}

#[test]
fn the_top_level_lists_recent_then_folders_then_books() {
    let root = TempRoot::new("top");
    sample(&root);
    let mut app = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
    assert_eq!((app.id(), app.title(), app.takes_focus()), ("books", "Books", true));
    let c = render(&mut app);
    assert!(c.frame.pixels.iter().any(|&p| p < 128));
    assert_eq!(app.header(), "Books");
    assert_eq!(
        rows(&app),
        [
            (Some(Icon::Clock), "Recent".into(), s("3")),
            (Some(Icon::Folder), "Read".into(), s("0")),
            (Some(Icon::Folder), "Want to Read".into(), s("2")),
            (None, "The Stranger".into(), s("42 %")),
            (None, "Manifesto".into(), s("done")),
            (None, "Fresh".into(), s("new")),
        ]
    );
}

#[test]
fn select_enters_a_folder_and_back_comes_out_on_it() {
    let root = TempRoot::new("enter");
    let sample = sample(&root);
    let mut app = root.app();
    keys(&mut app, &[Key::Down, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(app.header(), "Books › Want to Read");
    assert_eq!(rows(&app), [(Some(Icon::Folder), "Sci-Fi".into(), s("1")), (None, "Dune".into(), s("10 %"))]);
    assert_eq!(app.selected(), 0);
    keys(&mut app, &[Key::Select]);
    assert_eq!(app.header(), "Books › Want to Read › Sci-Fi");
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&sample.foundation));
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    keys(&mut app, &[Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&sample.dune));
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    assert_eq!(app.header(), "Books");
    assert_eq!(app.selected(), 2, "the cursor is on the folder just left");
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::None, "Back at the top is the layout's");
}

#[test]
fn recent_lists_the_read_books_newest_first() {
    let root = TempRoot::new("recent");
    let sample = sample(&root);
    let mut app = root.app();
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(app.header(), "Books › Recent");
    assert_eq!(texts(&app), ["The Stranger", "Manifesto", "Dune"]);
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&sample.stranger));
    keys(&mut app, &[Key::Back]);
    assert_eq!((app.header().as_str(), app.selected()), ("Books", 0));
}

#[test]
fn an_empty_folder_says_so() {
    let root = TempRoot::new("empty");
    sample(&root);
    let mut app = root.app();
    keys(&mut app, &[Key::Down, Key::Select]);
    assert_eq!(app.header(), "Books › Read");
    assert_eq!(texts(&app), [EMPTY_FOLDER]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Down)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw);
    assert_eq!(app.header(), "Books");
}

#[test]
fn an_empty_documents_folder_still_works() {
    let root = TempRoot::new("nothing");
    let mut app = root.app();
    assert_eq!(texts(&app), [EMPTY_FOLDER]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::None);
    assert_eq!(app.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    keys(&mut app, &[Key::Down, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), launch(vec![]), "the menu still opens the KOReader library");
}

#[test]
fn the_menu_sorts_by_title_and_opens_the_koreader_library() {
    let root = TempRoot::new("menu");
    sample(&root);
    let mut app = root.app();
    assert_eq!(app.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    keys(&mut app, &[Key::Down]);
    let by_title = Settings { books_by_title: true, ..Settings::default() };
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::SettingsChanged(by_title.clone()), "Sort: Recent → Title, saved by the shell");
    app.settings_changed(&by_title);
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::Redraw, "Back closes the menu");
    assert_eq!(&texts(&app)[3..], ["Fresh", "Manifesto", "The Stranger"]);
    assert_eq!(app.on_gesture(tap(Key::Back)), AppAction::None, "the menu is closed");
    app.set_focused(true);
    keys(&mut app, &[Key::Menu, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Up)), AppAction::RedrawQuiet, "Up stays in the menu");
    keys(&mut app, &[Key::Down, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), launch(vec![]));
}

#[test]
fn each_folder_remembers_its_row() {
    let root = TempRoot::new("remember");
    let sample = sample(&root);
    let mut app = root.app();
    keys(&mut app, &[Key::Down, Key::Down, Key::Select, Key::Down, Key::Back, Key::Up, Key::Select, Key::Back, Key::Down, Key::Select]);
    assert_eq!(app.header(), "Books › Want to Read");
    assert_eq!(app.on_gesture(tap(Key::Select)), opens(&sample.dune));
}

#[test]
fn page_keys_move_a_page() {
    let root = TempRoot::new("page");
    for i in 0..30 {
        root.book(&format!("Book {i:02}.epub"));
    }
    let mut app = root.app();
    assert_eq!(app.on_gesture(tap(Key::RightNext)), AppAction::RedrawQuiet);
    let page = app.selected();
    assert!(page >= 5, "a page is several rows: {page}");
    keys(&mut app, &[Key::LeftNext]);
    assert_eq!(app.selected(), 2 * page);
    keys(&mut app, &[Key::RightPrev]);
    assert_eq!(app.selected(), page);
}

#[test]
fn deep_paths_are_cut_from_the_left() {
    let short = |s: &str| s.chars().count() <= 12;
    assert_eq!(fit_path(&["Books", "A"], short), "Books › A");
    assert_eq!(fit_path(&["Books", "A", "B", "C"], short), "… › B › C");
    assert_eq!(fit_path(&["Books", "A", "A very long folder"], short), "… › A very long folder", "draw_fit cuts the rest");
    assert_eq!(fit_path(&["Books"], short), "Books");
}

#[test]
fn the_place_comes_back_after_a_restore() {
    let root = TempRoot::new("place");
    let sample = sample(&root);
    let mut app = root.app();
    keys(&mut app, &[Key::Down, Key::Down, Key::Select, Key::Select]);
    let place = app.books_place().unwrap();
    assert_eq!(
        place,
        BooksPlace { recent: false, folder: "Want to Read/Sci-Fi".into(), selected: "Want to Read/Sci-Fi/Foundation.epub".into() }
    );
    let mut again = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
    again.restore_books_place(&place);
    again.set_focused(true);
    render(&mut again);
    assert_eq!(again.header(), "Books › Want to Read › Sci-Fi");
    assert_eq!(again.on_gesture(tap(Key::Select)), opens(&sample.foundation));
    keys(&mut again, &[Key::Back]);
    assert_eq!((again.header().as_str(), again.selected()), ("Books › Want to Read", 0), "on Sci-Fi");
    keys(&mut again, &[Key::Back]);
    assert_eq!((again.header().as_str(), again.selected()), ("Books", 2), "on Want to Read");
}

#[test]
fn a_gone_or_outside_folder_restores_the_top_level() {
    let root = TempRoot::new("gone");
    sample(&root);
    let outside = root.0.join("outside");
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.paths().documents_dir().join("Link")).unwrap();
    for folder in ["Gone", "../..", "/etc", "Read/../../x", "Link"] {
        let mut app = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
        app.restore_books_place(&BooksPlace { folder: folder.into(), ..BooksPlace::default() });
        render(&mut app);
        assert_eq!(app.header(), "Books", "{folder}");
    }
    let mut app = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
    app.restore_books_place(&BooksPlace { recent: true, selected: "Manifesto.pdf".into(), ..BooksPlace::default() });
    render(&mut app);
    assert_eq!((app.header().as_str(), app.selected()), ("Books › Recent", 1));
}

#[test]
fn without_koreader_select_says_it_is_not_installed() {
    let root = TempRoot::new("missing");
    sample(&root);
    let mut app = BooksApp::new(root.library(false), &Settings::default(), root.paths().covers_dir());
    app.set_focused(true);
    render(&mut app);
    keys(&mut app, &[Key::Down, Key::Down, Key::Down]);
    assert_eq!(app.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert_eq!(app.message(), Some(NOT_INSTALLED));
}

#[test]
fn recent_is_scanned_again_when_focused() {
    let root = TempRoot::new("rescan");
    root.book("One.epub");
    root.sidecar("One.epub", 0.5, None, 10);
    let mut app = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
    render(&mut app);
    assert_eq!(rows(&app)[0], (Some(Icon::Clock), "Recent".into(), s("1")));
    root.book("Two.epub");
    root.sidecar("Two.epub", 0.5, None, 5);
    render(&mut app);
    assert_eq!(rows(&app)[0].2, s("1"), "not on every render");
    app.set_focused(true);
    render(&mut app);
    assert_eq!(rows(&app)[0].2, s("2"));
    assert_eq!(texts(&app).len(), 3);
}

#[test]
fn titles_the_font_cannot_draw_use_the_file_name_or_untitled() {
    let root = TempRoot::new("glyphs");
    root.book("Arabic/Al_Muqaddimah.epub");
    root.sidecar("Arabic/Al_Muqaddimah.epub", 0.2, Some("戦争と平和"), 5);
    root.book("Arabic/戦争.epub");
    root.book("Arabic/كليلة ودمنة.epub");
    root.book("Arabic/Les.epub");
    root.sidecar("Arabic/Les.epub", 0.1, Some("Les Misérables"), 10);
    let mut app = root.app();
    keys(&mut app, &[Key::Down, Key::Select]);
    assert_eq!(texts(&app), ["Al Muqaddimah", "Les Misérables", "Untitled (epub)", "كليلة ودمنة"]);
}

#[test]
fn folder_names_the_font_cannot_draw_are_untitled_folders() {
    let root = TempRoot::new("folder-glyphs");
    let book = root.book("本/Sci-Fi/Dune.epub");
    root.book("Latin/Book.epub");
    let mut app = root.app();
    assert_eq!(texts(&app), ["Latin", UNTITLED_FOLDER]);
    keys(&mut app, &[Key::Down, Key::Select]);
    assert_eq!(app.header(), format!("Books › {UNTITLED_FOLDER}"));
    keys(&mut app, &[Key::Select]);
    assert_eq!(app.header(), format!("Books › {UNTITLED_FOLDER} › Sci-Fi"));
    let place = app.books_place().unwrap();
    assert_eq!(place.folder, "本/Sci-Fi", "the real path is kept");
    let mut again = BooksApp::new(root.library(true), &Settings::default(), root.paths().covers_dir());
    again.restore_books_place(&place);
    render(&mut again);
    assert_eq!(again.on_gesture(tap(Key::Select)), opens(&book));
    keys(&mut again, &[Key::Back, Key::Back]);
    assert_eq!((again.header().as_str(), again.selected()), ("Books", 1), "back on the untitled folder");
}

#[test]
fn the_shell_comes_back_to_the_same_tab_folder_and_book() {
    let root = TempRoot::new("shell");
    let sample = sample(&root);
    let mans = vec![koreader_manifest()];
    let shell = |root: &TempRoot| {
        let agenda = Agenda::load(&root.paths()).shared();
        let mut sh = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda, &root.paths(), System::unavailable());
        sh.render();
        sh
    };
    let mut first = shell(&root);
    for k in [Key::Right, Key::Select, Key::Down, Key::Down, Key::Select, Key::Down] {
        first.on_gesture(tap(k));
        first.render();
    }
    let state = first.ui_state(1_000);
    assert_eq!((state.saved_unix, state.tab, state.focused), (1_000, 1, true));
    let mut second = shell(&root);
    second.restore(&state);
    second.render();
    assert_eq!((second.selected(), second.focused()), (1, true));
    assert_eq!(second.on_gesture(tap(Key::Select)), opens(&sample.dune));
    // The sort order is a setting, saved by the shell in settings.toml.
    assert_eq!(second.on_gesture(tap(Key::Menu)), AppAction::Redraw);
    second.on_gesture(tap(Key::Down));
    assert_eq!(second.on_gesture(tap(Key::Select)), AppAction::Redraw);
    assert!(second.settings().books_by_title);
    assert!(fs::read_to_string(root.paths().settings()).unwrap().contains("books_sort = \"title\""));
    assert!(revive_core::load_settings(&root.paths().settings()).books_by_title);
}
