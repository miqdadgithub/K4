//! The Books tab: a library browser over the documents folder. The top level lists
//! `Recent` (the books read in KOReader, newest first), then the folders, then the books;
//! Select enters a folder or opens a book straight in KOReader (installed as the plugin
//! with id `koreader`), Back goes up. Menu opens a small menu: the sort order, and
//! KOReader's own library. Each folder keeps its selected row while browsing, and the
//! place is kept across a hand-off (`books_place`); the sort order (`books_sort`) and the
//! view, a list or a grid of covers (`books_view`), are settings. The `Library` is shared
//! with the Home tab's CONTINUE READING card.
use ink_ui::{draw_header, Canvas, Fonts, Icon, ListRow, ListView, RowStyle, HEADER_HINT, HEADER_TITLE, MARGIN, tr};
use k4_platform::{Key, Rect};
use revive_core::books::{is_blueprint, read_folder, scan_books, sort_books, Book, BooksPlace, Folder, DONE_AT};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, RenderCx, Settings};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::covers::{cell, draw_tile, Covers, Tile, COLUMNS, PER_PAGE};
use crate::editor::{draw_message, page_rows};
use crate::menu::{action, Menu, MenuEvent};

pub const KOREADER_ID: &str = "koreader";
pub const NOT_INSTALLED: &str = "KOReader is not installed";
pub const OPEN_LIBRARY: &str = "Open KOReader library";
pub const EMPTY_FOLDER: &str = "No books here";
pub const RECENT: &str = "Recent";
/// A folder whose name the fonts cannot draw (Arabic).
pub const UNTITLED_FOLDER: &str = "Untitled folder";
pub const SORT_BY: &str = "Sort by";
pub const VIEW: &str = "View";
/// Shown at the top level only; in folders the path gets the whole header.
pub use crate::menu::HINT;
const SEPARATOR: &str = " › ";
/// The Home tab looks for new books at most this often; focusing the Books tab looks at once.
pub const RESCAN_EVERY: Duration = Duration::from_secs(60);

/// The books and the KOReader that opens them.
pub struct Library {
    root: PathBuf,
    koreader: Option<AppManifest>,
    /// Titles these cannot draw (Arabic) are shown by their file names.
    fonts: Rc<Fonts>,
    /// Every book under `root`, for Recent and CONTINUE READING.
    books: Vec<Book>,
    scanned: Option<Instant>,
}

/// One library for the whole home screen (single-threaded).
pub type SharedLibrary = Rc<RefCell<Library>>;

impl Library {
    pub fn new(root: PathBuf, koreader: Option<AppManifest>, fonts: Rc<Fonts>) -> Self {
        Library { root, koreader, fonts, books: Vec::new(), scanned: None }
    }

    pub fn shared(self) -> SharedLibrary {
        Rc::new(RefCell::new(self))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Scans every book if they never were, or not for `RESCAN_EVERY`.
    pub fn refresh(&mut self) {
        if self.scanned.is_some_and(|t| t.elapsed() < RESCAN_EVERY) {
            return;
        }
        self.books = scan_books(&self.root, |t| self.drawable(t));
        self.scanned = Some(Instant::now());
    }

    /// Makes the next `refresh` scan.
    pub fn expire(&mut self) {
        self.scanned = None;
    }

    /// The book to continue: the most recently read one that is not finished.
    pub fn current(&self) -> Option<&Book> {
        self.books.iter().find(|b| b.last_opened.is_some() && b.percent.is_some_and(|p| p < DONE_AT))
    }

    /// The books with progress, most recently read first.
    pub fn recent(&self) -> Vec<Book> {
        self.books.iter().filter(|b| b.percent.is_some()).cloned().collect()
    }

    fn drawable(&self, text: &str) -> bool {
        text.chars().all(|c| self.fonts.has_glyph(c))
    }

    /// The folder `rel` inside the documents folder, read now.
    pub fn folder(&self, rel: &Path) -> Folder {
        read_folder(&self.root.join(rel), |t| self.drawable(t))
    }

    /// A folder's name as shown: `Untitled folder` if the fonts cannot draw it.
    pub fn folder_label(&self, name: &str) -> String {
        if self.drawable(name) { name.into() } else { tr(UNTITLED_FOLDER).into() }
    }

    /// The folder KOReader is installed in.
    pub fn koreader_dir(&self) -> Option<PathBuf> {
        Some(self.koreader.as_ref()?.exec.parent()?.to_path_buf())
    }

    /// KOReader opening `book`, or its own library for `None`; `None` without KOReader.
    /// Blueprints are opened by Revive.
    pub fn open(&self, book: Option<&Path>) -> Option<AppAction> {
        if let Some(b) = book.filter(|b| is_blueprint(b)) {
            return Some(AppAction::Blueprint(b.into()));
        }
        let m = self.koreader.as_ref()?;
        let mut args = m.args.clone();
        args.extend(book.map(|p| p.to_string_lossy().into_owned()));
        Some(AppAction::Handoff(Handoff::LaunchExternal { program: m.exec.to_string_lossy().into_owned(), args, handles_power: m.handles_power }))
    }
}

/// `parts` joined with ` › `, or with leading parts left out (`… › c › d`) until it `fits`;
/// the last part alone is kept even if it does not (drawing cuts it with `…`).
pub fn fit_path(parts: &[&str], fits: impl Fn(&str) -> bool) -> String {
    let full = parts.join(SEPARATOR);
    if parts.len() < 2 || fits(&full) {
        return full;
    }
    let cut = |i: usize| format!("…{SEPARATOR}{}", parts[i..].join(SEPARATOR));
    (1..parts.len()).map(cut).find(|s| fits(s)).unwrap_or_else(|| cut(parts.len() - 1))
}

/// What the Books tab shows: the Recent list or a folder (relative to the documents
/// folder; empty: the top level).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Recent,
    Folder(PathBuf),
}

/// The top level of the documents folder.
fn top() -> Place {
    Place::Folder(PathBuf::new())
}

enum Entry {
    /// The Recent list, with how many books it holds.
    Recent(usize),
    /// `label` is the name as shown.
    Folder { rel: PathBuf, label: String, items: usize },
    Book(Book),
}

pub struct BooksApp {
    library: SharedLibrary,
    place: Place,
    entries: Vec<Entry>,
    /// `entries` lists `place` (false after a restore, until the next render or focus).
    loaded: bool,
    list: ListView,
    /// The selected entry of each place visited, relative to the documents folder.
    remembered: HashMap<Place, PathBuf>,
    /// The shell's settings, for the sort order and the view, and to change them.
    settings: Settings,
    covers: Covers,
    menu: Option<Menu>,
    /// Rows per page at the last render.
    page: usize,
    focused: bool,
    message: Option<String>,
}

impl BooksApp {
    /// `covers` is the folder of the covers cache.
    pub fn new(library: SharedLibrary, settings: &Settings, covers: PathBuf) -> Self {
        let koreader = library.borrow().koreader_dir();
        BooksApp {
            library,
            place: top(),
            entries: Vec::new(),
            loaded: false,
            list: ListView::default(),
            remembered: HashMap::new(),
            settings: settings.clone(),
            covers: Covers::new(covers, koreader),
            menu: None,
            page: 1,
            focused: false,
            message: None,
        }
    }

    /// The path shown in the header, whole: `Books › Want to Read`.
    pub fn header(&self) -> String {
        self.path_parts().join(SEPARATOR)
    }

    fn path_parts(&self) -> Vec<String> {
        let mut parts = vec![tr("Books").to_string()];
        match &self.place {
            Place::Recent => parts.push(tr(RECENT).into()),
            Place::Folder(rel) => {
                let library = self.library.borrow();
                parts.extend(rel.components().map(|c| library.folder_label(&c.as_os_str().to_string_lossy())));
            }
        }
        parts
    }

    /// The rows as drawn (a note when the place is empty).
    pub fn rows(&self) -> Vec<ListRow> {
        if self.entries.is_empty() {
            return vec![ListRow { text: tr(EMPTY_FOLDER).into(), muted: true, style: RowStyle::Note, ..Default::default() }];
        }
        let row = |icon, text: &str, detail: String| ListRow { icon, text: text.into(), detail: Some(detail), ..Default::default() };
        self.entries
            .iter()
            .map(|e| match e {
                Entry::Recent(n) => row(Some(Icon::Clock), tr(RECENT), n.to_string()),
                Entry::Folder { label, items, .. } => row(Some(Icon::Folder), label, items.to_string()),
                Entry::Book(b) => row(None, &b.label(), b.progress()),
            })
            .collect()
    }

    pub fn selected(&self) -> usize {
        self.list.selected
    }

    /// The line under the header (KOReader missing).
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    fn menu_rows(&self) -> Vec<ListRow> {
        let sort = if self.settings.books_by_title { tr("Title") } else { tr(RECENT) };
        let view = if self.settings.books_covers { tr("Covers") } else { tr("List") };
        vec![
            ListRow { text: tr(VIEW).into(), detail: Some(view.into()), ..Default::default() },
            ListRow { text: tr(SORT_BY).into(), detail: Some(sort.into()), ..Default::default() },
            action(OPEN_LIBRARY),
        ]
    }

    /// The entry's path inside the documents folder; `None` for the Recent row.
    fn entry_key(&self, e: &Entry) -> Option<PathBuf> {
        match e {
            Entry::Recent(_) => None,
            Entry::Folder { rel, .. } => Some(rel.clone()),
            Entry::Book(b) => b.path.strip_prefix(self.library.borrow().root()).ok().map(Path::to_path_buf),
        }
    }

    /// Keeps the selected row of the place shown for when it is shown again.
    fn remember(&mut self) {
        let Some(e) = self.entries.get(self.list.selected) else { return };
        match self.entry_key(e) {
            Some(key) => self.remembered.insert(self.place.clone(), key),
            None => self.remembered.remove(&self.place),
        };
    }

    /// Lists the place shown (a folder is read now; Recent comes from the last scan) and
    /// puts the cursor on its remembered row.
    fn load(&mut self) {
        let library = self.library.borrow();
        let mut entries = Vec::new();
        match &self.place {
            Place::Recent => entries.extend(library.recent().into_iter().map(Entry::Book)),
            Place::Folder(rel) => {
                let recent = library.recent().len();
                if rel.as_os_str().is_empty() && recent > 0 {
                    entries.push(Entry::Recent(recent));
                }
                let mut folder = library.folder(rel);
                sort_books(&mut folder.books, self.settings.books_by_title);
                let folders = folder.folders.into_iter().map(|(name, items)| Entry::Folder { rel: rel.join(&name), label: library.folder_label(&name), items });
                entries.extend(folders);
                entries.extend(folder.books.into_iter().map(Entry::Book));
            }
        }
        drop(library);
        self.entries = entries;
        self.loaded = true;
        let want = self.remembered.get(&self.place).cloned();
        let at = want.and_then(|w| self.entries.iter().position(|e| self.entry_key(e).as_ref() == Some(&w)));
        self.list = ListView { selected: at.unwrap_or(0), top: 0 };
    }

    fn go(&mut self, to: Place) -> AppAction {
        self.remember();
        self.place = to;
        self.load();
        AppAction::Redraw
    }

    /// One level up; `None` at the top level (Back is then the layout's).
    fn up(&mut self) -> AppAction {
        match &self.place {
            Place::Recent => self.go(top()),
            Place::Folder(rel) if rel.as_os_str().is_empty() => AppAction::None,
            Place::Folder(rel) => {
                let parent = rel.parent().map(Path::to_path_buf).unwrap_or_default();
                self.go(Place::Folder(parent))
            }
        }
    }

    fn open(&mut self, book: Option<PathBuf>) -> AppAction {
        let opened = self.library.borrow().open(book.as_deref());
        match opened {
            Some(a) => a,
            None => {
                self.message = Some(tr(NOT_INSTALLED).into());
                AppAction::Redraw
            }
        }
    }

    fn menu_key(&mut self, mut menu: Menu, key: Key) -> AppAction {
        let event = menu.on_key(key, self.menu_rows().len());
        self.menu = Some(menu);
        match event {
            MenuEvent::Moved => AppAction::RedrawQuiet,
            MenuEvent::None => AppAction::None,
            // The shell saves them and hands them back through `settings_changed`.
            MenuEvent::Chosen(0) => AppAction::SettingsChanged(Settings { books_covers: !self.settings.books_covers, ..self.settings.clone() }),
            MenuEvent::Chosen(1) => AppAction::SettingsChanged(Settings { books_by_title: !self.settings.books_by_title, ..self.settings.clone() }),
            MenuEvent::Chosen(_) => {
                self.menu = None;
                self.open(None)
            }
            MenuEvent::Closed => {
                self.menu = None;
                AppAction::Redraw
            }
        }
    }

    fn key(&mut self, key: Key) -> AppAction {
        if let Some(menu) = self.menu {
            return self.menu_key(menu, key);
        }
        let len = self.entries.len().max(1);
        let before = self.list.selected.min(len - 1);
        self.list.selected = before;
        // The grid wraps rows with Left/Right.
        let to = match (self.settings.books_covers, key) {
            (true, Key::Left) => before.checked_sub(1),
            (true, Key::Right) => Some(before + 1).filter(|&i| i < len),
            (true, Key::Up) => before.checked_sub(COLUMNS),
            (true, Key::Down) => (before / COLUMNS < (len - 1) / COLUMNS).then(|| (before + COLUMNS).min(len - 1)),
            (false, Key::Up) => before.checked_sub(1),
            (false, Key::Down) => Some(before + 1).filter(|&i| i < len),
            (_, Key::LeftNext | Key::RightNext) => Some((before + self.page).min(len - 1)),
            (_, Key::LeftPrev | Key::RightPrev) => Some(before.saturating_sub(self.page)),
            (_, Key::Back) => return self.up(),
            (_, Key::Menu) => {
                self.menu = Some(Menu::default());
                return AppAction::Redraw;
            }
            (_, Key::Select) => {
                return match self.entries.get(before) {
                    Some(Entry::Recent(_)) => self.go(Place::Recent),
                    Some(Entry::Folder { rel, .. }) => {
                        let to = Place::Folder(rel.clone());
                        self.go(to)
                    }
                    Some(Entry::Book(b)) => {
                        let path = b.path.clone();
                        self.open(Some(path))
                    }
                    None => AppAction::None,
                }
            }
            // Left and Right in the list do nothing; the rest are the layout's.
            _ => return AppAction::None,
        };
        match to {
            Some(i) if i != before => {
                self.list.selected = i;
                AppAction::RedrawQuiet
            }
            _ => AppAction::None,
        }
    }

    /// The page of tiles holding the selected entry.
    fn draw_grid(&mut self, c: &mut Canvas, f: &Fonts, body: Rect, dark: u8) {
        c.fill_rect(body, 255);
        let start = self.list.selected / PER_PAGE * PER_PAGE;
        let selected = (self.focused && self.menu.is_none()).then_some(self.list.selected);
        self.covers.new_page();
        for (n, e) in self.entries.iter().enumerate().skip(start).take(PER_PAGE) {
            let tile = match e {
                Entry::Recent(k) => Tile::Recent(*k),
                Entry::Folder { label, items, .. } => Tile::Folder { label, items: *items },
                Entry::Book(b) => Tile::Book(b, self.covers.get(b)),
            };
            draw_tile(c, f, cell(body, n), &tile, selected == Some(n), dark);
        }
    }
}

impl App for BooksApp {
    fn id(&self) -> &str {
        "books"
    }

    fn title(&self) -> &str {
        tr("Books")
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        if !self.loaded {
            self.library.borrow_mut().refresh();
            self.load();
        }
        let dark = cx.settings.text_darkness;
        let top = self.place == top();
        let parts = self.path_parts();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let page = if self.settings.books_covers { PER_PAGE } else { page_rows(area) };
        // In folders the path gets the room of the hint.
        let hint = self.list.page_hint(self.entries.len(), page, if top { tr(HINT) } else { "" });
        let hint_w = cx.fonts.measure(&HEADER_HINT, &hint);
        let title = fit_path(&parts, |t| cx.fonts.measure(&HEADER_TITLE, t) <= area.w - 2 * MARGIN - hint_w - 12);
        let body = draw_header(cx.canvas, cx.fonts, area, &title, &hint, dark);
        if self.settings.books_covers && !self.entries.is_empty() {
            self.page = PER_PAGE;
            self.draw_grid(cx.canvas, cx.fonts, body, dark);
            // Over the top of the grid until the next key.
            draw_message(cx.canvas, cx.fonts, body, self.message.as_deref(), dark);
        } else {
            let body = draw_message(cx.canvas, cx.fonts, body, self.message.as_deref(), dark);
            self.page = ListView::visible(body);
            let rows = self.rows();
            self.list.draw(cx.canvas, cx.fonts, body, &rows, self.focused && self.menu.is_none(), dark);
        }
        if let Some(menu) = &self.menu {
            menu.draw(cx.canvas, cx.fonts, body, &self.menu_rows(), dark);
        }
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        let Gesture::Tap(key) = g else { return AppAction::None };
        let had_message = self.message.take().is_some();
        // Keys the layout acts on keep `None`; its own redraw clears the message.
        let layout_key = matches!(key, Key::Back | Key::Up);
        match self.key(key) {
            AppAction::None if had_message && !layout_key => AppAction::Redraw,
            a => a,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    /// Focus entering scans the books again (for Recent) and reads the folder again;
    /// leaving closes the menu and drops the message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if focused {
            self.remember();
            let mut library = self.library.borrow_mut();
            library.expire();
            library.refresh();
            drop(library);
            self.load();
        } else {
            self.menu = None;
            self.message = None;
        }
    }

    fn show_message(&mut self, text: String) {
        self.message = Some(text);
    }

    /// Covers are built only while the grid is shown.
    fn tick(&mut self, idle: bool) -> bool {
        let shown = self.settings.books_covers;
        self.covers.tick(idle && shown) && shown
    }

    fn busy(&self) -> bool {
        self.settings.books_covers && self.covers.busy()
    }

    fn books_place(&self) -> Option<BooksPlace> {
        let (recent, folder) = match &self.place {
            Place::Recent => (true, String::new()),
            Place::Folder(rel) => (false, rel.to_string_lossy().into_owned()),
        };
        let selected = match self.entries.get(self.list.selected) {
            Some(e) => self.entry_key(e),
            None => self.remembered.get(&self.place).cloned(),
        };
        let selected = selected.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Some(BooksPlace { recent, folder, selected })
    }

    /// A new sort order is listed at once, the cursor staying on its entry.
    fn settings_changed(&mut self, settings: &Settings) {
        let resort = settings.books_by_title != self.settings.books_by_title;
        self.settings = settings.clone();
        if resort && self.loaded {
            self.remember();
            self.load();
        }
    }

    /// A folder that is gone, or not inside the documents folder (also through a link),
    /// gives the top level.
    fn restore_books_place(&mut self, p: &BooksPlace) {
        let folder = PathBuf::from(&p.folder);
        let plain = folder.components().all(|c| matches!(c, Component::Normal(_)));
        let root = self.library.borrow().root().to_path_buf();
        let inside = match (root.join(&folder).canonicalize(), root.canonicalize()) {
            (Ok(f), Ok(r)) => f.starts_with(r) && f.is_dir(),
            _ => false,
        };
        let exists = plain && inside;
        self.place = match (p.recent, exists) {
            (true, _) => Place::Recent,
            (false, true) => Place::Folder(folder),
            (false, false) => top(),
        };
        if let Place::Folder(f) = &self.place {
            // Each folder above remembers the one below it, so Back comes out on it.
            for (child, parent) in f.ancestors().zip(f.ancestors().skip(1)) {
                self.remembered.insert(Place::Folder(parent.to_path_buf()), child.to_path_buf());
            }
        }
        if !p.selected.is_empty() {
            self.remembered.insert(self.place.clone(), PathBuf::from(&p.selected));
        }
        self.entries.clear();
        self.loaded = false;
    }
}
