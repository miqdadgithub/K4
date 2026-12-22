//! The event editor: Title, Date, Time, Length, Repeats, On (weekly days), Ends, Save and
//! Delete, plus the "This event only" / "All events in the series" question asked before
//! saving or deleting an occurrence of a repeating event.
//!
//! The Date row starts on the day the editor was opened for (the occurrence). For "This
//! event only" it is the date of the new single event; for "All events in the series" it
//! is the new series start, and only if the owner changed it: otherwise the series keeps
//! its original start. "This event only" ignores changes to Repeats, On and Ends.
use ink_ui::{draw_form, draw_header, Canvas, Caps, Fonts, FormRow, ListRow, ListView, TextStyle, Weight, FORM_ROW_H, tr};
use k4_platform::{Key, Rect};
use revive_cal::{Date, Event, Freq, Rule, Time};
use revive_core::LocalTime;

use crate::editor::{draw_message, keyboard_area, TextInput, DELETE, DELETE_CONFIRM, DISCARD_CONFIRM, KEYBOARD_HINT, SAVE, TITLE_EMPTY};
use crate::event_choices::{format_short_date, length_label, minutes, step_length, step_start, step_until, time_label, until_label, DAY_MINUTES};

pub const NEW_EVENT: &str = "New event";
pub const EDIT_EVENT: &str = "Edit event";
pub const ALL_DAY: &str = "All day";
pub const THIS_ONLY: &str = "This event only";
pub const ALL_EVENTS: &str = "All events in the series";
pub const NEVER: &str = "Never";
const FORM_HINT: &str = "Back: discard";
const QUESTION_HINT: &str = "Back: cancel";
pub const WEEKDAY_LETTERS: &str = "M T W T F S S";


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Never,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

const REPEATS: [Repeat; 5] = [Repeat::Never, Repeat::Daily, Repeat::Weekly, Repeat::Monthly, Repeat::Yearly];

impl Repeat {
    pub fn label(self) -> &'static str {
        tr(match self {
            Repeat::Never => NEVER,
            Repeat::Daily => "Daily",
            Repeat::Weekly => "Weekly",
            Repeat::Monthly => "Monthly",
            Repeat::Yearly => "Yearly",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Title,
    Date,
    Time,
    Length,
    Repeats,
    On,
    Ends,
    Save,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Question {
    Save,
    Delete,
}

/// What the app should do after a key in the editor.
#[derive(Debug, PartialEq)]
pub enum EventOutcome {
    /// Still editing; a big change (keyboard or question opened or closed).
    Redraw,
    /// Still editing; a small change (cursor move, typed character, a choice).
    Quiet,
    Discard,
    Add(Event),
    /// Replace the whole event (a single event, or every occurrence of a series).
    UpdateAll(String, Event),
    /// Take this occurrence (uid, date) out of the series and add the event as a single one.
    UpdateOne(String, Date, Event),
    DeleteAll(String),
    DeleteOne(String, Date),
}


/// The question asked before saving or deleting an occurrence of a series.
struct Asking {
    question: Question,
    list: ListView,
}

pub struct EventEditor {
    /// The event being edited; `None` for a new one.
    original: Option<Event>,
    /// The day the editor was opened for (the occurrence, or the new event's day).
    occurrence: Date,
    pub title: String,
    pub date: Date,
    /// `None` = all day.
    start: Option<Time>,
    /// Minutes; used when `start` is set.
    length: u32,
    repeat: Repeat,
    days: [bool; 7],
    until: Option<Date>,
    field: Field,
    day_cursor: usize,
    input: TextInput,
    confirm_delete: bool,
    confirm_discard: bool,
    /// The form as it opened, to know if anything would be lost.
    before: Option<Event>,
    asking: Option<Asking>,
}

impl EventEditor {
    /// A new event on `day`: at the next full hour after `now` when `day` is `today`, else
    /// at 09:00; one hour; not repeating.
    pub fn new_event(day: Date, today: Date, now: &LocalTime) -> Self {
        let hour = if day == today { (now.hour + 1).min(23) } else { 9 };
        EventEditor {
            original: None,
            occurrence: day,
            title: String::new(),
            date: day,
            start: Some(Time { hour, minute: 0 }),
            length: 60,
            repeat: Repeat::Never,
            days: [false; 7],
            until: None,
            field: Field::Title,
            day_cursor: 0,
            input: TextInput::default(),
            confirm_delete: false,
            confirm_discard: false,
            before: None,
            asking: None,
        }
        .opened()
    }

    fn opened(mut self) -> Self {
        self.before = Some(self.form_event(self.date));
        self
    }

    /// Edit `e` as it occurs on `on`.
    pub fn edit(e: &Event, on: Date) -> Self {
        let (repeat, mut days) = match e.rule.as_ref().map(|r| &r.freq) {
            None => (Repeat::Never, [false; 7]),
            Some(Freq::Daily) => (Repeat::Daily, [false; 7]),
            Some(Freq::Weekly { days }) => (Repeat::Weekly, *days),
            Some(Freq::Monthly) => (Repeat::Monthly, [false; 7]),
            Some(Freq::Yearly) => (Repeat::Yearly, [false; 7]),
        };
        if repeat == Repeat::Weekly && !days.iter().any(|&d| d) {
            days[e.date.weekday() as usize] = true;
        }
        EventEditor {
            original: Some(e.clone()),
            title: e.summary.clone(),
            start: e.time.map(|(s, _)| s),
            length: e.time.map_or(60, |(s, end)| (minutes(end) + DAY_MINUTES - minutes(s)) % DAY_MINUTES),
            repeat,
            days,
            until: e.rule.as_ref().and_then(|r| r.until),
            ..Self::new_event(on, on, &LocalTime { year: on.year, month: on.month, day: on.day, weekday: 0, hour: 9, minute: 0 })
        }
        .opened()
    }

    pub fn is_new(&self) -> bool {
        self.original.is_none()
    }

    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// Closes the question (after a failed save, so the form and its message show).
    pub fn close_question(&mut self) {
        self.asking = None;
    }

    fn is_series(&self) -> bool {
        self.original.as_ref().is_some_and(|e| e.rule.is_some())
    }

    fn fields(&self) -> Vec<Field> {
        let mut f = vec![Field::Title, Field::Date, Field::Time];
        if self.start.is_some() {
            f.push(Field::Length);
        }
        f.push(Field::Repeats);
        if self.repeat == Repeat::Weekly {
            f.push(Field::On);
        }
        if self.repeat != Repeat::Never {
            f.push(Field::Ends);
        }
        f.push(Field::Save);
        if !self.is_new() {
            f.push(Field::Delete);
        }
        f
    }

    fn row(&self, fields: &[Field]) -> usize {
        fields.iter().position(|&f| f == self.field).unwrap_or(0)
    }

    /// Handles one key. `message` receives the line to show (cleared by the caller first).
    pub fn on_key(&mut self, key: Key, message: &mut Option<String>) -> EventOutcome {
        if self.input.is_open() {
            return if self.input.on_key(key, &mut self.title) { EventOutcome::Redraw } else { EventOutcome::Quiet };
        }
        if self.asking.is_some() {
            return self.question_key(key);
        }
        let fields = self.fields();
        let row = self.row(&fields);
        let armed = std::mem::take(&mut self.confirm_delete);
        let discard = std::mem::take(&mut self.confirm_discard);
        let dir = if key == Key::Left { -1 } else { 1 };
        match (key, self.field) {
            (Key::Back, _) if !discard && self.before.as_ref() != Some(&self.form_event(self.date)) => {
                self.confirm_discard = true;
                *message = Some(tr(DISCARD_CONFIRM).into());
            }
            (Key::Back, _) => return EventOutcome::Discard,
            (Key::Up, _) => self.field = fields[row.saturating_sub(1)],
            (Key::Down, _) => self.field = fields[(row + 1).min(fields.len() - 1)],
            (Key::Left | Key::Right, Field::Date) => {
                let next = self.date.add_days(dir as i64);
                if (1000..=9998).contains(&next.year) {
                    self.date = next;
                }
                if self.until.is_some_and(|u| u < self.date) {
                    self.until = Some(self.date.add_days(7));
                }
            }
            (Key::Left | Key::Right, Field::Time) => self.start = step_start(self.start, dir),
            (Key::Left | Key::Right, Field::Length) => self.length = step_length(self.length, dir),
            (Key::Left | Key::Right, Field::Repeats) => {
                let i = REPEATS.iter().position(|&r| r == self.repeat).unwrap_or(0) as i32 + dir;
                self.repeat = REPEATS[i.clamp(0, REPEATS.len() as i32 - 1) as usize];
                if self.repeat == Repeat::Weekly && !self.days.iter().any(|&d| d) {
                    self.days[self.date.weekday() as usize] = true;
                    self.day_cursor = self.date.weekday() as usize;
                }
            }
            (Key::Left | Key::Right, Field::On) => self.day_cursor = (self.day_cursor as i32 + dir).rem_euclid(7) as usize,
            (Key::Left | Key::Right, Field::Ends) => self.until = step_until(self.until, self.date, dir),
            (Key::Select, Field::Title) => {
                self.input.open(&self.title, Caps::First);
                return EventOutcome::Redraw;
            }
            (Key::Select, Field::On) => self.days[self.day_cursor] = !self.days[self.day_cursor],
            (Key::Select, Field::Save) if self.title.trim().is_empty() => *message = Some(tr(TITLE_EMPTY).into()),
            (Key::Select, Field::Save) if self.is_series() => return self.ask(Question::Save),
            (Key::Select, Field::Save) => {
                let e = self.form_event(self.date);
                return match &self.original {
                    None => EventOutcome::Add(e),
                    Some(o) => EventOutcome::UpdateAll(o.uid.clone(), e),
                };
            }
            (Key::Select, Field::Delete) if self.is_series() => return self.ask(Question::Delete),
            (Key::Select, Field::Delete) if armed => return EventOutcome::DeleteAll(self.uid()),
            (Key::Select, Field::Delete) => {
                self.confirm_delete = true;
                *message = Some(tr(DELETE_CONFIRM).into());
            }
            _ => {}
        }
        EventOutcome::Quiet
    }

    fn ask(&mut self, question: Question) -> EventOutcome {
        self.asking = Some(Asking { question, list: ListView::default() });
        EventOutcome::Redraw
    }

    fn uid(&self) -> String {
        self.original.as_ref().map(|e| e.uid.clone()).unwrap_or_default()
    }

    fn question_key(&mut self, key: Key) -> EventOutcome {
        let Some(asking) = &mut self.asking else { return EventOutcome::Quiet };
        let only = asking.list.selected == 0;
        let question = asking.question;
        match key {
            Key::Back => {
                self.asking = None;
                EventOutcome::Redraw
            }
            Key::Up | Key::Down => {
                asking.list.move_by(if key == Key::Up { -1 } else { 1 }, 2);
                EventOutcome::Quiet
            }
            Key::Select => {
                let (uid, on) = (self.uid(), self.occurrence);
                match (question, only) {
                    (Question::Save, true) => EventOutcome::UpdateOne(uid, on, self.single_event()),
                    (Question::Save, false) => EventOutcome::UpdateAll(uid, self.series_event()),
                    (Question::Delete, true) => EventOutcome::DeleteOne(uid, on),
                    (Question::Delete, false) => EventOutcome::DeleteAll(uid),
                }
            }
            _ => EventOutcome::Quiet,
        }
    }

    fn time(&self) -> Option<(Time, Time)> {
        self.start.map(|s| (s, s.add_minutes(self.length as i32)))
    }

    /// The form as an event starting on `date`, keeping the original's uid and exclusions.
    fn form_event(&self, date: Date) -> Event {
        let freq = match self.repeat {
            Repeat::Never => None,
            Repeat::Daily => Some(Freq::Daily),
            Repeat::Weekly => {
                let mut days = self.days;
                if !days.iter().any(|&d| d) {
                    days[date.weekday() as usize] = true;
                }
                Some(Freq::Weekly { days })
            }
            Repeat::Monthly => Some(Freq::Monthly),
            Repeat::Yearly => Some(Freq::Yearly),
        };
        Event {
            uid: self.uid(),
            summary: self.title.trim().to_string(),
            date,
            time: self.time(),
            rule: freq.map(|freq| Rule { freq, until: self.until }),
            exdates: self.original.as_ref().map(|e| e.exdates.clone()).unwrap_or_default(),
        }
    }

    /// "All events in the series": the series keeps its first day unless the Date row
    /// changed. Repeats set to Never makes one event on the Date row's day (the occurrence
    /// opened, unless moved), not on the series' first day. A weekly series whose start
    /// weekday was unticked starts on the first ticked day from its old start instead.
    fn series_event(&self) -> Event {
        if self.repeat == Repeat::Never {
            return self.form_event(self.date);
        }
        let mut start = match &self.original {
            Some(o) if self.date == self.occurrence => o.date,
            _ => return self.form_event(self.date),
        };
        if self.repeat == Repeat::Weekly && self.days.iter().any(|&d| d) {
            while !self.days[start.weekday() as usize] {
                start = start.add_days(1);
            }
        }
        self.form_event(start)
    }

    /// "This event only": a single event on the Date row's day; repeat changes are ignored.
    fn single_event(&self) -> Event {
        Event { rule: None, exdates: Vec::new(), ..self.form_event(self.date) }
    }

    fn form_rows(&self, fields: &[Field], clock_24h: bool) -> Vec<FormRow> {
        let choice = |label: &'static str, value: String| FormRow { label: tr(label).into(), value, choice: true };
        fields
            .iter()
            .map(|field| match field {
                Field::Title => FormRow { label: tr("Title").into(), value: self.title.clone(), choice: false },
                Field::Date => choice("Date", format_short_date(self.date)),
                Field::Time => choice("Time", self.start.map_or(tr(ALL_DAY).into(), |t| time_label(t, clock_24h))),
                Field::Length => choice("Length", length_label(self.length)),
                Field::Repeats => choice("Repeats", self.repeat.label().into()),
                Field::On => FormRow { label: tr("Days").into(), value: String::new(), choice: false },
                Field::Ends => choice("Ends", self.until.map_or(tr(NEVER).into(), until_label(self.date))),
                Field::Save => FormRow { label: String::new(), value: tr(SAVE).into(), choice: false },
                Field::Delete => FormRow { label: String::new(), value: tr(DELETE).into(), choice: false },
            })
            .collect()
    }

    /// Header, message strip, then the form (with the keyboard while the title is edited)
    /// or the two-row question, all inside `area`.
    pub fn draw(&self, c: &mut Canvas, f: &Fonts, area: Rect, message: Option<&str>, clock_24h: bool, darkness: u8) {
        if let Some(asking) = &self.asking {
            let title = if asking.question == Question::Save { tr(SAVE) } else { tr(DELETE) };
            let body = draw_header(c, f, area, title, tr(QUESTION_HINT), darkness);
            let body = draw_message(c, f, body, message, darkness);
            let rows = [THIS_ONLY, ALL_EVENTS].map(|t| ListRow { text: tr(t).into(), ..Default::default() });
            let mut list = asking.list;
            list.draw(c, f, body, &rows, true, darkness);
            return;
        }
        let title = if self.is_new() { tr(NEW_EVENT) } else { tr(EDIT_EVENT) };
        let hint = if self.input.is_open() { tr(KEYBOARD_HINT) } else { tr(FORM_HINT) };
        let body = draw_header(c, f, area, title, hint, darkness);
        let mut form = draw_message(c, f, body, message, darkness);
        if self.input.is_open() {
            let kb_top = keyboard_area(area).y;
            form.h = (kb_top - 8 - form.y).max(0);
        }
        let fields = self.fields();
        let row = self.row(&fields);
        draw_form(c, f, form, &self.form_rows(&fields, clock_24h), row, darkness);
        if let Some(i) = fields.iter().position(|&x| x == Field::On) {
            let r = Rect { x: form.x, y: form.y + i as i32 * FORM_ROW_H, w: form.w, h: FORM_ROW_H };
            if r.y + r.h <= form.y + form.h {
                self.draw_days(c, f, r, i == row, darkness);
            }
        }
        self.input.draw(c, f, area, darkness);
    }

    /// The seven weekday toggles of the On row: chosen days filled, the cursor underlined
    /// while the row is selected.
    fn draw_days(&self, c: &mut Canvas, f: &Fonts, r: Rect, selected: bool, darkness: u8) {
        const BOX_W: i32 = 40;
        const BOX_H: i32 = 30;
        const GAP: i32 = 10;
        let (fg, bg) = if selected { (255, 0) } else { (0, 255) };
        let x0 = r.x + 70;
        let y = r.y + 20;
        for (i, letter) in tr(WEEKDAY_LETTERS).split(' ').enumerate() {
            let b = Rect { x: x0 + i as i32 * (BOX_W + GAP), y, w: BOX_W, h: BOX_H };
            if b.x + b.w > r.x + r.w {
                break;
            }
            let on = self.days[i];
            if on {
                c.fill_rect(b, fg);
            } else {
                c.stroke_rect(b, 1, fg);
            }
            let style = TextStyle { weight: Weight::Bold, size: 18.0, grey: if on { bg } else { fg } };
            let w = f.measure(&style, letter);
            f.draw(c, &style, b.x + (BOX_W - w) / 2, b.y + 22, letter, darkness);
            if selected && i == self.day_cursor {
                c.fill_rect(Rect { x: b.x, y: b.y + BOX_H + 4, w: BOX_W, h: 3 }, fg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }
    fn t(h: u32, m: u32) -> Time {
        Time::new(h, m).unwrap()
    }

    #[test]
    fn a_late_event_ends_on_the_next_day() {
        let mut e = EventEditor::new_event(d(2026, 12, 7), d(2026, 12, 7), &LocalTime { year: 2026, month: 12, day: 7, weekday: 1, hour: 23, minute: 10 });
        assert_eq!(e.start, Some(t(23, 0)));
        e.length = 180;
        assert_eq!(e.time(), Some((t(23, 0), t(2, 0))));
        let event = Event { uid: "u".into(), summary: "Party".into(), date: d(2026, 12, 7), time: e.time(), rule: None, exdates: vec![] };
        assert_eq!(EventEditor::edit(&event, event.date).length, 180);
    }

    #[test]
    fn weekly_defaults_to_the_events_weekday() {
        let e = Event {
            uid: "u".into(),
            summary: "Gym".into(),
            date: d(2026, 12, 2),
            time: None,
            rule: Some(Rule { freq: Freq::Weekly { days: [false; 7] }, until: None }),
            exdates: vec![],
        };
        let ed = EventEditor::edit(&e, d(2026, 12, 9));
        assert_eq!(ed.days, [false, false, true, false, false, false, false]);
        assert_eq!(ed.date, d(2026, 12, 9));
    }
}
