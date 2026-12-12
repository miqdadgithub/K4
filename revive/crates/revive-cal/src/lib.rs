//! Pure-logic calendar and task support for Revive: dates, recurrence, iCalendar, stores.

pub mod date;
pub mod recur;

pub use date::{format_month, format_short_date, month_grid, utc_stamp, Date, Time};
pub use recur::{occurrences_between, occurs_on, Freq, Rule};
