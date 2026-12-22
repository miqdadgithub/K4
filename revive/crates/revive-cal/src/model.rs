//! What Revive keeps of an event or a task (the iCalendar subset in `ics`).

use crate::date::{Date, Time};
use crate::recur::Rule;

/// One `VEVENT`: a single or repeating, all-day or timed event (floating local time).
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    /// The first day (`DTSTART`).
    pub date: Date,
    /// `None` = all day; `(start, end)`, an end before the start being on the next day.
    pub time: Option<(Time, Time)>,
    pub rule: Option<Rule>,
    /// Days left out of the series ("this event only" edits and deletes).
    pub exdates: Vec<Date>,
}

/// One `VTODO`.
#[derive(Clone, PartialEq, Debug)]
pub struct Task {
    pub uid: String,
    pub summary: String,
    pub due: Option<Date>,
    pub done: bool,
    /// The `COMPLETED` value as read or set (UTC stamp), only written when `done`.
    pub completed_stamp: Option<String>,
}
