//! The Books tab: the books in the documents folder, most recently read first, each opened
//! straight in KOReader (installed as the plugin with id `koreader`). The last row and Menu
//! open KOReader's own library. The `Library` is shared with the Home tab's
//! CONTINUE READING card.
use ink_ui::{draw_header, Fonts, ListRow, ListView};
use k4_platform::{Key, Rect};
use revive_core::books::{scan_books, Book, DONE_AT};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, RenderCx};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::editor::draw_message;

pub const KOREADER_ID: &str = "koreader";
pub const NOT_INSTALLED: &str = "KOReader is not installed";
pub const OPEN_LIBRARY: &str = "Open KOReader library";
pub const HINT: &str = "Menu: KOReader library";
/// A shown tab looks for new books at most this often; focusing the Books tab looks at once.
pub const RESCAN_EVERY: Duration = Duration::from_secs(60);

/// The books and the KOReader that opens them.
pub struct Library {
    root: PathBuf,
    koreader: Option<AppManifest>,
    books: Vec<Book>,
    scanned: Option<Instant>,
}

/// One library for the whole home screen (single-threaded).
pub type SharedLibrary = Rc<RefCell<Library>>;

impl Library {
    pub fn new(root: PathBuf, koreader: Option<AppManifest>) -> Self {
        Library { root, koreader, books: Vec::new(), scanned: None }
    }

    pub fn shared(self) -> SharedLibrary {
        Rc::new(RefCell::new(self))
    }

    /// Scans the documents folder if it never was, or not for `RESCAN_EVERY`. A title the
    /// fonts cannot draw (Arabic) is shown as the file name.
    pub fn refresh(&mut self, fonts: &Fonts) {
        if self.scanned.is_some_and(|t| t.elapsed() < RESCAN_EVERY) {
            return;
        }
        self.books = scan_books(&self.root, |t| t.chars().all(|c| fonts.has_glyph(c)));
        self.scanned = Some(Instant::now());
    }

    /// Makes the next `refresh` scan.
    pub fn expire(&mut self) {
        self.scanned = None;
    }

    pub fn books(&self) -> &[Book] {
        &self.books
    }

    /// The book to continue: the most recently read one that is not finished.
    pub fn current(&self) -> Option<&Book> {
        self.books.iter().find(|b| b.last_opened.is_some() && b.percent.is_some_and(|p| p < DONE_AT))
    }

    /// KOReader opening `book`, or its own library for `None`; `None` without KOReader.
    pub fn open(&self, book: Option<&Path>) -> Option<Handoff> {
        let m = self.koreader.as_ref()?;
        let mut args = m.args.clone();
        args.extend(book.map(|p| p.to_string_lossy().into_owned()));
        Some(Handoff::LaunchExternal { program: m.exec.to_string_lossy().into_owned(), args, handles_power: m.handles_power })
    }
}

pub struct BooksApp {
    library: SharedLibrary,
    list: ListView,
    /// Rows per page at the last render.
    page: usize,
    focused: bool,
    message: Option<&'static str>,
}

impl BooksApp {
    pub fn new(library: SharedLibrary) -> Self {
        BooksApp { library, list: ListView::default(), page: 1, focused: false, message: None }
    }

    /// `Books · 23`.
    pub fn header(&self) -> String {
        format!("Books · {}", self.library.borrow().books().len())
    }

    /// The rows as drawn: the books, then `Open KOReader library`.
    pub fn rows(&self) -> Vec<ListRow> {
        let library = self.library.borrow();
        let books = library.books().iter().map(|b| ListRow { text: b.title.clone(), detail: Some(b.progress()), ..Default::default() });
        books.chain([ListRow { text: OPEN_LIBRARY.into(), ..Default::default() }]).collect()
    }

    pub fn selected(&self) -> usize {
        self.list.selected
    }

    /// The line under the header (KOReader missing).
    pub fn message(&self) -> Option<&str> {
        self.message
    }

    fn open(&mut self, book: Option<PathBuf>) -> AppAction {
        let handoff = self.library.borrow().open(book.as_deref());
        match handoff {
            Some(h) => AppAction::Handoff(h),
            None => {
                self.message = Some(NOT_INSTALLED);
                AppAction::Redraw
            }
        }
    }

    fn key(&mut self, key: Key) -> AppAction {
        // The list may have changed since the last render (a rescan).
        let len = self.library.borrow().books().len() + 1;
        let before = self.list.selected.min(len - 1);
        self.list.selected = before;
        match key {
            Key::Up => self.list.move_by(-1, len),
            Key::Down => self.list.move_by(1, len),
            Key::LeftNext | Key::RightNext => self.list.page(1, len, self.page),
            Key::LeftPrev | Key::RightPrev => self.list.page(-1, len, self.page),
            Key::Menu => return self.open(None),
            Key::Select => {
                let book = self.library.borrow().books().get(before).map(|b| b.path.clone());
                return self.open(book);
            }
            // Back, Left, Right and the rest are the layout's.
            _ => return AppAction::None,
        }
        if self.list.selected == before { AppAction::None } else { AppAction::RedrawQuiet }
    }
}

impl App for BooksApp {
    fn id(&self) -> &str {
        "books"
    }

    fn title(&self) -> &str {
        "Books"
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        self.library.borrow_mut().refresh(cx.fonts);
        let dark = cx.settings.text_darkness;
        let body = draw_header(cx.canvas, cx.fonts, area, &self.header(), HINT, dark);
        let body = draw_message(cx.canvas, cx.fonts, body, self.message, dark);
        self.page = ListView::visible(body);
        let rows = self.rows();
        self.list.draw(cx.canvas, cx.fonts, body, &rows, self.focused, dark);
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        let Gesture::Tap(key) = g else { return AppAction::None };
        let had_message = self.message.take().is_some();
        // Keys the layout acts on keep `None`; its own redraw clears the message.
        let layout_key = matches!(key, Key::Back | Key::Up | Key::Left | Key::Right);
        match self.key(key) {
            AppAction::None if had_message && !layout_key => AppAction::Redraw,
            a => a,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    /// Focus entering looks for new books at the next render; leaving drops the message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if focused {
            self.library.borrow_mut().expire();
        } else {
            self.message = None;
        }
    }
}
