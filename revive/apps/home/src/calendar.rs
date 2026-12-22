//! The Calendar tab: a month grid (Monday first) and the selected day's agenda (events,
//! then tasks due that day), with the event editor.
//!
//! Keys with the grid focused: arrows move the day (crossing months), page keys move a
//! month, Select goes into the agenda, Menu offers a new event on the selected day and going
//! back to today, Back leaves (the layout unfocuses). In the agenda: Up/Down move (Up on the first row goes
//! back to the grid), Select edits an event or ticks a task, Back goes to the grid.
//!
//! Cursor moves answer `RedrawQuiet`; opening or closing the editor, month changes, saves,
//! deletes and ticks answer `Redraw`. Leaving the tab keeps an open editor.
use ink_ui::{draw_header, ListRow, ListView, TextStyle, Weight, MARGIN, fill, tr};
use k4_platform::{Key, Rect};
use revive_cal::{now_unix, month_grid, Date};
use revive_core::{format_month, App, AppAction, Gesture, LocalTime, RenderCx};

use crate::agenda::{Agenda, SharedAgenda};
use crate::editor::draw_message;
use crate::event_choices::{format_short_date, time_label};
use crate::event_editor::{EventEditor, EventOutcome, ALL_DAY, NEW_EVENT, WEEKDAY_LETTERS};
use crate::menu::{action, Menu, MenuEvent, HINT};
use crate::tasks::READ_ONLY as TASKS_READ_ONLY;
use crate::today::MUTED;

pub const GO_TO_TODAY: &str = "Go to today";
pub const READ_ONLY: &str = "calendar.ics could not be read; editing is off";
/// Select on an event of a file in `calendars/`.
pub const OTHER_CALENDAR: &str = "From another calendar: change it there";
/// Marks a repeating event in the agenda.
pub const REPEATS_MARK: &str = " ↻";

const MENU: [&str; 2] = [NEW_EVENT, GO_TO_TODAY];

pub const CELL_W: i32 = 80;
pub const CELL_H: i32 = 44;
const WEEKDAY_ROW_H: i32 = 28;
const DAY_LABEL_H: i32 = 34;
const DOT: i32 = 6;

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Event(String),
    Task { uid: String, done: bool },
}

pub struct CalendarApp {
    agenda: SharedAgenda,
    focused: bool,
    /// The agenda list has the cursor (else the grid).
    in_list: bool,
    selected: Date,
    today: Date,
    now: LocalTime,
    list: ListView,
    clock_24h: bool,
    editor: Option<EventEditor>,
    menu: Option<Menu>,
    message: Option<String>,
}

fn could_not_save(e: std::io::Error) -> String {
    fill("Could not save: {1}", &[&e])
}

impl CalendarApp {
    pub fn new(agenda: SharedAgenda) -> Self {
        let today = Agenda::today(&LocalTime::EPOCH);
        CalendarApp {
            agenda,
            focused: false,
            in_list: false,
            selected: today,
            today,
            now: LocalTime::EPOCH,
            list: ListView::default(),
            clock_24h: true,
            editor: None,
            menu: None,
            message: None,
        }
    }

    pub fn selected_day(&self) -> Date {
        self.selected
    }

    /// The month shown: `December 2026`.
    pub fn header(&self) -> String {
        format_month(self.selected.year, self.selected.month)
    }

    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    /// The editor is asking "This event only" / "All events in the series".
    pub fn asking(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.asking())
    }

    pub fn agenda_focused(&self) -> bool {
        self.in_list
    }

    pub fn agenda_selected(&self) -> usize {
        self.list.selected
    }

    /// First agenda row shown at the last render.
    pub fn agenda_top(&self) -> usize {
        self.list.top
    }

    /// The line shown under the header: the last error or prompt, else the read-only notice.
    pub fn message(&self) -> Option<&str> {
        match &self.message {
            Some(m) => Some(m),
            None if self.agenda.borrow().calendar.read_only().is_some() => Some(tr(READ_ONLY)),
            None => None,
        }
    }

    fn rows(&self, day: Date) -> Vec<(Row, ListRow)> {
        let agenda = self.agenda.borrow();
        let mut out = Vec::new();
        for o in agenda.on(day) {
            let mut detail = match o.time {
                None => tr(ALL_DAY).to_string(),
                Some((s, e)) => format!("{}–{}", time_label(s, self.clock_24h), time_label(e, self.clock_24h)),
            };
            if o.repeating {
                detail.push_str(REPEATS_MARK);
            }
            out.push((Row::Event(o.uid), ListRow { text: o.summary, detail: Some(detail), ..Default::default() }));
        }
        for t in agenda.tasks.due_on(day) {
            let row = ListRow { text: t.summary.clone(), checkbox: Some(t.done), muted: t.done, ..Default::default() };
            out.push((Row::Task { uid: t.uid.clone(), done: t.done }, row));
        }
        out
    }

    /// The agenda rows for `day`: its events (all-day first, then by time), then its tasks.
    pub fn agenda_rows(&self, day: Date) -> Vec<ListRow> {
        self.rows(day).into_iter().map(|(_, r)| r).collect()
    }

    /// Moves the selected day to `to` (inside the years the stores accept).
    fn select(&mut self, to: Date) -> AppAction {
        if !(1000..=9998).contains(&to.year) || to == self.selected {
            return AppAction::None;
        }
        let new_month = (to.year, to.month) != (self.selected.year, self.selected.month);
        self.selected = to;
        self.list = ListView::default();
        if new_month { AppAction::Redraw } else { AppAction::RedrawQuiet }
    }

    fn back_to_grid(&mut self) -> AppAction {
        self.in_list = false;
        AppAction::RedrawQuiet
    }

    fn grid_key(&mut self, key: Key) -> AppAction {
        match key {
            Key::Left => self.select(self.selected.add_days(-1)),
            Key::Right => self.select(self.selected.add_days(1)),
            Key::Up => self.select(self.selected.add_days(-7)),
            Key::Down => self.select(self.selected.add_days(7)),
            Key::LeftNext | Key::RightNext => self.select(self.selected.add_months(1)),
            Key::LeftPrev | Key::RightPrev => self.select(self.selected.add_months(-1)),
            Key::Select if !self.rows(self.selected).is_empty() => {
                self.in_list = true;
                self.list = ListView::default();
                AppAction::RedrawQuiet
            }
            Key::Menu => {
                self.menu = Some(Menu::default());
                AppAction::Redraw
            }
            // Back (and the rest) are the layout's.
            _ => AppAction::None,
        }
    }

    fn list_key(&mut self, key: Key) -> AppAction {
        let rows = self.rows(self.selected);
        if rows.is_empty() {
            self.in_list = false;
            return match key {
                Key::Back | Key::Up => AppAction::RedrawQuiet,
                _ => self.grid_key(key),
            };
        }
        self.list.selected = self.list.selected.min(rows.len() - 1);
        match key {
            Key::Up if self.list.selected == 0 => self.back_to_grid(),
            Key::Up => {
                self.list.selected -= 1;
                AppAction::RedrawQuiet
            }
            Key::Down if self.list.selected + 1 < rows.len() => {
                self.list.selected += 1;
                AppAction::RedrawQuiet
            }
            Key::Down => AppAction::None,
            Key::Back => self.back_to_grid(),
            Key::Menu => {
                self.menu = Some(Menu::default());
                AppAction::Redraw
            }
            Key::Select => match rows[self.list.selected].0.clone() {
                Row::Event(uid) => {
                    let event = self.agenda.borrow().calendar.events().iter().find(|e| e.uid == uid).cloned();
                    match event {
                        Some(e) => self.open(EventEditor::edit(&e, self.selected)),
                        None => {
                            self.message = Some(tr(OTHER_CALENDAR).into());
                            AppAction::Redraw
                        }
                    }
                }
                Row::Task { uid, done } => self.toggle(&uid, done),
            },
            // Left/Right and the page keys move the day from the agenda too.
            Key::Left | Key::Right | Key::LeftNext | Key::LeftPrev | Key::RightNext | Key::RightPrev => {
                self.in_list = false;
                match self.grid_key(key) {
                    AppAction::None => AppAction::RedrawQuiet,
                    a => a,
                }
            }
            _ => AppAction::None,
        }
    }

    fn menu_key(&mut self, mut menu: Menu, key: Key) -> AppAction {
        let event = menu.on_key(key, MENU.len());
        self.menu = matches!(event, MenuEvent::Moved | MenuEvent::None).then_some(menu);
        match event {
            MenuEvent::Moved => AppAction::RedrawQuiet,
            MenuEvent::None => AppAction::None,
            MenuEvent::Closed => AppAction::Redraw,
            MenuEvent::Chosen(0) => self.open_new(),
            MenuEvent::Chosen(_) => {
                self.in_list = false;
                self.select(self.today);
                AppAction::Redraw
            }
        }
    }

    fn open_new(&mut self) -> AppAction {
        let e = EventEditor::new_event(self.selected, self.today, &self.now);
        self.open(e)
    }

    fn open(&mut self, editor: EventEditor) -> AppAction {
        if self.agenda.borrow().calendar.read_only().is_some() {
            self.message = Some(tr(READ_ONLY).into());
        } else {
            self.editor = Some(editor);
        }
        AppAction::Redraw
    }

    fn toggle(&mut self, uid: &str, done: bool) -> AppAction {
        if self.agenda.borrow().tasks.read_only().is_some() {
            self.message = Some(TASKS_READ_ONLY.into());
            return AppAction::Redraw;
        }
        let r = self.agenda.borrow_mut().tasks.set_done(uid, !done, now_unix());
        if let Err(e) = r {
            self.message = Some(could_not_save(e));
        }
        AppAction::Redraw
    }

    fn editor_key(&mut self, key: Key) -> AppAction {
        let Some(editor) = &mut self.editor else { return AppAction::None };
        let mut message = None;
        let outcome = editor.on_key(key, &mut message);
        self.message = message;
        let mut agenda = self.agenda.borrow_mut();
        let cal = &mut agenda.calendar;
        let result = match outcome {
            EventOutcome::Redraw => return AppAction::Redraw,
            EventOutcome::Quiet => return AppAction::RedrawQuiet,
            EventOutcome::Discard => Ok(()),
            EventOutcome::Add(e) => cal.add(e).map(drop),
            EventOutcome::UpdateAll(uid, e) => cal.update_all(&uid, e),
            EventOutcome::UpdateOne(uid, on, e) => cal.update_one(&uid, on, e).map(drop),
            EventOutcome::DeleteAll(uid) => cal.delete_all(&uid),
            EventOutcome::DeleteOne(uid, on) => cal.delete_one(&uid, on),
        };
        drop(agenda);
        match result {
            Ok(()) => {
                self.editor = None;
                let len = self.rows(self.selected).len();
                self.list.selected = self.list.selected.min(len.saturating_sub(1));
                if len == 0 {
                    self.in_list = false;
                }
            }
            // Stay in the editor with what was typed.
            Err(e) => {
                self.message = Some(could_not_save(e));
                if let Some(ed) = &mut self.editor {
                    ed.close_question();
                }
            }
        }
        AppAction::Redraw
    }

    /// Days of the shown month with an event or a task due.
    fn marked_days(&self) -> Vec<Date> {
        let (y, m) = (self.selected.year, self.selected.month);
        let agenda = self.agenda.borrow();
        let mut days = agenda.days_with_events(y, m);
        days.extend(agenda.tasks.tasks().iter().filter_map(|t| t.due).filter(|d| (d.year, d.month) == (y, m)));
        days
    }

    /// The weekday letters and the month grid at the top of `area`; returns the area below.
    fn draw_grid(&self, cx: &mut RenderCx, area: Rect) -> Rect {
        let dark = cx.settings.text_darkness;
        let (c, f) = (&mut *cx.canvas, cx.fonts);
        let x0 = area.x + (area.w - 7 * CELL_W) / 2;
        let head = TextStyle { weight: Weight::Bold, size: 16.0, grey: MUTED };
        for (i, l) in tr(WEEKDAY_LETTERS).split(' ').enumerate() {
            let w = f.measure(&head, l);
            f.draw(c, &head, x0 + i as i32 * CELL_W + (CELL_W - w) / 2, area.y + 21, l, dark);
        }
        let marked = self.marked_days();
        let grid_focus = self.focused && !self.in_list;
        let top = area.y + WEEKDAY_ROW_H;
        let grid = month_grid(self.selected.year, self.selected.month);
        for (r, week) in grid.iter().enumerate() {
            for (col, day) in week.iter().enumerate() {
                let Some(day) = *day else { continue };
                let cell = Rect { x: x0 + col as i32 * CELL_W, y: top + r as i32 * CELL_H, w: CELL_W, h: CELL_H };
                let inner = Rect { x: cell.x + 2, y: cell.y + 1, w: cell.w - 4, h: cell.h - 2 };
                let selected = day == self.selected;
                let ink = if selected && grid_focus {
                    c.fill_rect(inner, 0);
                    255
                } else {
                    if selected && self.in_list {
                        c.fill_rect(inner, 220);
                    }
                    0
                };
                if day == self.today {
                    c.stroke_rect(inner, 2, 0);
                }
                let weight = if day == self.today { Weight::Bold } else { Weight::Regular };
                let style = TextStyle { weight, size: 20.0, grey: ink };
                let label = day.day.to_string();
                let w = f.measure(&style, &label);
                f.draw(c, &style, cell.x + (CELL_W - w) / 2, cell.y + 26, &label, dark);
                if marked.contains(&day) {
                    c.fill_rect(Rect { x: cell.x + (CELL_W - DOT) / 2, y: cell.y + 32, w: DOT, h: DOT }, ink);
                }
            }
        }
        let used = WEEKDAY_ROW_H + grid.len() as i32 * CELL_H;
        Rect { y: area.y + used, h: (area.h - used).max(0), ..area }
    }
}

impl App for CalendarApp {
    fn id(&self) -> &str {
        "calendar"
    }

    fn title(&self) -> &str {
        tr("Calendar")
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        self.set_now(&cx.now);
        self.clock_24h = cx.settings.clock_24h;
        let dark = cx.settings.text_darkness;
        let message = self.message().map(str::to_string);
        if let Some(editor) = &self.editor {
            editor.draw(cx.canvas, cx.fonts, area, message.as_deref(), self.clock_24h, dark);
            return;
        }
        let body = draw_header(cx.canvas, cx.fonts, area, &self.header(), tr(HINT), dark);
        let body = draw_message(cx.canvas, cx.fonts, body, message.as_deref(), dark);
        let below = self.draw_grid(cx, body);
        if below.h < DAY_LABEL_H {
            return;
        }
        let style = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
        let label = format_short_date(self.selected);
        cx.canvas.hline(below.x + MARGIN, below.y + 4, below.w - 2 * MARGIN, 1, 0);
        cx.fonts.draw_fit(cx.canvas, &style, below.x + MARGIN, below.y + 28, below.w - 2 * MARGIN, &label, dark);
        let list_area = Rect { y: below.y + DAY_LABEL_H, h: below.h - DAY_LABEL_H, ..below };
        let rows = self.agenda_rows(self.selected);
        self.list.draw(cx.canvas, cx.fonts, list_area, &rows, self.focused && self.in_list, dark);
        if let Some(menu) = &self.menu {
            menu.draw(cx.canvas, cx.fonts, body, &MENU.map(action), dark);
        }
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        let Gesture::Tap(key) = g else { return AppAction::None };
        if self.editor.is_some() {
            return self.editor_key(key);
        }
        if let Some(menu) = self.menu {
            return self.menu_key(menu, key);
        }
        let had_message = self.message.take().is_some();
        let action = if self.in_list { self.list_key(key) } else { self.grid_key(key) };
        // Keys the layout acts on keep `None`; its own redraw clears the message.
        let layout_key = matches!(key, Key::Back | Key::Up);
        match action {
            AppAction::None if had_message && !layout_key => AppAction::Redraw,
            a => a,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    /// "Today" for the grid outline and new events; while the tab is not focused (and no
    /// editor is open) the selected day follows it.
    fn set_now(&mut self, now: &LocalTime) {
        self.now = *now;
        self.today = Agenda::today(now);
        if !self.focused && self.editor.is_none() && self.selected != self.today {
            self.selected = self.today;
            self.list = ListView::default();
        }
    }

    /// Focus entering starts on today's date in the grid (an open editor is kept as it is);
    /// leaving keeps any open editor and drops a passing message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if focused && self.editor.is_none() {
            self.selected = self.today;
            self.in_list = false;
            self.list = ListView::default();
        }
        if !focused {
            self.in_list = false;
            self.menu = None;
            self.message = None;
        }
    }
}
