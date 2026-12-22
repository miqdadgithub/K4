//! Editor plumbing shared by the Tasks (and later Calendar) editors: the on-screen keyboard
//! for a text field, the date choice row, the one-line message strip, delete confirmation,
//! and the task editor itself.
use ink_ui::{draw_form, draw_header, Canvas, Caps, Fonts, FormRow, Keyboard, KeyboardEvent, ListView, TextStyle, Weight, HEADER_H, KEYBOARD_H, MARGIN, fill, tr};
use k4_platform::{Key, Rect};
use revive_cal::{Date, Task};

use crate::event_choices::format_short_date;

pub const DELETE_CONFIRM: &str = "Delete? Select again to confirm";
pub const TITLE_EMPTY: &str = "Title is empty";
pub const SAVE: &str = "Save";
pub const DELETE: &str = "Delete";
pub const NEW_TASK: &str = "New task";
pub const EDIT_TASK: &str = "Edit task";
const FORM_HINT: &str = "Back: discard";
pub const KEYBOARD_HINT: &str = "Page: space, delete · Menu: done";
/// Shown on the first Back in a form or keyboard with something to lose.
pub const DISCARD_CONFIRM: &str = "Not saved. Back again: throw it away";

/// Height of the message strip under a header.
pub const MESSAGE_H: i32 = 36;
/// Space between the keyboard and the bottom of the content area.
const KEYBOARD_BOTTOM_PAD: i32 = 12;

/// Where the keyboard goes: full width less the side margins, at the bottom of `content`.
pub fn keyboard_area(content: Rect) -> Rect {
    Rect {
        x: content.x + MARGIN,
        y: content.y + content.h - KEYBOARD_H - KEYBOARD_BOTTOM_PAD,
        w: content.w - 2 * MARGIN,
        h: KEYBOARD_H,
    }
}

/// One line of text (bold, black) at the top of `area`; returns the area below it.
/// Without a message nothing is drawn and `area` is returned unchanged.
pub fn draw_message(c: &mut Canvas, f: &Fonts, area: Rect, message: Option<&str>, darkness: u8) -> Rect {
    let Some(msg) = message else { return area };
    let strip = Rect { h: MESSAGE_H.min(area.h.max(0)), ..area };
    c.fill_rect(strip, 255);
    let style = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
    if strip.h == MESSAGE_H {
        f.draw_fit(c, &style, area.x + MARGIN, area.y + 25, area.w - 2 * MARGIN, msg, darkness);
    }
    Rect { y: area.y + strip.h, h: area.h - strip.h, ..area }
}

/// `None`, `Today · Fri 11 Dec`, `Tomorrow · Sat 12 Dec`, or `Mon 14 Dec`.
pub fn due_label(due: Option<Date>, today: Date) -> String {
    match due {
        None => tr("None").into(),
        Some(d) if d == today => fill("Today · {1}", &[&format_short_date(d)]),
        Some(d) if d == today.add_days(1) => fill("Tomorrow · {1}", &[&format_short_date(d)]),
        Some(d) => format_short_date(d),
    }
}

/// The due choice: `None` ↔ today ↔ tomorrow ↔ one day at a time after that. Right from
/// `None` is today; Left from today (or any earlier day) is `None`; Left from `None` stays.
/// A date in the past moves a day at a time towards today with Right.
pub fn step_due(due: Option<Date>, today: Date, delta: i32) -> Option<Date> {
    match (due, delta.signum()) {
        (None, 1) => Some(today),
        (None, _) => None,
        (Some(d), -1) if d <= today => None,
        (Some(d), s) => {
            let next = d.add_days(s as i64);
            // Stay inside the years the stores accept.
            Some(if (1000..=9998).contains(&next.year) { next } else { d })
        }
    }
}

/// Rows on one page of a list under the header of `area`.
pub fn page_rows(area: Rect) -> usize {
    ListView::visible(Rect { h: area.h - HEADER_H, ..area })
}

/// A text field edited with the on-screen keyboard while it is open.
#[derive(Default)]
pub struct TextInput {
    keyboard: Option<Keyboard>,
    /// The text it opened with.
    before: String,
    /// Back was pressed once with changed text.
    asking: bool,
}

impl TextInput {
    pub fn open(&mut self, text: &str, caps: Caps) {
        let keyboard = Keyboard::with_caps(text, caps);
        self.before = keyboard.text.clone();
        self.asking = false;
        self.keyboard = Some(keyboard);
    }

    pub fn is_open(&self) -> bool {
        self.keyboard.is_some()
    }

    /// Feeds a key to the open keyboard. Done (Menu) stores the text into `target` and
    /// closes; Cancel (Back) closes and leaves `target` as it was, asking first if the text
    /// changed. Returns true if the
    /// keyboard closed (a big screen change) rather than just moved or typed.
    pub fn on_key(&mut self, key: Key, target: &mut String) -> bool {
        let Some(kb) = &mut self.keyboard else { return false };
        let asked = std::mem::take(&mut self.asking);
        match kb.on_key(key) {
            KeyboardEvent::Cancel if !asked && kb.text != self.before => {
                self.asking = true;
                false
            }
            KeyboardEvent::Done => {
                *target = kb.text.clone();
                self.keyboard = None;
                true
            }
            KeyboardEvent::Cancel => {
                self.keyboard = None;
                true
            }
            KeyboardEvent::Changed | KeyboardEvent::None => false,
        }
    }

    /// Draws the keyboard (if open) at `keyboard_area(content)`.
    pub fn draw(&self, c: &mut Canvas, f: &Fonts, content: Rect, darkness: u8) {
        if let Some(kb) = &self.keyboard {
            let area = keyboard_area(content);
            kb.draw(c, f, area, darkness);
            if self.asking {
                let strip = Rect { x: content.x, y: area.y - MESSAGE_H, w: content.w, h: MESSAGE_H };
                draw_message(c, f, strip, Some(tr(DISCARD_CONFIRM)), darkness);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Title,
    Due,
    Save,
    Delete,
}

/// What the app should do after a key in the editor.
#[derive(Debug, PartialEq)]
pub enum EditorOutcome {
    /// Still editing; the screen changed a lot (keyboard opened or closed).
    Redraw,
    /// Still editing; a small change (cursor move, typed character, a choice, a prompt).
    Quiet,
    Discard,
    /// Add (empty uid) or update this task.
    Save(Task),
    Delete(String),
}

/// The task form: Title, Due, Save, and Delete for an existing task.
pub struct TaskEditor {
    /// The task being edited; `None` for a new one.
    original: Option<Task>,
    pub title: String,
    pub due: Option<Date>,
    row: usize,
    input: TextInput,
    confirm_delete: bool,
    confirm_discard: bool,
}

impl TaskEditor {
    pub fn new_task() -> Self {
        TaskEditor { original: None, title: String::new(), due: None, row: 0, input: TextInput::default(), confirm_delete: false, confirm_discard: false }
    }

    pub fn edit(t: &Task) -> Self {
        TaskEditor { original: Some(t.clone()), title: t.summary.clone(), due: t.due, ..Self::new_task() }
    }

    pub fn is_new(&self) -> bool {
        self.original.is_none()
    }

    fn changed(&self) -> bool {
        let (title, due) = self.original.as_ref().map_or(("", None), |t| (t.summary.as_str(), t.due));
        self.title != title || self.due != due
    }

    fn fields(&self) -> &'static [Field] {
        if self.is_new() {
            &[Field::Title, Field::Due, Field::Save]
        } else {
            &[Field::Title, Field::Due, Field::Save, Field::Delete]
        }
    }

    /// Handles one key. `message` receives the line to show (cleared by the caller first).
    pub fn on_key(&mut self, key: Key, today: Date, message: &mut Option<String>) -> EditorOutcome {
        if self.input.is_open() {
            return if self.input.on_key(key, &mut self.title) { EditorOutcome::Redraw } else { EditorOutcome::Quiet };
        }
        let fields = self.fields();
        let field = fields[self.row.min(fields.len() - 1)];
        let armed = std::mem::take(&mut self.confirm_delete);
        let discard = std::mem::take(&mut self.confirm_discard);
        match key {
            Key::Back if self.changed() && !discard => {
                self.confirm_discard = true;
                *message = Some(tr(DISCARD_CONFIRM).into());
            }
            Key::Back => return EditorOutcome::Discard,
            Key::Up => self.row = self.row.saturating_sub(1),
            Key::Down => self.row = (self.row + 1).min(fields.len() - 1),
            Key::Left | Key::Right if field == Field::Due => {
                self.due = step_due(self.due, today, if key == Key::Left { -1 } else { 1 });
            }
            Key::Select => match field {
                Field::Title => {
                    self.input.open(&self.title, Caps::First);
                    return EditorOutcome::Redraw;
                }
                Field::Due => {}
                Field::Save if self.title.trim().is_empty() => *message = Some(tr(TITLE_EMPTY).into()),
                Field::Save => return EditorOutcome::Save(self.task()),
                Field::Delete if armed => {
                    return EditorOutcome::Delete(self.original.as_ref().map(|t| t.uid.clone()).unwrap_or_default());
                }
                Field::Delete => {
                    self.confirm_delete = true;
                    *message = Some(tr(DELETE_CONFIRM).into());
                }
            },
            _ => {}
        }
        EditorOutcome::Quiet
    }

    /// The task to save: the original with the new title and due date, or a new open task.
    fn task(&self) -> Task {
        let mut t = self.original.clone().unwrap_or(Task {
            uid: String::new(),
            summary: String::new(),
            due: None,
            done: false,
            completed_stamp: None,
        });
        t.summary = self.title.trim().to_string();
        t.due = self.due;
        t
    }

    /// Header, message strip, the form, and the keyboard while the title is edited, all
    /// inside `area`.
    pub fn draw(&self, c: &mut Canvas, f: &Fonts, area: Rect, today: Date, message: Option<&str>, darkness: u8) {
        let title = if self.is_new() { tr(NEW_TASK) } else { tr(EDIT_TASK) };
        let hint = if self.input.is_open() { tr(KEYBOARD_HINT) } else { tr(FORM_HINT) };
        let body = draw_header(c, f, area, title, hint, darkness);
        let mut form = draw_message(c, f, body, message, darkness);
        if self.input.is_open() {
            let kb_top = keyboard_area(area).y;
            form.h = (kb_top - 8 - form.y).max(0);
        }
        let rows: Vec<FormRow> = self
            .fields()
            .iter()
            .map(|field| match field {
                Field::Title => FormRow { label: tr("Title").into(), value: self.title.clone(), choice: false },
                Field::Due => FormRow { label: tr("Due").into(), value: due_label(self.due, today), choice: true },
                Field::Save => FormRow { label: String::new(), value: tr(SAVE).into(), choice: false },
                Field::Delete => FormRow { label: String::new(), value: tr(DELETE).into(), choice: false },
            })
            .collect();
        draw_form(c, f, form, &rows, self.row, darkness);
        self.input.draw(c, f, area, darkness);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn due_steps() {
        let today = d(2026, 12, 11);
        assert_eq!(step_due(None, today, -1), None);
        assert_eq!(step_due(None, today, 1), Some(today));
        assert_eq!(step_due(Some(today), today, -1), None);
        assert_eq!(step_due(Some(today), today, 1), Some(d(2026, 12, 12)));
        assert_eq!(step_due(Some(d(2026, 12, 13)), today, -1), Some(d(2026, 12, 12)));
        assert_eq!(step_due(Some(d(2026, 12, 1)), today, -1), None);
        assert_eq!(step_due(Some(d(2026, 12, 1)), today, 1), Some(d(2026, 12, 2)));
        assert_eq!(step_due(Some(d(9998, 12, 31)), today, 1), Some(d(9998, 12, 31)));
    }

    #[test]
    fn due_labels() {
        let today = d(2026, 12, 11);
        assert_eq!(due_label(None, today), "None");
        assert_eq!(due_label(Some(today), today), "Today · Fri 11 Dec");
        assert_eq!(due_label(Some(d(2026, 12, 12)), today), "Tomorrow · Sat 12 Dec");
        assert_eq!(due_label(Some(d(2026, 12, 14)), today), "Mon 14 Dec");
    }

    #[test]
    fn keyboard_back_keeps_title_and_done_sets_it() {
        let mut e = TaskEditor::edit(&Task { uid: "u".into(), summary: "bread".into(), due: None, done: false, completed_stamp: None });
        let today = d(2026, 12, 11);
        let mut msg = None;
        e.on_key(Key::Select, today, &mut msg);
        e.on_key(Key::Select, today, &mut msg); // types 'q'
        assert_eq!(e.on_key(Key::Back, today, &mut msg), EditorOutcome::Quiet, "asks first");
        assert_eq!(e.on_key(Key::Back, today, &mut msg), EditorOutcome::Redraw);
        assert_eq!(e.title, "bread");
        // Nothing changed: Back leaves at once.
        e.on_key(Key::Select, today, &mut msg);
        assert_eq!(e.on_key(Key::Back, today, &mut msg), EditorOutcome::Redraw);
        e.on_key(Key::Select, today, &mut msg);
        e.on_key(Key::Select, today, &mut msg);
        e.on_key(Key::Menu, today, &mut msg);
        assert_eq!(e.title, "breadq");
        // Any other key disarms a pending delete.
        for k in [Key::Down, Key::Down, Key::Down, Key::Select, Key::Up, Key::Down, Key::Select] {
            assert_eq!(e.on_key(k, today, &mut msg), EditorOutcome::Quiet);
        }
        assert_eq!(e.on_key(Key::Select, today, &mut msg), EditorOutcome::Delete("u".into()));
    }

    #[test]
    fn leaving_a_changed_form_asks_first() {
        let today = d(2026, 12, 11);
        let mut msg = None;
        assert_eq!(TaskEditor::new_task().on_key(Key::Back, today, &mut msg), EditorOutcome::Discard);
        let mut e = TaskEditor::new_task();
        press_all(&mut e, &[Key::Down, Key::Right, Key::Back], today, &mut msg);
        assert_eq!(msg.as_deref(), Some(DISCARD_CONFIRM));
        // Any other key takes it back.
        press_all(&mut e, &[Key::Up, Key::Back], today, &mut msg);
        assert_eq!(e.on_key(Key::Back, today, &mut msg), EditorOutcome::Discard);
    }

    fn press_all(e: &mut TaskEditor, keys: &[Key], today: Date, msg: &mut Option<String>) {
        for &k in keys {
            assert_eq!(e.on_key(k, today, msg), EditorOutcome::Quiet);
        }
    }

    #[test]
    fn save_keeps_done_state_of_existing_task() {
        let t = Task { uid: "u".into(), summary: "x".into(), due: None, done: true, completed_stamp: Some("20261211T000000Z".into()) };
        let mut e = TaskEditor::edit(&t);
        let mut msg = None;
        let today = d(2026, 12, 11);
        e.on_key(Key::Down, today, &mut msg);
        e.on_key(Key::Right, today, &mut msg);
        e.on_key(Key::Down, today, &mut msg);
        match e.on_key(Key::Select, today, &mut msg) {
            EditorOutcome::Save(s) => assert_eq!(s, Task { due: Some(today), ..t }),
            o => panic!("{o:?}"),
        }
    }
}
