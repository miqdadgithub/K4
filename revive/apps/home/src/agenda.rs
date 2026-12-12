//! The calendar and task stores, loaded once and shared by the Home, Calendar and Tasks tabs.
use revive_cal::{CalendarStore, Date, TaskStore};
use revive_core::{LocalTime, Paths};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Agenda {
    pub calendar: CalendarStore,
    pub tasks: TaskStore,
    /// What could not be read at load (already printed to stderr).
    pub warnings: Vec<String>,
}

/// One agenda for the whole home screen (single-threaded).
pub type SharedAgenda = Rc<RefCell<Agenda>>;

impl Agenda {
    /// Loads `calendar.ics` and `tasks.ics` (missing files mean no data) and prints any
    /// warnings to stderr once.
    pub fn load(paths: &Paths) -> Agenda {
        let (calendar, mut warnings) = CalendarStore::load(&paths.calendar_file());
        let (tasks, task_warnings) = TaskStore::load(&paths.tasks_file());
        warnings.extend(task_warnings);
        for w in &warnings {
            eprintln!("home: {w}");
        }
        Agenda { calendar, tasks, warnings }
    }

    pub fn shared(self) -> SharedAgenda {
        Rc::new(RefCell::new(self))
    }

    /// The local date of `now`; 1 January 1970 for an impossible `LocalTime`.
    pub fn today(now: &LocalTime) -> Date {
        Date::new(now.year, now.month, now.day).unwrap_or(Date { year: 1970, month: 1, day: 1 })
    }
}
