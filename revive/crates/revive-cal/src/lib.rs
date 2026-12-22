//! Pure-logic calendar and task support for Revive: dates, recurrence, iCalendar, stores.

pub mod date;
pub mod ics;
pub mod import;
pub mod model;
pub mod recur;
pub mod store;

pub use date::{format_month, format_short_date, month_grid, now_unix, utc_stamp, Date, Time};
pub use recur::{occurrences_between, occurs_on, Freq, Rule};
pub use ics::{escape_text, fold_line, parse_events, parse_tasks, unescape_text, write_events, write_tasks, Parsed};
pub use import::import_events;
pub use model::{Event, Task};
pub use store::{new_uid, save_file, sort_day, CalendarStore, Occurrence, TaskStore};
