//! The Home tab: big clock, date and greeting, the weather beside them, and the TODAY card.
//!
//! The card lists today's events (all-day first, then by time), then overdue open tasks,
//! then the tasks due today (open and done). At most `MAX_ROWS` rows fit; with more, the
//! last one reads `+N more` and opens the Calendar tab (which shows today). A chess game that
//! waits is a row too, if there is room.
//!
//! Above it, a CONTINUE READING card shows the cover and progress of the most recently read
//! unfinished book (see `Library::current`); Select opens it in KOReader.
//!
//! Focused, the cursor moves over that book, the task rows and `+N more` only (events are
//! skipped), starting on the book: Up/Down answer `RedrawQuiet`, Select opens the book or
//! ticks or unticks a task (`Redraw`, saved at once); Up past the topmost of them and Back
//! answer `None` for the layout.
use ink_ui::{draw_card, draw_icon, Canvas, Fonts, ListRow, RowStyle, TextStyle, Weight, MARGIN, fill, tr};
use k4_platform::{Key, Rect};
use std::path::PathBuf;
use revive_cal::{now_unix, Date, Time};
use revive_core::books::Book;
use revive_core::covers::{COVER_H, COVER_W};
use revive_core::weather::{degrees, Weather};
use revive_core::{format_date, format_time, greeting_line, App, AppAction, Gesture, LocalTime, RenderCx, TempUnit};

use crate::agenda::{when, Agenda, SharedAgenda};
use crate::books::{SharedLibrary, NOT_INSTALLED};
use crate::calendar::REPEATS_MARK;
use crate::covers::{draw_cover, Covers};
use crate::editor::{draw_message, MESSAGE_H};
use crate::event_choices::time_label;
use crate::event_editor::ALL_DAY;
use crate::tasks::{OVERDUE, READ_ONLY};

/// Secondary text grey. The mockup's #555 (85) looked washed out on the panel; the user
/// asked for higher contrast, so secondary text is 40.
pub const MUTED: u8 = 40;

/// The TODAY card when there is nothing today.
pub const NOTHING_PLANNED: &str = "Nothing planned today";

/// Height of one row inside the card.
pub const CARD_ROW_H: i32 = 44;
/// Rows the card shows at most (the last one may be `+N more`).
pub const MAX_ROWS: usize = 5;
/// The Calendar tab, opened by `+N more`.
pub const CALENDAR_TAB: usize = 2;
pub const CONTINUE_READING: &str = "CONTINUE READING";

/// Space for the "TODAY" heading above the first row.
const HEAD_H: i32 = 22;
/// Height of the empty card ("Nothing planned today").
const EMPTY_CARD_H: i32 = 92;
/// The card's vertical padding (see `draw_card`), top plus bottom.
const CARD_PAD_V: i32 = 32;
const BOX: i32 = 20;
const BOX_GAP: i32 = 12;
const DETAIL_GAP: i32 = 8;
/// The CONTINUE READING card: the cover and this much around it.
const COVER_PAD: i32 = 12;
const BOOK_CARD_H: i32 = COVER_H as i32 + 2 * COVER_PAD;
/// Between the CONTINUE READING and TODAY cards.
const CARD_GAP: i32 = 12;
/// Open-Meteo's licence (CC BY 4.0) asks for its name next to the data.
const WEATHER_SOURCE: &str = "Open-Meteo.com";

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Event,
    Task { uid: String, done: bool },
    More,
    Chess,
    Empty,
}

impl Row {
    fn selectable(&self) -> bool {
        matches!(self, Row::Task { .. } | Row::More | Row::Chess)
    }
}

pub struct TodayApp {
    agenda: SharedAgenda,
    library: SharedLibrary,
    today: Date,
    now: LocalTime,
    clock_24h: bool,
    focused: bool,
    /// Index into the card's rows.
    cursor: usize,
    /// The cursor is on the CONTINUE READING book instead.
    on_book: bool,
    covers: Covers,
    chess_waits: bool,
    message: Option<String>,
}

impl TodayApp {
    /// `covers` is the folder of the covers cache.
    pub fn new(agenda: SharedAgenda, library: SharedLibrary, covers: PathBuf) -> Self {
        let koreader = library.borrow().koreader_dir();
        TodayApp {
            covers: Covers::new(covers, koreader),
            agenda,
            library,
            today: Agenda::today(&LocalTime::EPOCH),
            now: LocalTime::EPOCH,
            clock_24h: true,
            focused: false,
            cursor: 0,
            on_book: false,
            chess_waits: false,
            message: None,
        }
    }

    /// The rows the card shows, as drawn.
    pub fn card_rows(&self) -> Vec<ListRow> {
        self.rows().into_iter().map(|(_, r)| r).collect()
    }

    /// The book the CONTINUE READING card shows (known after the first render).
    pub fn continue_book(&self) -> Option<Book> {
        self.library.borrow().current().cloned()
    }

    /// The card row under the cursor, if it can hold one (`None` on the book).
    pub fn cursor(&self) -> Option<usize> {
        if self.on_book {
            return None;
        }
        self.rows().get(self.cursor).is_some_and(|(r, _)| r.selectable()).then_some(self.cursor)
    }

    /// The line under the card: the last error, or why ticking is off.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    fn rows(&self) -> Vec<(Row, ListRow)> {
        let agenda = self.agenda.borrow();
        let mut out = Vec::new();
        let clock = Time { hour: self.now.hour, minute: self.now.minute };
        for o in agenda.on(self.today) {
            let over = o.time.is_some_and(|(s, e)| s <= e && e <= clock);
            let mut detail = match o.time {
                None => tr(ALL_DAY).to_string(),
                Some((s, e)) => format!("{}–{}", time_label(s, self.clock_24h), time_label(e, self.clock_24h)),
            };
            if o.repeating {
                detail.push_str(REPEATS_MARK);
            }
            out.push((Row::Event, ListRow { text: o.summary, detail: Some(detail), muted: over, ..Default::default() }));
        }
        let mut overdue = agenda.tasks.overdue(self.today);
        overdue.sort_by(|a, b| a.due.cmp(&b.due).then_with(|| a.summary.cmp(&b.summary)));
        for t in overdue {
            let row = ListRow { text: t.summary.clone(), detail: Some(tr(OVERDUE).into()), checkbox: Some(false), ..Default::default() };
            out.push((Row::Task { uid: t.uid.clone(), done: false }, row));
        }
        let mut due = agenda.tasks.due_on(self.today);
        due.sort_by(|a, b| a.done.cmp(&b.done).then_with(|| a.summary.cmp(&b.summary)));
        for t in due {
            let row = ListRow { text: t.summary.clone(), checkbox: Some(t.done), muted: t.done, ..Default::default() };
            out.push((Row::Task { uid: t.uid.clone(), done: t.done }, row));
        }
        if out.is_empty() {
            let row = ListRow { text: tr(NOTHING_PLANNED).into(), muted: true, style: RowStyle::Note, ..Default::default() };
            out.push((Row::Empty, row));
        } else if out.len() > MAX_ROWS {
            let hidden = out.len() - (MAX_ROWS - 1);
            out.truncate(MAX_ROWS - 1);
            out.push((Row::More, ListRow { text: fill("+{1} more", &[&hidden]), muted: true, ..Default::default() }));
        }
        if self.chess_waits && out.len() < MAX_ROWS {
            out.push((Row::Chess, ListRow { text: tr("Chess: your move").into(), ..Default::default() }));
        }
        // Nothing more today: the first event of the coming days, if there is room.
        if let Some(o) = agenda.next(&self.now).filter(|o| o.date != self.today && out.len() < MAX_ROWS) {
            let detail = Some(when(&o, self.clock_24h));
            out.push((Row::Event, ListRow { text: fill("Next: {1}", &[&o.summary]), detail, muted: true, ..Default::default() }));
        }
        out
    }

    /// Keeps the cursor on a selectable row: where it is, else the nearest one above, else
    /// the nearest one below (none: left as it is, and `cursor()` is `None`).
    fn settle(&mut self, rows: &[(Row, ListRow)]) {
        let i = self.cursor.min(rows.len().saturating_sub(1));
        let found = (0..=i).rev().find(|&j| rows[j].0.selectable()).or_else(|| (i..rows.len()).find(|&j| rows[j].0.selectable()));
        self.cursor = found.unwrap_or(i);
    }

    /// Moves to the next selectable row up or down; false if there is none.
    fn step(&mut self, up: bool, rows: &[(Row, ListRow)]) -> bool {
        let next = if up {
            (0..self.cursor).rev().find(|&j| rows[j].0.selectable())
        } else {
            (self.cursor + 1..rows.len()).find(|&j| rows[j].0.selectable())
        };
        match next {
            Some(j) if rows[self.cursor].0.selectable() => {
                self.cursor = j;
                true
            }
            _ => false,
        }
    }

    fn toggle(&mut self, uid: &str, done: bool) -> AppAction {
        if self.agenda.borrow().tasks.read_only().is_some() {
            self.message = Some(tr(READ_ONLY).into());
            return AppAction::Redraw;
        }
        let r = self.agenda.borrow_mut().tasks.set_done(uid, !done, now_unix());
        if let Err(e) = r {
            self.message = Some(fill("Could not save: {1}", &[&e]));
        }
        // Same row index if it can still hold the cursor, else the one above.
        let rows = self.rows();
        self.settle(&rows);
        AppAction::Redraw
    }

    fn open_book(&mut self, book: &Book) -> AppAction {
        let opened = self.library.borrow().open(Some(&book.path));
        match opened {
            Some(a) => a,
            None => {
                self.message = Some(tr(NOT_INSTALLED).into());
                AppAction::Redraw
            }
        }
    }

    fn key(&mut self, key: Key) -> AppAction {
        // The rows and the book may have changed since the last render (a new day, a file
        // copied in, a rescan).
        let rows = self.rows();
        self.settle(&rows);
        let book = self.continue_book();
        // With no task to stand on, only the book can hold the cursor.
        self.on_book = book.is_some() && (self.on_book || !rows[self.cursor].0.selectable());
        match (key, &book) {
            (Key::Select, Some(b)) if self.on_book => self.open_book(b),
            (Key::Down, _) if self.on_book => match rows.iter().position(|(r, _)| r.selectable()) {
                Some(j) => {
                    self.on_book = false;
                    self.cursor = j;
                    AppAction::RedrawQuiet
                }
                None => AppAction::None,
            },
            _ if self.on_book => AppAction::None,
            (Key::Up | Key::Down, _) => {
                if self.step(key == Key::Up, &rows) {
                    AppAction::RedrawQuiet
                } else if key == Key::Up && book.is_some() {
                    self.on_book = true;
                    AppAction::RedrawQuiet
                } else {
                    AppAction::None
                }
            }
            (Key::Select, _) => match rows[self.cursor].0.clone() {
                Row::Task { uid, done } => self.toggle(&uid, done),
                Row::More => AppAction::SwitchTab(CALENDAR_TAB),
                Row::Chess => AppAction::Chess,
                Row::Event | Row::Empty => AppAction::None,
            },
            _ => AppAction::None,
        }
    }
}

/// One card row in `r` (44 px high).
fn draw_row(c: &mut Canvas, f: &Fonts, r: Rect, row: &ListRow, inverted: bool, last: bool, dark: u8) {
    let ink = if inverted {
        255
    } else if row.muted {
        MUTED
    } else {
        0
    };
    // Text starts at the card's inner edge; the highlight reaches a little past it.
    let inner = Rect { x: r.x + 14, w: r.w - 28, ..r };
    if inverted {
        c.fill_rect(r, 0);
    } else if !last {
        c.hline(inner.x, r.y + CARD_ROW_H - 1, inner.w, 1, 200);
    }
    let mut x = inner.x;
    if let Some(done) = row.checkbox {
        let b = Rect { x, y: r.y + (CARD_ROW_H - BOX) / 2, w: BOX, h: BOX };
        c.stroke_rect(b, 2, ink);
        if done {
            c.fill_rect(Rect { x: b.x + 5, y: b.y + 5, w: BOX - 10, h: BOX - 10 }, ink);
        }
        x += BOX + BOX_GAP;
    }
    let mut right = inner.x + inner.w;
    if let Some(d) = &row.detail {
        let ds = TextStyle { weight: Weight::Regular, size: 18.0, grey: ink };
        let w = f.measure(&ds, d).min(inner.w / 2);
        f.draw_fit(c, &ds, right - w, r.y + 28, w, d, dark);
        right -= w + DETAIL_GAP;
    }
    let ts = TextStyle { weight: Weight::Regular, size: 20.0, grey: ink };
    f.draw_fit(c, &ts, x, r.y + 29, right - x, &row.text, dark);
}

/// The weather at the right of `at`: icon and temperature on the clock's line, then today
/// and tomorrow beside the two `lines` at the left (baseline, width), and its source.
#[allow(clippy::too_many_arguments)]
fn draw_weather(c: &mut Canvas, f: &Fonts, at: Rect, weather: &Weather, unit: TempUnit, now: &LocalTime, lines: [(i32, i32); 2], dark: u8) {
    const ICON: i32 = 46;
    let right = at.x + at.w;
    let big = TextStyle { weight: Weight::Bold, size: 44.0, grey: 0 };
    let temp = degrees(weather.temp_c, unit);
    let tw = f.measure(&big, &temp);
    f.draw(c, &big, right - tw, at.y + 40, &temp, dark);
    draw_icon(c, weather.icon(now), Rect { x: right - tw - 12 - ICON, y: at.y + 2, w: ICON, h: ICON }, 0);
    let small = TextStyle { weight: Weight::Regular, size: 17.0, grey: MUTED };
    let texts = [Some(weather.line(unit, now_unix(), now)), weather.tomorrow(unit, now)];
    let mut end = lines[0].0;
    for ((baseline, taken), text) in lines.into_iter().zip(texts) {
        let Some(text) = text else { continue };
        let room = at.w - taken - 20;
        let w = f.measure(&small, &text).min(room);
        // A little above the date and the greeting: room for the source below.
        end = baseline - 4;
        f.draw_fit(c, &small, right - w, end, w, &text, dark);
    }
    let source = TextStyle { weight: Weight::Regular, size: 12.0, grey: MUTED };
    let w = f.measure(&source, WEATHER_SOURCE);
    f.draw(c, &source, right - w, end + 16, WEATHER_SOURCE, dark);
}

/// The CONTINUE READING card's content: the cover at the left, then title, author and how
/// far the book is read. Selected, the card has a thick frame.
fn draw_book(c: &mut Canvas, f: &Fonts, card: Rect, book: &Book, cover: Option<&k4_platform::GrayFrame>, selected: bool, dark: u8) {
    if selected {
        c.rounded_rect(card, 14, None, Some((6, 0)));
    }
    draw_cover(c, f, (card.x + COVER_PAD + 4, card.y + COVER_PAD), book, cover, dark);
    let x = card.x + COVER_PAD + 4 + COVER_W as i32 + 20;
    let w = card.x + card.w - 20 - x;
    let head = TextStyle { weight: Weight::Bold, size: 16.0, grey: 0 };
    let title = TextStyle { weight: Weight::Bold, size: 25.0, grey: 0 };
    let small = TextStyle { weight: Weight::Regular, size: 18.0, grey: MUTED };
    f.draw_fit(c, &head, x, card.y + 32, w, tr(CONTINUE_READING), dark);
    let mut y = card.y + 68;
    for line in f.wrap(&title, &book.title, w, 2) {
        f.draw_fit(c, &title, x, y, w, &line, dark);
        y += 31;
    }
    if let Some(author) = &book.author {
        f.draw_fit(c, &small, x, y - 2, w, author, dark);
    }
    let y = card.y + card.h - 26;
    let pw = f.draw_fit(c, &small, x, y, w, &book.progress(), dark);
    let bar = Rect { x: x + pw + 14, y: y - 11, w: w - pw - 14, h: 10 };
    c.stroke_rect(bar, 1, 0);
    let done = (bar.w as f32 * book.percent.unwrap_or(0.0).clamp(0.0, 1.0)).round() as i32;
    c.fill_rect(Rect { w: done, ..bar }, 0);
}

impl App for TodayApp {
    fn id(&self) -> &str {
        "home"
    }

    fn title(&self) -> &str {
        tr("Home")
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        self.set_now(&cx.now);
        self.clock_24h = cx.settings.clock_24h;
        let (f, dark) = (cx.fonts, cx.settings.text_darkness);
        let x = area.x + MARGIN;
        let w = area.w - 2 * MARGIN;
        let clock = TextStyle { weight: Weight::Bold, size: 64.0, grey: 0 };
        let date = TextStyle { weight: Weight::Regular, size: 24.0, grey: 0 };
        let muted = TextStyle { weight: Weight::Regular, size: 19.0, grey: MUTED };

        let clock_y = area.y + 20 + 47; // top padding + height of the 64 px digits
        let (date_y, greeting_y) = (clock_y + 41, clock_y + 41 + 29);
        f.draw_fit(cx.canvas, &clock, x, clock_y, w, &format_time(&cx.now, cx.settings.clock_24h), dark);
        // Beside the date and the greeting, in the room they leave.
        let date_w = f.draw_fit(cx.canvas, &date, x, date_y, w, &format_date(&cx.now), dark);
        let greeting_w = f.draw_fit(cx.canvas, &muted, x, greeting_y, w, &greeting_line(cx.now.hour, &cx.settings.user_name), dark);
        if let Some(weather) = cx.weather {
            let at = Rect { x, y: area.y + 20, w, h: greeting_y - area.y };
            draw_weather(cx.canvas, f, at, weather, cx.settings.temp_unit, &cx.now, [(date_y, date_w), (greeting_y, greeting_w)], dark);
        }

        let head = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
        let mut card_y = greeting_y + 26;
        self.library.borrow_mut().refresh();
        self.covers.new_page();
        if let Some(book) = self.continue_book() {
            let card = Rect { x, y: card_y, w, h: BOOK_CARD_H };
            let cover = self.covers.get(&book);
            draw_card(cx.canvas, card);
            draw_book(cx.canvas, f, card, &book, cover.as_deref(), self.focused && self.on_book, dark);
            card_y += BOOK_CARD_H + CARD_GAP;
        }

        let rows = self.rows();
        self.settle(&rows);
        let room = area.y + area.h - card_y;
        let empty = rows[0].0 == Row::Empty && rows.len() == 1;
        let wanted = if empty { EMPTY_CARD_H } else { CARD_PAD_V + HEAD_H + rows.len() as i32 * CARD_ROW_H };
        let card = Rect { x, y: card_y, w, h: wanted.min(room) };
        if card.h < EMPTY_CARD_H {
            return;
        }
        let inner = draw_card(cx.canvas, card);
        f.draw_fit(cx.canvas, &head, inner.x, inner.y + 14, inner.w, tr("TODAY"), dark);
        if empty {
            f.draw_fit(cx.canvas, &muted, inner.x, inner.y + 14 + 32, inner.w, tr(NOTHING_PLANNED), dark);
        } else {
            let cursor = self.cursor();
            for (n, (_, row)) in rows.iter().enumerate() {
                let r = Rect { x: card.x + 6, y: inner.y + HEAD_H + n as i32 * CARD_ROW_H, w: card.w - 12, h: CARD_ROW_H };
                if r.y + r.h > inner.y + inner.h {
                    break;
                }
                let inverted = self.focused && cursor == Some(n);
                draw_row(cx.canvas, f, r, row, inverted, n + 1 == rows.len(), dark);
            }
        }
        // Under the card, or over its end when the page is full.
        let y = (card.y + card.h + 8).min(area.y + area.h - MESSAGE_H);
        draw_message(cx.canvas, f, Rect { y, h: area.y + area.h - y, ..area }, self.message.as_deref(), dark);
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

    /// Only when a book to continue, a task, `+N more` or a chess game is listed.
    fn takes_focus(&self) -> bool {
        self.continue_book().is_some() || self.rows().iter().any(|(r, _)| r.selectable())
    }

    fn set_now(&mut self, now: &LocalTime) {
        self.today = Agenda::today(now);
        self.now = *now;
    }

    fn chess_waits(&mut self, waits: bool) {
        self.chess_waits = waits;
    }

    fn tick(&mut self, idle: bool) -> bool {
        self.covers.tick(idle)
    }

    fn busy(&self) -> bool {
        self.covers.busy()
    }

    fn show_message(&mut self, text: String) {
        self.message = Some(text);
    }

    /// Focus entering starts on the book, else the first task (or `+N more`); leaving
    /// drops the message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if focused {
            // Settling from the top lands on the first selectable row.
            self.cursor = 0;
            let rows = self.rows();
            self.settle(&rows);
            self.on_book = self.continue_book().is_some();
        } else {
            self.message = None;
        }
    }
}
