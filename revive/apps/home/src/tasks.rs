//! The Tasks tab: open tasks by due date, then recently done ones; tick with Select, add
//! with the "New task" row, edit or add with Menu. Every change is saved at once.
//!
//! "Today" (for the due choice and `overdue`) comes from `set_now` (the shell calls it
//! before handing over gestures) and from every `render`.
//!
//! Cursor moves and typing answer `RedrawQuiet` (no periodic full-screen flash); opening or
//! closing the editor or keyboard and ticking answer `Redraw`. Leaving the tab keeps an
//! open editor (and what was typed) for when the owner comes back.
use ink_ui::{draw_header, ListRow, ListView, RowStyle, fill, tr};
use k4_platform::{Key, Rect};
use revive_cal::{now_unix, Date, Task};
use revive_core::{App, AppAction, Gesture, LocalTime, RenderCx};

use crate::agenda::{Agenda, SharedAgenda};
use crate::editor::{draw_message, page_rows, EditorOutcome, TaskEditor, EDIT_TASK, NEW_TASK};
use crate::event_choices::format_short_date;
use crate::menu::{action, Menu, MenuEvent, HINT};

pub const NO_TASKS: &str = "No tasks";
pub const DONE: &str = "Done";
pub const OVERDUE: &str = "overdue";
pub const READ_ONLY: &str = "tasks.ics could not be read; editing is off";
/// How many done tasks are listed under "Done".
const DONE_SHOWN: usize = 20;

#[derive(Clone, Debug, PartialEq)]
enum Row {
    New,
    Task { uid: String, done: bool },
    /// "No tasks" or the "Done" divider; the cursor skips it.
    Note,
}

pub struct TasksApp {
    agenda: SharedAgenda,
    list: ListView,
    /// Rows per page at the last render.
    page: usize,
    focused: bool,
    today: Date,
    editor: Option<TaskEditor>,
    menu: Option<Menu>,
    message: Option<String>,
}

fn could_not_save(e: std::io::Error) -> String {
    fill("Could not save: {1}", &[&e])
}

impl TasksApp {
    pub fn new(agenda: SharedAgenda) -> Self {
        TasksApp {
            agenda,
            list: ListView::default(),
            page: 1,
            focused: false,
            today: Date { year: 1970, month: 1, day: 1 },
            editor: None,
            menu: None,
            message: None,
        }
    }

    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    /// The task under the cursor; `None` on "New task".
    pub fn selected_uid(&self) -> Option<String> {
        match self.rows().0.get(self.list.selected) {
            Some(Row::Task { uid, .. }) => Some(uid.clone()),
            _ => None,
        }
    }

    /// The line shown under the header: the last error or prompt, else the read-only notice.
    pub fn message(&self) -> Option<&str> {
        match &self.message {
            Some(m) => Some(m),
            None if self.agenda.borrow().tasks.read_only().is_some() => Some(tr(READ_ONLY)),
            None => None,
        }
    }

    fn read_only(&self) -> bool {
        self.agenda.borrow().tasks.read_only().is_some()
    }

    fn rows(&self) -> (Vec<Row>, Vec<ListRow>) {
        let agenda = self.agenda.borrow();
        let mut rows = vec![Row::New];
        let mut shown = vec![ListRow { text: tr(NEW_TASK).into(), ..Default::default() }];
        let open = agenda.tasks.open_sorted();
        if open.is_empty() {
            rows.push(Row::Note);
            shown.push(ListRow { text: tr(NO_TASKS).into(), muted: true, style: RowStyle::Note, ..Default::default() });
        }
        for t in open {
            let detail = t.due.map(|d| if d < self.today { tr(OVERDUE).to_string() } else { format_short_date(d) });
            rows.push(Row::Task { uid: t.uid.clone(), done: false });
            shown.push(ListRow { text: t.summary.clone(), detail, checkbox: Some(false), ..Default::default() });
        }
        let done = agenda.tasks.recently_done(DONE_SHOWN);
        if !done.is_empty() {
            rows.push(Row::Note);
            shown.push(ListRow { text: tr(DONE).into(), style: RowStyle::Heading, ..Default::default() });
        }
        for t in done {
            rows.push(Row::Task { uid: t.uid.clone(), done: true });
            shown.push(ListRow { text: t.summary.clone(), checkbox: Some(true), muted: true, ..Default::default() });
        }
        (rows, shown)
    }

    /// Moves the cursor `delta` rows (skipping notes); false if it could not move.
    fn step(&mut self, delta: i32, rows: &[Row]) -> bool {
        let mut i = self.list.selected as i64 + delta as i64;
        while i >= 0 && (i as usize) < rows.len() {
            if rows[i as usize] != Row::Note {
                self.list.selected = i as usize;
                return true;
            }
            i += delta.signum() as i64;
        }
        false
    }

    /// Puts the cursor on `uid` if listed, else on a selectable row near where it was.
    fn settle(&mut self, uid: Option<&str>) {
        let (rows, _) = self.rows();
        if let Some(i) = uid.and_then(|u| rows.iter().position(|r| matches!(r, Row::Task { uid, .. } if uid == u))) {
            self.list.selected = i;
            return;
        }
        self.list.selected = self.list.selected.min(rows.len() - 1);
        if rows[self.list.selected] == Row::Note && !self.step(1, &rows) {
            self.step(-1, &rows);
        }
    }

    fn page_by(&mut self, pages: i32) -> AppAction {
        let (rows, _) = self.rows();
        let before = self.list.selected;
        self.list.page(pages, rows.len(), self.page);
        if rows[self.list.selected] == Row::Note && !self.step(pages.signum(), &rows) {
            self.step(-pages.signum(), &rows);
        }
        if self.list.selected == before { AppAction::None } else { AppAction::RedrawQuiet }
    }

    fn open_editor(&mut self, editor: TaskEditor) -> AppAction {
        if self.read_only() {
            self.message = Some(tr(READ_ONLY).into());
        } else {
            self.editor = Some(editor);
        }
        AppAction::Redraw
    }

    fn toggle(&mut self, uid: &str, done: bool) -> AppAction {
        if self.read_only() {
            self.message = Some(tr(READ_ONLY).into());
            return AppAction::Redraw;
        }
        let r = self.agenda.borrow_mut().tasks.set_done(uid, !done, now_unix());
        match r {
            Err(e) => {
                self.message = Some(could_not_save(e));
                self.settle(Some(uid));
            }
            // Unticked: follow the task back into the open list.
            Ok(()) if done => self.settle(Some(uid)),
            // Ticked: stay in the open list on the task that moved up into this row, or
            // the one above it if this was the last open task.
            Ok(()) => {
                let (rows, _) = self.rows();
                let i = self.list.selected.min(rows.len() - 1);
                self.list.selected = match rows[i] {
                    Row::Task { done: false, .. } => i,
                    _ => i.saturating_sub(1),
                };
                self.settle(None);
            }
        }
        AppAction::Redraw
    }

    fn list_key(&mut self, key: Key) -> AppAction {
        // The list may have shrunk since the last render (a file copied in, a failed save).
        self.settle(None);
        let (rows, _) = self.rows();
        let current = rows[self.list.selected].clone();
        match key {
            Key::Up | Key::Down => {
                if self.step(if key == Key::Up { -1 } else { 1 }, &rows) { AppAction::RedrawQuiet } else { AppAction::None }
            }
            Key::LeftNext | Key::RightNext => self.page_by(1),
            Key::LeftPrev | Key::RightPrev => self.page_by(-1),
            Key::Menu => {
                self.menu = Some(Menu::default());
                AppAction::Redraw
            }
            Key::Select => match current {
                Row::New => self.open_editor(TaskEditor::new_task()),
                Row::Task { uid, done } => self.toggle(&uid, done),
                Row::Note => AppAction::None,
            },
            // Back, Home and the rest are the layout's.
            _ => AppAction::None,
        }
    }

    /// On a task: edit it first, for it is what the cursor is on.
    fn menu_rows(&self) -> Vec<ListRow> {
        let new = action(NEW_TASK);
        if self.selected_uid().is_some() { vec![action(EDIT_TASK), new] } else { vec![new] }
    }

    fn menu_key(&mut self, mut menu: Menu, key: Key) -> AppAction {
        let rows = self.menu_rows();
        let event = menu.on_key(key, rows.len());
        self.menu = matches!(event, MenuEvent::Moved | MenuEvent::None).then_some(menu);
        match event {
            MenuEvent::Moved => AppAction::RedrawQuiet,
            MenuEvent::None => AppAction::None,
            MenuEvent::Closed => AppAction::Redraw,
            MenuEvent::Chosen(i) if i + 1 == rows.len() => self.open_editor(TaskEditor::new_task()),
            MenuEvent::Chosen(_) => {
                let uid = self.selected_uid();
                let task = self.agenda.borrow().tasks.tasks().iter().find(|t| Some(&t.uid) == uid.as_ref()).cloned();
                match task {
                    Some(t) => self.open_editor(TaskEditor::edit(&t)),
                    None => AppAction::Redraw,
                }
            }
        }
    }

    fn editor_key(&mut self, key: Key) -> AppAction {
        let Some(editor) = &mut self.editor else { return AppAction::None };
        let mut message = None;
        let outcome = editor.on_key(key, self.today, &mut message);
        self.message = message;
        let result = match outcome {
            EditorOutcome::Redraw => return AppAction::Redraw,
            EditorOutcome::Quiet => return AppAction::RedrawQuiet,
            EditorOutcome::Discard => {
                self.editor = None;
                return AppAction::Redraw;
            }
            EditorOutcome::Save(t) => self.save(t),
            EditorOutcome::Delete(uid) => self.agenda.borrow_mut().tasks.delete(&uid).map(|_| None),
        };
        match result {
            Ok(uid) => {
                self.editor = None;
                self.settle(uid.as_deref());
            }
            // Stay in the editor with what was typed.
            Err(e) => self.message = Some(could_not_save(e)),
        }
        AppAction::Redraw
    }

    /// Adds or updates `t`; returns its uid.
    fn save(&mut self, t: Task) -> std::io::Result<Option<String>> {
        let mut agenda = self.agenda.borrow_mut();
        let tasks = &mut agenda.tasks;
        if t.uid.is_empty() {
            tasks.add(t).map(Some)
        } else {
            let uid = t.uid.clone();
            tasks.update(t).map(|_| Some(uid))
        }
    }
}

impl App for TasksApp {
    fn id(&self) -> &str {
        "tasks"
    }

    fn title(&self) -> &str {
        tr("Tasks")
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        self.today = Agenda::today(&cx.now);
        let dark = cx.settings.text_darkness;
        let message = self.message().map(str::to_string);
        if let Some(editor) = &self.editor {
            editor.draw(cx.canvas, cx.fonts, area, self.today, message.as_deref(), dark);
            return;
        }
        let hint = self.list.page_hint(self.rows().0.len(), page_rows(area), tr(HINT));
        let body = draw_header(cx.canvas, cx.fonts, area, tr("Tasks"), &hint, dark);
        let body = draw_message(cx.canvas, cx.fonts, body, message.as_deref(), dark);
        let (_, shown) = self.rows();
        self.page = ListView::visible(body);
        self.list.draw(cx.canvas, cx.fonts, body, &shown, self.focused && self.menu.is_none(), dark);
        if let Some(menu) = &self.menu {
            menu.draw(cx.canvas, cx.fonts, body, &self.menu_rows(), dark);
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
        // Keys the layout acts on keep `None`; its own redraw clears the message.
        let layout_key = matches!(key, Key::Back | Key::Up);
        match self.list_key(key) {
            AppAction::None if had_message && !layout_key => AppAction::Redraw,
            a => a,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    fn set_now(&mut self, now: &LocalTime) {
        self.today = Agenda::today(now);
    }

    /// Losing focus (Home, another tab) keeps the list position and any open editor; only
    /// a passing message is dropped.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.menu = None;
            self.message = None;
        }
    }
}
