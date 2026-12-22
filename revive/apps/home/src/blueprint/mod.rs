//! A Markdown file shown as a technical drawing: a full-screen sheet with a frame, a faint
//! grid and a title block (project, drawing, what is done, sheet number).
//!
//! The page buttons turn sheets. Up/Down go through the boxes to tick on a sheet, then to
//! the next sheet; Select ticks, saved in the file at once. Left/Right go to the heading
//! before or after. Menu: contents, text size, style. Back closes the file, and the next
//! time it opens on the same sheet. CSS and HTML in the file are run: the sheets show their
//! result, or their code if chosen in the menu.
use ink_ui::{draw_header, fill, tr, Canvas, Fonts, ListRow, ListView, TextStyle, Weight, SCREEN_H, SCREEN_W};
use k4_platform::{GrayFrame, Key, Rect};
use revive_cal::save_file;
use revive_core::books::{read_place, save_place, Place};
use revive_core::covers::picture;
use revive_core::{AppAction, Settings};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::menu::{action, Menu, MenuEvent};
use sheet::{draw_line, lay_out, Look, Part, Sheets, NIGHT, PAPER};

mod css;
mod dom;
pub mod sheet;

/// Larger files would be slow and need much memory.
const MAX_FILE: u64 = 2 << 20;
/// Text sizes to choose from, with their names.
pub const SIZES: [(u8, &str); 3] = [(19, "Small"), (22, "Normal"), (27, "Large")];

pub(crate) const SCREEN: Rect = Rect { x: 0, y: 0, w: SCREEN_W, h: SCREEN_H };
/// The two lines of the frame; the zone letters stand between them.
pub(crate) const OUTER: Rect = Rect { x: 4, y: 4, w: SCREEN_W - 8, h: SCREEN_H - 8 };
pub(crate) const INNER: Rect = Rect { x: 20, y: 20, w: SCREEN_W - 40, h: SCREEN_H - 40 };
pub(crate) const BLOCK_H: i32 = 46;
/// Where the text goes: inside the frame, above the title block.
const TEXT: Rect = Rect { x: INNER.x + 18, y: INNER.y + 16, w: INNER.w - 36, h: INNER.h - BLOCK_H - 16 - 8 };
const GRID: i32 = 28;

enum Over {
    Menu(Menu),
    Contents(ListView),
}

pub struct Blueprint {
    path: PathBuf,
    /// The folder it is in, and its own name.
    project: String,
    name: String,
    text: String,
    /// Bytes in front of `text` in the file (a mark some editors write).
    skipped: usize,
    sheets: Sheets,
    sheet: usize,
    /// HTML and CSS are shown as their result, not as code.
    run: bool,
    /// The box the cursor is on, counted on this sheet.
    cursor: usize,
    over: Option<Over>,
    message: Option<String>,
    settings: Settings,
    /// The place in the file as last saved.
    saved: Option<Place>,
    /// The pictures of the sheet shown.
    pictures: Vec<(PathBuf, Option<GrayFrame>)>,
}

fn read(path: &Path) -> io::Result<(String, usize)> {
    if fs::metadata(path)?.len() > MAX_FILE {
        return Err(io::Error::other(tr("the file is too big")));
    }
    let bytes = fs::read(path)?;
    let skipped = if bytes.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
    Ok((String::from_utf8_lossy(&bytes[skipped..]).into_owned(), skipped))
}

/// Where the text of the settings block or the file name says nothing better.
fn file_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ")
}

impl Blueprint {
    pub fn open(path: &Path, fonts: &Fonts, settings: &Settings) -> io::Result<Blueprint> {
        let (text, skipped) = read(path)?;
        let saved = read_place(path);
        let mut b = Blueprint {
            path: path.into(),
            project: path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().replace('_', " "),
            name: file_name(path),
            text,
            skipped,
            sheets: Sheets::default(),
            sheet: 0,
            run: true,
            cursor: 0,
            over: None,
            message: None,
            settings: settings.clone(),
            saved: saved.clone(),
            pictures: Vec::new(),
        };
        b.lay_out(fonts, saved.map_or(0, |p| p.at));
        Ok(b)
    }

    /// Lays the text out again and shows place `at`.
    fn lay_out(&mut self, fonts: &Fonts, at: usize) {
        let size = self.settings.blueprint_text.clamp(14, 40) as f32;
        let folder = self.path.parent().unwrap_or(Path::new(""));
        self.sheets = lay_out(&self.text, folder, fonts, size, (TEXT.w, TEXT.h), self.run);
        self.show(self.sheets.sheet_at(at));
    }

    fn show(&mut self, sheet: usize) {
        self.sheet = sheet.min(self.sheets.starts.len() - 1);
        self.cursor = 0;
        self.pictures.clear();
    }

    /// The first line of the sheet shown, as a place in the file.
    fn at(&self) -> usize {
        self.sheets.lines.get(self.sheets.starts[self.sheet]).map_or(0, |l| l.at)
    }

    pub fn sheet(&self) -> (usize, usize) {
        (self.sheet + 1, self.sheets.starts.len())
    }

    /// Boxes ticked, and all of them.
    pub fn done(&self) -> (usize, usize) {
        self.sheets.ticks().fold((0, 0), |(d, n), (.., done)| (d + done as usize, n + 1))
    }

    /// How far it is: the boxes ticked if there are any, else the sheets read.
    fn place(&self) -> Place {
        let (done, all) = match self.done() {
            (_, 0) => self.sheet(),
            boxes => boxes,
        };
        Place { at: self.at(), percent: done as f32 / all as f32 }
    }

    /// Remembers the place if it changed.
    pub fn save(&mut self) {
        let place = Some(self.place());
        if place != self.saved {
            if let Err(e) = save_place(&self.path, &self.place()) {
                eprintln!("home: cannot save the place in {}: {e}", self.path.display());
            }
            // Not tried again until it changes.
            self.saved = place;
        }
    }

    /// The boxes on the sheet shown: line, place in the file, ticked.
    fn boxes(&self) -> Vec<(usize, usize, bool)> {
        let lines = self.sheets.lines_of(self.sheet);
        self.sheets.ticks().filter(|(l, ..)| lines.contains(l)).collect()
    }

    fn turn(&mut self, on: bool) -> AppAction {
        let to = if on { self.sheet + 1 } else { self.sheet.wrapping_sub(1) };
        if to >= self.sheets.starts.len() {
            return AppAction::None;
        }
        self.show(to);
        AppAction::Redraw
    }

    /// To the sheet of the next heading after this sheet, or of the last one before it.
    fn heading(&mut self, on: bool) -> AppAction {
        let mut of = self.sheets.heads.iter().map(|h| self.sheets.sheet_of(h.line));
        let to = if on { of.find(|&s| s > self.sheet) } else { of.rfind(|&s| s < self.sheet) };
        match to {
            Some(s) => {
                self.show(s);
                AppAction::Redraw
            }
            None => self.turn(on),
        }
    }

    /// Ticks or unticks the box under the cursor, in the file too.
    fn tick(&mut self, fonts: &Fonts) -> AppAction {
        let Some(&(line, at, done)) = self.boxes().get(self.cursor) else { return AppAction::None };
        let (now, skipped) = match read(&self.path) {
            Ok(r) => r,
            Err(e) => {
                self.message = Some(fill("Could not save: {1}", &[&e]));
                return AppAction::Redraw;
            }
        };
        if now != self.text || skipped != self.skipped {
            // Changed by another program: never written over.
            self.message = Some(tr("The file has changed; this is the new one").into());
            (self.text, self.skipped) = (now, skipped);
            let at = self.at();
            self.lay_out(fonts, at);
            return AppAction::Redraw;
        }
        let mut text = self.text.clone();
        text.replace_range(at + 1..at + 2, if done { " " } else { "x" });
        let file = if self.skipped > 0 { format!("\u{feff}{text}") } else { text.clone() };
        match save_file(&self.path, &file) {
            Ok(()) => {
                for part in &mut self.sheets.lines[line].parts {
                    if let Part::Tick { done, at: a, .. } = part {
                        *done ^= *a == at;
                    }
                }
                self.text = text;
            }
            Err(e) => self.message = Some(fill("Could not save: {1}", &[&e])),
        }
        AppAction::Redraw
    }

    fn menu_rows(&self) -> Vec<ListRow> {
        let row = |name: &'static str, value: &'static str| ListRow { text: tr(name).into(), detail: Some(tr(value).into()), ..Default::default() };
        let size = SIZES.iter().find(|(s, _)| *s == self.settings.blueprint_text).map_or("Normal", |s| s.1);
        let mut rows = vec![action("Contents"), row("Text size", size), row("Style", if self.settings.blueprint_night { "Blueprint" } else { "Paper" })];
        if self.sheets.runs {
            rows.push(row("HTML and CSS", if self.run { "Result" } else { "Code" }));
        }
        rows
    }

    fn contents_rows(&self) -> Vec<ListRow> {
        let row = |h: &sheet::Head| ListRow {
            text: format!("{}{}", "  ".repeat(h.level.saturating_sub(1).min(4)), h.title),
            detail: Some((self.sheets.sheet_of(h.line) + 1).to_string()),
            ..Default::default()
        };
        self.sheets.heads.iter().map(row).collect()
    }

    /// Takes the settings it changed itself; the text is laid out again for a new size.
    pub fn settings_changed(&mut self, settings: &Settings, fonts: &Fonts) {
        let relay = settings.blueprint_text != self.settings.blueprint_text;
        self.settings = settings.clone();
        if relay {
            let at = self.at();
            self.lay_out(fonts, at);
        }
    }

    /// `None`: close it.
    pub fn key(&mut self, key: Key, fonts: &Fonts) -> Option<AppAction> {
        let had_message = self.message.take().is_some();
        let done = match self.over.take() {
            Some(Over::Menu(menu)) => self.menu_key(menu, key, fonts),
            Some(Over::Contents(list)) => self.contents_key(list, key),
            None => match key {
                Key::RightNext | Key::LeftNext => self.turn(true),
                Key::RightPrev | Key::LeftPrev => self.turn(false),
                Key::Right => self.heading(true),
                Key::Left => self.heading(false),
                Key::Down if self.cursor + 1 < self.boxes().len() => {
                    self.cursor += 1;
                    AppAction::RedrawQuiet
                }
                Key::Down => self.turn(true),
                Key::Up if self.cursor > 0 => {
                    self.cursor -= 1;
                    AppAction::RedrawQuiet
                }
                Key::Up => {
                    let a = self.turn(false);
                    self.cursor = self.boxes().len().saturating_sub(1);
                    a
                }
                Key::Select => self.tick(fonts),
                Key::Menu => {
                    self.over = Some(Over::Menu(Menu::default()));
                    AppAction::Redraw
                }
                Key::Back | Key::Home => return None,
                _ => AppAction::None,
            },
        };
        Some(if had_message && done == AppAction::None { AppAction::Redraw } else { done })
    }

    fn menu_key(&mut self, mut menu: Menu, key: Key, fonts: &Fonts) -> AppAction {
        let event = menu.on_key(key, self.menu_rows().len());
        let s = &self.settings;
        let answer = match event {
            MenuEvent::Closed => return AppAction::Redraw,
            MenuEvent::Chosen(0) => {
                // On the heading being read.
                let end = self.sheets.lines_of(self.sheet).end;
                let selected = self.sheets.heads.iter().rposition(|h| h.line < end).unwrap_or(0);
                self.over = Some(Over::Contents(ListView { selected, top: 0 }));
                return AppAction::Redraw;
            }
            MenuEvent::Chosen(1) => {
                let next = SIZES.iter().find(|(size, _)| *size > s.blueprint_text).unwrap_or(&SIZES[0]).0;
                AppAction::SettingsChanged(Settings { blueprint_text: next, ..s.clone() })
            }
            MenuEvent::Chosen(3) => {
                self.run = !self.run;
                let at = self.at();
                self.lay_out(fonts, at);
                AppAction::Redraw
            }
            MenuEvent::Chosen(_) => AppAction::SettingsChanged(Settings { blueprint_night: !s.blueprint_night, ..s.clone() }),
            MenuEvent::Moved => AppAction::RedrawQuiet,
            MenuEvent::None => AppAction::None,
        };
        self.over = Some(Over::Menu(menu));
        answer
    }

    fn contents_key(&mut self, mut list: ListView, key: Key) -> AppAction {
        let (len, before) = (self.sheets.heads.len(), list.selected);
        match key {
            Key::Back | Key::Menu => return AppAction::Redraw,
            Key::Select => {
                if let Some(h) = self.sheets.heads.get(list.selected) {
                    self.show(self.sheets.sheet_of(h.line));
                }
                return AppAction::Redraw;
            }
            Key::Up => list.move_by(-1, len),
            Key::Down => list.move_by(1, len),
            Key::LeftNext | Key::RightNext => list.page(1, len, ListView::visible(SCREEN) - 1),
            Key::LeftPrev | Key::RightPrev => list.page(-1, len, ListView::visible(SCREEN) - 1),
            _ => {}
        }
        self.over = Some(Over::Contents(list));
        if list.selected == before { AppAction::None } else { AppAction::RedrawQuiet }
    }

    pub fn render(&mut self, c: &mut Canvas, f: &Fonts) {
        let dark = self.settings.text_darkness;
        if let Some(Over::Contents(mut list)) = self.over {
            c.fill_rect(SCREEN, 255);
            let rows = self.contents_rows();
            let body = draw_header(c, f, SCREEN, tr("Contents"), &self.name, dark);
            list.draw(c, f, body, &rows, true, dark);
            self.over = Some(Over::Contents(list));
            return;
        }
        let mirrored = std::mem::replace(&mut c.mirrored, false);
        let look = if self.settings.blueprint_night { NIGHT } else { PAPER };
        draw_frame(c, f, &look, dark);
        draw_block(c, f, &look, self.block(), dark);
        let chosen = self.boxes().get(self.cursor).map(|b| b.1);
        let mut y = TEXT.y;
        for i in self.sheets.lines_of(self.sheet) {
            let line = &self.sheets.lines[i];
            draw_line(c, f, line, (TEXT.x, y), &look, chosen, dark);
            for part in &line.parts {
                if let Part::Picture(r, file) = part {
                    if !self.pictures.iter().any(|(p, _)| p == file) {
                        // shortcut: read while the owner waits; a thread if large pictures feel slow
                        let made = fs::read(file).map_err(|e| e.to_string()).and_then(|b| picture(&b, (r.w as u32, r.h as u32)));
                        self.pictures.push((file.clone(), made.ok()));
                    }
                    let at = Rect { x: TEXT.x + r.x, y: y + r.y, ..*r };
                    if let Some((_, Some(p))) = self.pictures.iter().find(|(p, _)| p == file) {
                        c.blit(p, at.x, at.y);
                    }
                    c.stroke_rect(at, 1, look.ink);
                }
            }
            y += line.h;
        }
        c.mirrored = mirrored;
        let body = Rect { h: INNER.y + INNER.h, ..SCREEN };
        if let Some(Over::Menu(menu)) = &self.over {
            menu.draw(c, f, body, &self.menu_rows(), dark);
        }
        if let Some(text) = &self.message {
            let card = Rect { x: 40, y: SCREEN_H / 2 - 50, w: SCREEN_W - 80, h: 100 };
            let inner = ink_ui::draw_card(c, card);
            let style = TextStyle { weight: Weight::Bold, size: 20.0, grey: 0 };
            let w = f.measure(&style, text).min(inner.w);
            f.draw_fit(c, &style, inner.x + (inner.w - w) / 2, inner.y + inner.h / 2 + 7, inner.w, text, dark);
        }
    }

    /// What the title block says: width, label, text. The width 0 is what the others leave.
    fn block(&self) -> Vec<(i32, &'static str, String)> {
        let (sheet, of) = self.sheet();
        let mut cells = vec![(150, tr("PROJECT"), self.project.clone()), (0, tr("DRAWING"), self.name.clone()), (92, tr("SHEET"), format!("{sheet} / {of}"))];
        if let (done, all @ 1..) = self.done() {
            cells.insert(2, (92, tr("DONE"), format!("{done} / {all}")));
        }
        cells
    }
}

/// The title block at the bottom, as on a technical drawing.
pub fn draw_block(c: &mut Canvas, f: &Fonts, look: &Look, mut cells: Vec<(i32, &str, String)>, dark: u8) {
    let top = INNER.y + INNER.h - BLOCK_H;
    cells[1].0 = INNER.w - cells.iter().map(|c| c.0).sum::<i32>();
    c.fill_rect(Rect { x: INNER.x, y: top, w: INNER.w, h: BLOCK_H }, look.paper);
    c.stroke_rect(Rect { x: INNER.x, y: top, w: INNER.w, h: BLOCK_H }, 2, look.ink);
    let mut x = INNER.x;
    for (w, label, text) in cells {
        if x > INNER.x {
            c.fill_rect(Rect { x, y: top, w: 1, h: BLOCK_H }, look.ink);
        }
        let small = TextStyle { weight: Weight::Regular, size: 11.0, grey: look.soft };
        f.draw_fit(c, &small, x + 8, top + 15, w - 14, label, dark);
        let big = TextStyle { weight: Weight::Bold, size: 18.0, grey: look.ink };
        f.draw_fit(c, &big, x + 8, top + 36, w - 14, &text, dark);
        x += w;
    }
}

/// The empty sheet: grid and double frame.
pub(crate) fn draw_sheet(c: &mut Canvas, look: &Look) {
    c.fill_rect(SCREEN, look.paper);
    for x in (INNER.x + GRID..INNER.x + INNER.w).step_by(GRID as usize) {
        c.fill_rect(Rect { x, w: 1, ..INNER }, look.grid);
    }
    for y in (INNER.y + GRID..INNER.y + INNER.h).step_by(GRID as usize) {
        c.fill_rect(Rect { y, h: 1, ..INNER }, look.grid);
    }
    c.stroke_rect(OUTER, 1, look.ink);
    c.stroke_rect(INNER, 2, look.ink);
}

/// The empty sheet with zones 1–4 and A–F between the two lines of its frame.
pub fn draw_frame(c: &mut Canvas, f: &Fonts, look: &Look, dark: u8) {
    draw_sheet(c, look);
    let small = TextStyle { weight: Weight::Regular, size: 11.0, grey: look.soft };
    let far = (INNER.x + INNER.w, INNER.y + INNER.h);
    for i in 0..4 {
        let (x, name) = (INNER.x + INNER.w * i / 4, (i + 1).to_string());
        for y in [OUTER.y, far.1] {
            if i > 0 {
                c.fill_rect(Rect { x, y, w: 1, h: 16 }, look.ink);
            }
            f.draw(c, &small, x + INNER.w / 8 - 3, y + 12, &name, dark);
        }
    }
    for (i, name) in ["A", "B", "C", "D", "E", "F"].iter().enumerate() {
        let y = INNER.y + INNER.h * i as i32 / 6;
        for x in [OUTER.x, far.0] {
            if i > 0 {
                c.fill_rect(Rect { x, y, w: 16, h: 1 }, look.ink);
            }
            f.draw(c, &small, x + 5, y + INNER.h / 12 + 4, name, dark);
        }
    }
}
