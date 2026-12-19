//! The Home tab: big clock, date, greeting and the TODAY card (mockup A).
//!
//! The card lists today's events (all-day first, then by time), then overdue open tasks,
//! then the tasks due today (open and done). At most `MAX_ROWS` rows fit; with more, the
//! last one reads `+N more` and opens the Calendar tab (which shows today).
//!
//! Focused, the cursor moves over the task rows and `+N more` only (events are skipped):
//! Up/Down answer `RedrawQuiet`, Select ticks or unticks a task (`Redraw`, saved at once);
//! Up past the first such row, Back, Left and Right answer `None` for the layout.
use ink_ui::{draw_card, Canvas, Fonts, ListRow, RowStyle, TextStyle, Weight, MARGIN};
use k4_platform::{Key, Rect};
use revive_cal::Date;
use revive_core::layout::NO_WEATHER;
use revive_core::{format_date, format_time, greeting_line, App, AppAction, Gesture, LocalTime, RenderCx};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::agenda::{Agenda, SharedAgenda};
use crate::calendar::REPEATS_MARK;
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

/// Space for the "TODAY" heading above the first row.
const HEAD_H: i32 = 22;
/// Height of the empty card ("Nothing planned today").
const EMPTY_CARD_H: i32 = 92;
/// The card's vertical padding (see `draw_card`), top plus bottom.
const CARD_PAD_V: i32 = 32;
const BOX: i32 = 20;
const BOX_GAP: i32 = 12;
const DETAIL_GAP: i32 = 8;

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Event,
    Task { uid: String, done: bool },
    More,
    Empty,
}

impl Row {
    fn selectable(&self) -> bool {
        matches!(self, Row::Task { .. } | Row::More)
    }
}

pub struct TodayApp {
    agenda: SharedAgenda,
    today: Date,
    clock_24h: bool,
    focused: bool,
    /// Index into the card's rows.
    cursor: usize,
    message: Option<String>,
}

pub(crate) fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl TodayApp {
    pub fn new(agenda: SharedAgenda) -> Self {
        TodayApp {
            agenda,
            today: Date { year: 1970, month: 1, day: 1 },
            clock_24h: true,
            focused: false,
            cursor: 0,
            message: None,
        }
    }

    /// The rows the card shows, as drawn.
    pub fn card_rows(&self) -> Vec<ListRow> {
        self.rows().into_iter().map(|(_, r)| r).collect()
    }

    /// The row under the cursor, if it can hold one.
    pub fn cursor(&self) -> Option<usize> {
        self.rows().get(self.cursor).is_some_and(|(r, _)| r.selectable()).then_some(self.cursor)
    }

    /// The line under the card: the last error, or why ticking is off.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    fn rows(&self) -> Vec<(Row, ListRow)> {
        let agenda = self.agenda.borrow();
        let mut out = Vec::new();
        for o in agenda.calendar.on(self.today) {
            let mut detail = match o.time {
                None => ALL_DAY.to_string(),
                Some((s, e)) => format!("{}–{}", time_label(s, self.clock_24h), time_label(e, self.clock_24h)),
            };
            if o.repeating {
                detail.push_str(REPEATS_MARK);
            }
            out.push((Row::Event, ListRow { text: o.summary, detail: Some(detail), ..Default::default() }));
        }
        let mut overdue = agenda.tasks.overdue(self.today);
        overdue.sort_by(|a, b| a.due.cmp(&b.due).then_with(|| a.summary.cmp(&b.summary)));
        for t in overdue {
            let row = ListRow { text: t.summary.clone(), detail: Some(OVERDUE.into()), checkbox: Some(false), ..Default::default() };
            out.push((Row::Task { uid: t.uid.clone(), done: false }, row));
        }
        let mut due = agenda.tasks.due_on(self.today);
        due.sort_by(|a, b| a.done.cmp(&b.done).then_with(|| a.summary.cmp(&b.summary)));
        for t in due {
            let row = ListRow { text: t.summary.clone(), checkbox: Some(t.done), muted: t.done, ..Default::default() };
            out.push((Row::Task { uid: t.uid.clone(), done: t.done }, row));
        }
        if out.is_empty() {
            let row = ListRow { text: NOTHING_PLANNED.into(), muted: true, style: RowStyle::Note, ..Default::default() };
            out.push((Row::Empty, row));
        } else if out.len() > MAX_ROWS {
            let hidden = out.len() - (MAX_ROWS - 1);
            out.truncate(MAX_ROWS - 1);
            out.push((Row::More, ListRow { text: format!("+{hidden} more"), muted: true, ..Default::default() }));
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
            self.message = Some(READ_ONLY.into());
            return AppAction::Redraw;
        }
        let r = self.agenda.borrow_mut().tasks.set_done(uid, !done, now_unix());
        if let Err(e) = r {
            self.message = Some(format!("Could not save: {e}"));
        }
        // Same row index if it can still hold the cursor, else the one above.
        let rows = self.rows();
        self.settle(&rows);
        AppAction::Redraw
    }

    fn key(&mut self, key: Key) -> AppAction {
        // The rows may have changed since the last render (a new day, a file copied in).
        let rows = self.rows();
        self.settle(&rows);
        match key {
            Key::Up | Key::Down => {
                if self.step(key == Key::Up, &rows) { AppAction::RedrawQuiet } else { AppAction::None }
            }
            Key::Select => match rows[self.cursor].0.clone() {
                Row::Task { uid, done } => self.toggle(&uid, done),
                Row::More => AppAction::SwitchTab(CALENDAR_TAB),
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

impl App for TodayApp {
    fn id(&self) -> &str {
        "home"
    }

    fn title(&self) -> &str {
        "Home"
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

        let mut y = area.y + 26 + 47; // 26 px top padding + cap height of the 64 px clock
        f.draw_fit(cx.canvas, &clock, x, y, w, &format_time(&cx.now, cx.settings.clock_24h), dark);
        y += 42;
        f.draw_fit(cx.canvas, &date, x, y, w, &format_date(&cx.now), dark);
        y += 30;
        // A long name is cut, the weather after it stays.
        let weather = match cx.weather {
            Some(w) => format!(" · {}", w.line(cx.settings.temp_unit, now_unix())),
            None => format!(" · {NO_WEATHER}"),
        };
        let ww = f.measure(&muted, &weather).min(w);
        let gw = f.draw_fit(cx.canvas, &muted, x, y, w - ww, &greeting_line(cx.now.hour, &cx.settings.user_name), dark);
        f.draw_fit(cx.canvas, &muted, x + gw, y, w - gw, &weather, dark);

        let rows = self.rows();
        self.settle(&rows);
        let card_y = y + 26;
        let room = area.y + area.h - card_y;
        let empty = rows[0].0 == Row::Empty;
        let wanted = if empty { EMPTY_CARD_H } else { CARD_PAD_V + HEAD_H + rows.len() as i32 * CARD_ROW_H };
        let card = Rect { x, y: card_y, w, h: wanted.min(room) };
        if card.h < EMPTY_CARD_H {
            return;
        }
        let inner = draw_card(cx.canvas, card);
        let head = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
        f.draw_fit(cx.canvas, &head, inner.x, inner.y + 14, inner.w, "TODAY", dark);
        if empty {
            f.draw_fit(cx.canvas, &muted, inner.x, inner.y + 14 + 32, inner.w, NOTHING_PLANNED, dark);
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
        if let Some(m) = &self.message {
            let baseline = card.y + card.h + 30;
            if baseline + 6 <= area.y + area.h {
                let style = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
                f.draw_fit(cx.canvas, &style, x, baseline, w, m, dark);
            }
        }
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

    /// Only when a task or `+N more` is listed.
    fn takes_focus(&self) -> bool {
        self.rows().iter().any(|(r, _)| r.selectable())
    }

    fn set_now(&mut self, now: &LocalTime) {
        self.today = Agenda::today(now);
    }

    /// Focus entering starts on the first task (or `+N more`); leaving drops the message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if focused {
            // Settling from the top lands on the first selectable row.
            self.cursor = 0;
            let rows = self.rows();
            self.settle(&rows);
        } else {
            self.message = None;
        }
    }
}
