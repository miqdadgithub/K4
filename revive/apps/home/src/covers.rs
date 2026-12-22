//! The Books tab's cover view: the covers cache (built by a low-priority worker thread,
//! one cover at a time and only while the owner is idle) and the tiles of the grid.
use ink_ui::{draw_icon, Canvas, Fonts, Icon, TextStyle, Weight, fill, tr};
use k4_platform::{GrayFrame, Rect};
use revive_core::books::{is_blueprint, Book};
use revive_core::covers::{build_cover, build_pdf_cover, cached_cover, Cached, COVER_H, COVER_W};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use crate::blueprint::sheet::NIGHT;

/// Three columns and three rows of tiles fill the Books tab under its header.
pub const COLUMNS: usize = 3;
pub const PER_PAGE: usize = 9;
pub const CELL_W: i32 = 200;
pub const CELL_H: i32 = 206;
/// The cover in its cell; the title line goes under it.
const COVER_X: i32 = (CELL_W - COVER_W as i32) / 2;
const COVER_Y: i32 = 6;
const LABEL_Y: i32 = COVER_Y + COVER_H as i32 + 4;
const FRAME: i32 = 4;
/// Covers kept in memory at most (a few pages); more empties the memory.
const KEEP: usize = 90;

/// The covers of the books shown, from the cache or built in the background.
pub struct Covers {
    dir: PathBuf,
    /// KOReader's folder; it draws the PDFs' covers.
    koreader: Option<PathBuf>,
    /// Covers looked up: `None` means a made-up one is drawn.
    known: HashMap<PathBuf, Option<Rc<GrayFrame>>>,
    /// Books on the page shown whose covers are not built yet.
    wanted: Vec<PathBuf>,
    /// The book the worker is building.
    building: Option<PathBuf>,
    worker: Option<(Sender<PathBuf>, Receiver<PathBuf>)>,
}

impl Covers {
    pub fn new(dir: PathBuf, koreader: Option<PathBuf>) -> Self {
        Covers { dir, koreader, known: HashMap::new(), wanted: Vec::new(), building: None, worker: None }
    }

    /// Forgets the books wanted on the last page drawn (call before drawing a page).
    pub fn new_page(&mut self) {
        self.wanted.clear();
    }

    /// The cover to draw for `book` (`None`: a made-up one). An EPUB or PDF without a cached
    /// cover is wanted, so the worker builds it.
    pub fn get(&mut self, book: &Book) -> Option<Rc<GrayFrame>> {
        if let Some(c) = self.known.get(&book.path) {
            return c.clone();
        }
        if self.known.len() >= KEEP {
            self.known.clear();
        }
        let cover = if book.ext.eq_ignore_ascii_case("epub") || (is_pdf(&book.path) && self.koreader.is_some()) {
            match cached_cover(&self.dir, &book.path) {
                Cached::Cover(f) => Some(Rc::new(f)),
                Cached::NoCover => None,
                Cached::Missing => {
                    if self.building.as_ref() != Some(&book.path) && !self.wanted.contains(&book.path) {
                        self.wanted.push(book.path.clone());
                    }
                    return None;
                }
            }
        } else {
            None
        };
        self.known.insert(book.path.clone(), cover.clone());
        cover
    }

    /// Work is waiting or being done.
    pub fn busy(&self) -> bool {
        self.building.is_some() || !self.wanted.is_empty()
    }

    /// Takes a finished cover from the worker (true: draw again), and while the owner is
    /// `idle` gives it the next wanted one.
    pub fn tick(&mut self, idle: bool) -> bool {
        let mut changed = false;
        if let Some((_, done)) = &self.worker {
            match done.try_recv() {
                Ok(book) => {
                    // Still missing when the cache cannot be written: a made-up cover
                    // for this session, never built again.
                    let cover = match cached_cover(&self.dir, &book) {
                        Cached::Cover(f) => Some(Rc::new(f)),
                        Cached::NoCover | Cached::Missing => None,
                    };
                    self.known.insert(book, cover);
                    self.building = None;
                    changed = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.give_up(),
            }
        }
        if idle && self.building.is_none() && !self.wanted.is_empty() {
            let book = self.wanted.remove(0);
            let sent = self.worker.get_or_insert_with(|| spawn(self.dir.clone(), self.koreader.clone())).0.send(book.clone());
            match sent {
                Ok(()) => self.building = Some(book),
                Err(_) => self.give_up(),
            }
        }
        changed
    }

    /// The worker is gone: made-up covers from now on.
    fn give_up(&mut self) {
        eprintln!("home: the covers worker stopped; showing made-up covers");
        for book in self.building.take().into_iter().chain(self.wanted.drain(..)) {
            self.known.insert(book, None);
        }
        self.worker = None;
    }
}

fn is_pdf(book: &Path) -> bool {
    book.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// A thread that builds the covers it is sent, at the lowest priority so key presses
/// always come first, and sends each book back when its cache file is written.
fn spawn(dir: PathBuf, koreader: Option<PathBuf>) -> (Sender<PathBuf>, Receiver<PathBuf>) {
    let (jobs, inbox) = mpsc::channel::<PathBuf>();
    let (outbox, done) = mpsc::channel();
    let started = std::thread::Builder::new().name("covers".into()).spawn(move || {
        // On Linux the nice value of `PRIO_PROCESS, 0` is this thread's only (and that of
        // the KOReader it starts).
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        }
        for book in inbox {
            match &koreader {
                Some(k) if is_pdf(&book) => build_pdf_cover(&dir, &book, k),
                _ => build_cover(&dir, &book),
            };
            if outbox.send(book).is_err() {
                break;
            }
        }
    });
    if let Err(e) = started {
        eprintln!("home: cannot start the covers worker: {e}");
    }
    (jobs, done)
}

/// What a grid tile shows.
pub enum Tile<'a> {
    Book(&'a Book, Option<Rc<GrayFrame>>),
    Folder { label: &'a str, items: usize },
    Recent(usize),
}

/// One tile in `cell`: the cover (or a made-up one) with its title under it; selected, a
/// thick black frame and the title in white on black.
pub fn draw_tile(c: &mut Canvas, f: &Fonts, cell: Rect, tile: &Tile, selected: bool, dark: u8) {
    let r = Rect { x: cell.x + COVER_X, y: cell.y + COVER_Y, w: COVER_W as i32, h: COVER_H as i32 };
    let label = match tile {
        Tile::Book(book, cover) => {
            draw_cover(c, f, (r.x, r.y), book, cover.as_deref(), dark);
            // How far it is read, as a bar along the bottom of the cover.
            if let Some(p) = book.percent {
                let bar = Rect { x: r.x + 8, y: r.y + r.h - 16, w: r.w - 16, h: 8 };
                c.fill_rect(bar, 255);
                c.stroke_rect(bar, 1, 0);
                c.fill_rect(Rect { w: ((bar.w as f32 * p.min(1.0)).round() as i32).max(1), ..bar }, 0);
            }
            book.title.as_str()
        }
        Tile::Folder { label, items } => {
            icon_tile(c, f, r, Icon::Folder, *items, dark);
            label
        }
        Tile::Recent(n) => {
            icon_tile(c, f, r, Icon::Clock, *n, dark);
            "Recent"
        }
    };
    let band = Rect { x: r.x - FRAME, y: cell.y + LABEL_Y, w: r.w + 2 * FRAME, h: CELL_H - LABEL_Y };
    let ink = if selected {
        c.stroke_rect(Rect { x: r.x - FRAME, y: r.y - FRAME, w: r.w + 2 * FRAME, h: r.h + 2 * FRAME }, FRAME, 0);
        c.fill_rect(band, 0);
        255
    } else {
        0
    };
    let style = TextStyle { weight: Weight::Regular, size: 16.0, grey: ink };
    let w = f.measure(&style, label).min(band.w - 8);
    f.draw_fit(c, &style, band.x + (band.w - w) / 2, band.y + 15, band.w - 8, label, dark);
    c.mark_dirty(cell);
}

/// The cover of `book`, or a made-up one, with its top left corner at `at`.
pub fn draw_cover(c: &mut Canvas, f: &Fonts, at: (i32, i32), book: &Book, cover: Option<&GrayFrame>, dark: u8) {
    let r = Rect { x: at.0, y: at.1, w: COVER_W as i32, h: COVER_H as i32 };
    match cover {
        Some(cover) => {
            c.blit(cover, r.x, r.y);
            c.stroke_rect(r, 1, 0);
        }
        None => made_up_cover(c, f, r, book, dark),
    }
}

/// `lines` centred across `at`, the first on baseline `at.y`, `gap` apart; returns the
/// baseline after the last.
fn centred(c: &mut Canvas, f: &Fonts, at: Rect, gap: i32, style: &TextStyle, lines: &[String], dark: u8) -> i32 {
    let (r, mut y) = (at, at.y);
    for line in lines {
        let w = f.measure(style, line).min(r.w);
        f.draw_fit(c, style, r.x + (r.w - w) / 2, y, r.w, line, dark);
        y += gap;
    }
    y
}

/// A made-up cover: a double border, the format at the top, the title (up to 3 lines), a
/// short rule and the author. "Author - Title" file names are split.
fn made_up_cover(c: &mut Canvas, f: &Fonts, r: Rect, book: &Book, dark: u8) {
    if is_blueprint(&book.path) {
        return blueprint_cover(c, f, r, &book.title, dark);
    }
    c.fill_rect(r, 255);
    c.stroke_rect(r, 2, 0);
    c.stroke_rect(Rect { x: r.x + 6, y: r.y + 6, w: r.w - 12, h: r.h - 12 }, 1, 102);
    let text = Rect { x: r.x + 14, w: r.w - 28, ..r };
    let format = TextStyle { weight: Weight::Bold, size: 12.0, grey: 68 };
    centred(c, f, Rect { y: r.y + 26, ..text }, 0, &format, &[book.ext.to_uppercase()], dark);
    let (title, author) = match (&book.author, book.title.split_once(" - ")) {
        (None, Some((a, t))) => (t, Some(a)),
        (a, _) => (book.title.as_str(), a.as_deref()),
    };
    let ts = TextStyle { weight: Weight::Bold, size: 17.0, grey: 0 };
    let s = TextStyle { weight: Weight::Regular, size: 13.0, grey: 34 };
    let title = f.wrap(&ts, title, text.w, 3);
    let author = author.map(|a| f.wrap(&s, a, text.w, 2)).unwrap_or_default();
    // Title, rule and author as one block, centred under the format.
    let block = title.len() as i32 * 22 + if author.is_empty() { 0 } else { 14 + author.len() as i32 * 17 };
    let top = r.y + 36 + (r.h - 36 - 20 - block) / 2 + 17;
    let after = centred(c, f, Rect { y: top, ..text }, 22, &ts, &title, dark);
    if !author.is_empty() {
        c.fill_rect(Rect { x: r.x + r.w / 2 - 14, y: after - 11, w: 28, h: 2 }, 0);
        centred(c, f, Rect { y: after + 10, ..text }, 17, &s, &author, dark);
    }
}

/// A small drawing sheet: white lines on black, the title in its title block.
fn blueprint_cover(c: &mut Canvas, f: &Fonts, r: Rect, title: &str, dark: u8) {
    c.fill_rect(r, NIGHT.paper);
    for i in 1..11 {
        c.fill_rect(Rect { x: r.x + i * 12, w: 1, ..r }, NIGHT.grid);
        c.fill_rect(Rect { y: r.y + i * 16, h: 1, ..r }, NIGHT.grid);
    }
    let frame = Rect { x: r.x + 6, y: r.y + 6, w: r.w - 12, h: r.h - 12 };
    c.stroke_rect(frame, 1, NIGHT.ink);
    let style = TextStyle { weight: Weight::Bold, size: 16.0, grey: NIGHT.ink };
    let lines = f.wrap(&style, title, frame.w - 14, 4);
    let h = lines.len() as i32 * 20 + 12;
    // Above the bar that shows how far it is.
    let block = Rect { y: frame.y + frame.h - h - 16, h, ..frame };
    c.fill_rect(block, NIGHT.paper);
    c.stroke_rect(block, 1, NIGHT.ink);
    // A box in two views, as such a sheet would show it.
    let (x, y) = (frame.x + 18, frame.y + (frame.h - h) / 2 - 24);
    c.stroke_rect(Rect { x, y, w: 46, h: 32 }, 2, NIGHT.ink);
    c.stroke_rect(Rect { x: x + 62, y, w: 22, h: 32 }, 2, NIGHT.ink);
    c.fill_rect(Rect { x: x - 6, y: y + 16, w: 96, h: 1 }, NIGHT.soft);
    centred(c, f, Rect { x: block.x + 7, y: block.y + 21, w: block.w - 14, h }, 20, &style, &lines, dark);
}

/// A folder or Recent tile: a rounded frame, a big icon and how many it holds (the name
/// is the caption under the tile).
fn icon_tile(c: &mut Canvas, f: &Fonts, r: Rect, icon: Icon, count: usize, dark: u8) {
    c.rounded_rect(r, 10, Some(255), Some((2, 0)));
    draw_icon(c, icon, Rect { x: r.x + r.w / 2 - 40, y: r.y + 34, w: 80, h: 80 }, 0);
    let text = Rect { x: r.x + 10, w: r.w - 20, ..r };
    let cs = TextStyle { weight: Weight::Regular, size: 16.0, grey: 34 };
    let n = if count == 1 { tr("1 item").to_string() } else { fill("{1} items", &[&count]) };
    centred(c, f, Rect { y: r.y + 146, ..text }, 0, &cs, &[n], dark);
}

/// The cell of entry `n` on its page, inside `body`.
pub fn cell(body: Rect, n: usize) -> Rect {
    let i = n % PER_PAGE;
    Rect { x: body.x + (i % COLUMNS) as i32 * CELL_W, y: body.y + (i / COLUMNS) as i32 * CELL_H, w: CELL_W, h: CELL_H }
}
