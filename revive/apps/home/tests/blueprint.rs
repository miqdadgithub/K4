//! Markdown files through the whole home screen: opened from Books, read, ticked, closed.
use ink_ui::Fonts;
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_core::books::{read_place, scan_books};
use revive_core::{Gesture, LocalTime, Paths, Settings};
use revive_home::agenda::Agenda;
use revive_home::blueprint::Blueprint;
use revive_home::shell::Shell;
use std::fs;
use std::path::PathBuf;

const PLAN: &str = "\u{feff}# Plan\r\n\r\n- [ ] Così\r\n- [x] Two\r\n- [ ] Three\r\n";

struct Kindle {
    root: PathBuf,
    shell: Shell,
}

impl Kindle {
    fn new(name: &str, text: &str) -> Kindle {
        let root = std::env::temp_dir().join(format!("revive-blueprint-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = Paths::from_root(Some(&root));
        fs::create_dir_all(paths.documents_dir().join("House")).unwrap();
        fs::write(paths.documents_dir().join("House/plan.md"), text).unwrap();
        let status = DeviceStatus { battery_pct: 50, charging: false, wifi: WifiState::Off };
        let agenda = Agenda::load(&paths).shared();
        let shell = Shell::new(Fonts::embedded(), Settings::default(), &[], LocalTime::EPOCH, status, agenda, &paths, System::unavailable());
        Kindle { root, shell }
    }
    fn file(&self) -> PathBuf {
        self.root.join("documents/House/plan.md")
    }
    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }
    fn keys(&mut self, keys: &[Key]) {
        for &k in keys {
            self.shell.on_gesture(Gesture::Tap(k));
            self.shell.render();
        }
    }
    /// Books, the folder, the file.
    fn open(&mut self) {
        self.shell.render();
        self.keys(&[Key::Right, Key::Down, Key::Select, Key::Select]);
    }
}

impl Drop for Kindle {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_tick_changes_one_letter_of_the_file() {
    let mut k = Kindle::new("tick", PLAN);
    k.open();
    k.keys(&[Key::Select]);
    assert_eq!(k.text(), PLAN.replace("[ ] Così", "[x] Così"), "and the mark and line ends stay");
    assert_eq!(fs::read_to_string(k.file().with_extension("md.bak")).unwrap(), PLAN);
    k.keys(&[Key::Down, Key::Select]);
    assert_eq!(k.text(), PLAN.replace("[ ] Così", "[x] Così").replace("[x] Two", "[ ] Two"));
    k.keys(&[Key::Back]);
    // Its boxes are its progress, in Books and on Home.
    let book = scan_books(&k.root.join("documents"), |_| true).remove(0);
    assert_eq!((book.title.as_str(), book.progress().as_str()), ("plan", "33 %"));
    assert!(k.shell.focused(), "back in Books, on the file");
    k.keys(&[Key::Select, Key::Home]);
    assert_eq!((k.shell.selected(), k.shell.focused()), (0, false));
}

#[test]
fn a_file_changed_elsewhere_is_not_written_over() {
    let mut k = Kindle::new("changed", PLAN);
    k.open();
    let new = "New first line\n\n- [ ] Così\n";
    fs::write(k.file(), new).unwrap();
    k.keys(&[Key::Select]);
    assert_eq!(k.text(), new);
    k.keys(&[Key::Select]);
    assert_eq!(k.text(), new.replace("[ ]", "[x]"), "the new one is shown now");
}

#[test]
fn it_opens_again_where_it_was_closed() {
    let text = format!("# One\n\n{}\n\n# Two\n\n{}\n", "word ".repeat(1500), "word ".repeat(1500));
    let mut k = Kindle::new("again", &text);
    k.open();
    k.keys(&[Key::RightNext; 5]);
    k.keys(&[Key::Back]);
    let (fonts, s) = (Fonts::embedded(), Settings::default());
    let mut b = Blueprint::open(&k.file(), &fonts, &s).unwrap();
    assert_eq!(b.sheet().0, 6);
    // Larger letters: other sheets, the same place.
    b.settings_changed(&Settings { blueprint_text: 27, ..s }, &fonts);
    assert_eq!(b.sheet().0, 7);
    b.key(Key::Right, &fonts);
    let two = b.sheet().0;
    b.key(Key::Left, &fonts);
    assert_eq!(b.sheet().0, 1);
    b.key(Key::Right, &fonts);
    assert_eq!(b.sheet().0, two, "the heading after this sheet");
}

#[test]
fn a_minute_later_the_place_is_kept_without_closing() {
    let mut k = Kindle::new("minute", &"word ".repeat(3000));
    k.open();
    k.keys(&[Key::RightNext]);
    assert_eq!(read_place(&k.file()), None);
    k.shell.set_now(LocalTime { minute: 1, ..LocalTime::EPOCH });
    let place = read_place(&k.file()).unwrap();
    assert!(place.at > 0 && place.percent < 1.0);
}

#[test]
fn a_file_that_is_too_big_is_named_not_opened() {
    let mut k = Kindle::new("big", &"x".repeat((2 << 20) + 1));
    k.open();
    k.keys(&[Key::Back]);
    // Books went up a folder: the blueprint was not open.
    assert!(k.shell.ui_state(0).books.folder.is_empty());
}

#[test]
fn css_is_run_or_shown_as_code() {
    let k = Kindle::new("css", &format!("<style>\n{}</style>\n\n<p class=\"a\">Hello</p>\n", ".a { padding: 4px }\n".repeat(60)));
    let fonts = Fonts::embedded();
    let mut b = Blueprint::open(&k.file(), &fonts, &Settings::default()).unwrap();
    assert_eq!(b.sheet(), (1, 1));
    for key in [Key::Menu, Key::Down, Key::Down, Key::Down, Key::Select] {
        b.key(key, &fonts);
    }
    assert!(b.sheet().1 > 1, "the 60 lines of code");
}
