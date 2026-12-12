//! Pure-logic calendar and task support for Revive: dates, recurrence, iCalendar, stores.

pub mod date;

pub use date::{format_month, format_short_date, month_grid, utc_stamp, Date, Time};
