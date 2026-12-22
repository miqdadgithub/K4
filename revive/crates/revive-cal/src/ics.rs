//! iCalendar (RFC 5545) reading and writing for Revive's subset: `VEVENT`s with floating
//! local times or all-day dates, simple `RRULE`s and `EXDATE`s, and `VTODO`s with an
//! optional due date and a done flag.
//!
//! Reading never panics and never drops a component it cannot represent:
//! - A `VEVENT` (for events) or `VTODO` (for tasks) that lacks `UID` or (events) `DTSTART`,
//!   or uses anything outside the subset (time zones, UTC times, multi-day or missing
//!   timed ends, `DURATION`, `RDATE`, `EXRULE`, `RECURRENCE-ID`, `RRULE` parts other than
//!   `FREQ`/`BYDAY`(weekly)/`UNTIL`/`INTERVAL=1`/`WKST`, `DUE` with a time, other
//!   `STATUS`es, a line that is not a property), every other component (`VTIMEZONE`,
//!   `VJOURNAL`, the other kind of item, …) and calendar-level lines other than
//!   `VERSION`/`PRODID`/`CALSCALE` go to `kept`, verbatim (unfolded lines, refolded on
//!   write), with one warning each.
//! - Unknown properties and nested components (e.g. `VALARM`) of an otherwise usable
//!   item are ignored and NOT preserved on the next write. So are `DTSTAMP`, an
//!   `INTERVAL=1`/`WKST` in a rule, and the seconds of a time.
//! - A component cut off (by the end of the file, a `VCALENDAR` line or the `BEGIN` of
//!   another top-level component) gets its `END:` added. Without nested parts it is read
//!   if usable (with a warning); with nested parts its structure is unreliable, so it is
//!   always kept, and stays kept after a save.
//! - Dates must have a four-digit year (1000..=9999). `UNTIL` may be a date or a date-time
//!   (floating or UTC); only its date counts.
//!
//! Writing produces exactly the shape in the plan's Global Constraints: CRLF, lines folded
//! at 75 octets, text escaped, `DTSTAMP` = `now` for every component, kept blocks first.
//! Items with a date outside years 1000..=9999 cannot be written and are skipped (the
//! store validates input; this only keeps the file readable).

pub(crate) mod lines;
pub(crate) mod values;
#[cfg(test)]
mod tests;

pub use lines::{escape_text, fold_line, unescape_text};

use crate::date::utc_stamp;
use crate::model::{Event, Task};
use crate::recur::Freq;
use lines::{has_nested, pieces, properties, unfold, ContentLine, Piece};
use values::{check_params, parse_rrule, when, when_value, year_ok, When, DAY_CODES};

/// The result of reading a file.
#[derive(Clone, PartialEq, Debug)]
pub struct Parsed<T> {
    pub items: Vec<T>,
    /// Verbatim blocks (CRLF-terminated unfolded lines) Revive could not use.
    pub kept: Vec<String>,
    /// One line per kept or damaged block, for the log.
    pub warnings: Vec<String>,
}

pub fn parse_events(text: &str) -> Parsed<Event> {
    parse_with(text, "VEVENT", event_from)
}

pub fn parse_tasks(text: &str) -> Parsed<Task> {
    parse_with(text, "VTODO", task_from)
}

pub fn write_events(events: &[Event], kept: &[String], now_unix: i64) -> String {
    let stamp = utc_stamp(now_unix);
    let mut out = begin_calendar(kept);
    for e in events.iter().filter(|e| event_writable(e)) {
        write_event(&mut out, e, &stamp);
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

pub fn write_tasks(tasks: &[Task], kept: &[String], now_unix: i64) -> String {
    let stamp = utc_stamp(now_unix);
    let mut out = begin_calendar(kept);
    for t in tasks.iter().filter(|t| t.due.is_none_or(year_ok)) {
        write_task(&mut out, t, &stamp);
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

// ---------------------------------------------------------------- reading

fn parse_with<T>(text: &str, want: &str, convert: fn(&[ContentLine]) -> Result<T, String>) -> Parsed<T> {
    let mut parsed = Parsed { items: Vec::new(), kept: Vec::new(), warnings: Vec::new() };
    for piece in pieces(unfold(text)) {
        match piece {
            Piece::Line(line) => {
                let name = lines::parse_line(&line).map(|cl| cl.name);
                if matches!(name.as_deref(), Some("VERSION" | "PRODID" | "CALSCALE")) {
                    continue;
                }
                parsed.warnings.push(format!("kept a line outside any item: {}", short(&line)));
                parsed.kept.push(line + "\r\n");
            }
            Piece::StrayEnd(line) => parsed.warnings.push(format!("ignored a stray {}", short(&line))),
            Piece::Block { name, lines, complete } => {
                let result = if !complete && has_nested(&lines) {
                    // Its structure is broken; reading it could hide part of the file.
                    Err("damaged nesting (missing END lines)".to_string())
                } else if name == want {
                    properties(&lines).and_then(|props| convert(&props))
                } else {
                    Err(format!("{} is not supported", short(&name)))
                };
                match result {
                    Ok(item) => {
                        if !complete {
                            parsed.warnings.push(format!("read a damaged {want} (missing END lines)"));
                        }
                        parsed.items.push(item);
                    }
                    Err(why) => {
                        let uid = uid_of(&lines).map(|u| format!(" {}", short(&u))).unwrap_or_default();
                        parsed.warnings.push(format!("kept {}{uid}: {why}", short(&name)));
                        let mut block = lines.join("\r\n");
                        block.push_str("\r\n");
                        parsed.kept.push(block);
                    }
                }
            }
        }
    }
    parsed
}

/// At most 40 characters, for warnings.
fn short(s: &str) -> String {
    match s.char_indices().nth(40) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

fn uid_of(block: &[String]) -> Option<String> {
    block.iter().filter_map(|l| lines::parse_line(l)).find(|cl| cl.name == "UID").map(|cl| cl.value.to_string())
}

/// Store `p` in `slot`, refusing a second occurrence.
fn once<'a>(slot: &mut Option<&'a ContentLine<'a>>, p: &'a ContentLine<'a>) -> Result<(), String> {
    if slot.replace(p).is_some() {
        return Err(format!("more than one {}", p.name));
    }
    Ok(())
}

/// Properties whose meaning Revive cannot represent on any item.
fn refuse(name: &str) -> Result<(), String> {
    match name {
        "DURATION" | "RDATE" | "EXRULE" | "RECURRENCE-ID" => Err(format!("uses {name}")),
        _ => Ok(()),
    }
}

fn event_from(props: &[ContentLine]) -> Result<Event, String> {
    let (mut uid, mut summary, mut start, mut end, mut rrule) = (None, None, None, None, None);
    let mut exdates = Vec::new();
    for p in props {
        refuse(&p.name)?;
        match p.name.as_str() {
            "UID" => once(&mut uid, p)?,
            "SUMMARY" => once(&mut summary, p)?,
            "DTSTART" => once(&mut start, p)?,
            "DTEND" => once(&mut end, p)?,
            "RRULE" => once(&mut rrule, p)?,
            "EXDATE" => exdates.push(p),
            _ => {}
        }
    }
    let uid = uid.filter(|u| !u.value.trim().is_empty()).ok_or("no UID")?;
    let start = when(start.ok_or("no DTSTART")?)?;
    let (date, time) = match start {
        When::Day(date) => {
            match end.map(when).transpose()? {
                None => {}
                Some(When::Day(e)) if e == date.add_days(1) => {}
                Some(_) => return Err("DTEND is not the next day".into()),
            }
            (date, None)
        }
        When::At(date, from) => match end.map(when).transpose()? {
            // An end before the start is on the next day.
            Some(When::At(e, to)) if e == if to >= from { date } else { date.add_days(1) } => (date, Some((from, to))),
            _ => return Err("DTEND is not within a day".into()),
        },
    };
    let rule = rrule.map(|p| parse_rrule(p.value)).transpose()?;
    let mut ex = Vec::new();
    for p in exdates {
        check_params(p)?;
        for v in p.value.split(',') {
            ex.push(match when_value(v.trim(), p)? {
                When::Day(d) | When::At(d, _) => d,
            });
        }
    }
    Ok(Event {
        uid: unescape_text(uid.value),
        summary: summary.map_or_else(String::new, |s| unescape_text(s.value)),
        date,
        time,
        rule,
        exdates: ex,
    })
}

fn task_from(props: &[ContentLine]) -> Result<Task, String> {
    let (mut uid, mut summary, mut due, mut status, mut completed) = (None, None, None, None, None);
    for p in props {
        refuse(&p.name)?;
        match p.name.as_str() {
            "UID" => once(&mut uid, p)?,
            "SUMMARY" => once(&mut summary, p)?,
            "DUE" => once(&mut due, p)?,
            "STATUS" => once(&mut status, p)?,
            "COMPLETED" => once(&mut completed, p)?,
            "RRULE" | "EXDATE" => return Err(format!("uses {}", p.name)),
            _ => {}
        }
    }
    let uid = uid.filter(|u| !u.value.trim().is_empty()).ok_or("no UID")?;
    let due = match due.map(when).transpose()? {
        None => None,
        Some(When::Day(d)) => Some(d),
        Some(When::At(..)) => return Err("DUE has a time".into()),
    };
    let done = match status.map(|s| s.value.trim().to_ascii_uppercase()).as_deref() {
        None | Some("NEEDS-ACTION") => false,
        Some("COMPLETED") => true,
        Some(_) => return Err("unsupported STATUS".into()),
    };
    Ok(Task {
        uid: unescape_text(uid.value),
        summary: summary.map_or_else(String::new, |s| unescape_text(s.value)),
        due,
        done,
        completed_stamp: if done { completed.map(|c| c.value.to_string()) } else { None },
    })
}

// ---------------------------------------------------------------- writing

fn begin_calendar(kept: &[String]) -> String {
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//REVIVE//Revive v2//EN\r\n");
    for block in kept {
        for line in unfold(block) {
            out.push_str(&fold_line(&line));
        }
    }
    out
}

fn event_writable(e: &Event) -> bool {
    year_ok(e.date)
        && year_ok(e.date.add_days(1))
        && e.rule.as_ref().and_then(|r| r.until).is_none_or(year_ok)
        && e.exdates.iter().all(|d| year_ok(*d))
}

fn put(out: &mut String, line: &str) {
    out.push_str(&fold_line(line));
}

fn write_event(out: &mut String, e: &Event, stamp: &str) {
    put(out, "BEGIN:VEVENT");
    put(out, &format!("UID:{}", escape_text(&e.uid)));
    put(out, &format!("DTSTAMP:{stamp}"));
    put(out, &format!("SUMMARY:{}", escape_text(&e.summary)));
    match e.time {
        None => {
            put(out, &format!("DTSTART;VALUE=DATE:{}", e.date.to_ymd()));
            put(out, &format!("DTEND;VALUE=DATE:{}", e.date.add_days(1).to_ymd()));
        }
        Some((from, to)) => {
            put(out, &format!("DTSTART:{}T{}", e.date.to_ymd(), from.to_hms()));
            let last = if to >= from { e.date } else { e.date.add_days(1) };
            put(out, &format!("DTEND:{}T{}", last.to_ymd(), to.to_hms()));
        }
    }
    if let Some(rule) = &e.rule {
        let mut r = String::from("RRULE:FREQ=");
        match &rule.freq {
            Freq::Daily => r.push_str("DAILY"),
            Freq::Weekly { days } => {
                r.push_str("WEEKLY");
                let codes: Vec<&str> = (0..7).filter(|&i| days[i]).map(|i| DAY_CODES[i]).collect();
                if !codes.is_empty() {
                    r.push_str(";BYDAY=");
                    r.push_str(&codes.join(","));
                }
            }
            Freq::Monthly => r.push_str("MONTHLY"),
            Freq::Yearly => r.push_str("YEARLY"),
        }
        if let Some(u) = rule.until {
            r.push_str(";UNTIL=");
            r.push_str(&u.to_ymd());
            if e.time.is_some() {
                r.push_str("T235959");
            }
        }
        put(out, &r);
    }
    for x in &e.exdates {
        match e.time {
            None => put(out, &format!("EXDATE;VALUE=DATE:{}", x.to_ymd())),
            Some((from, _)) => put(out, &format!("EXDATE:{}T{}", x.to_ymd(), from.to_hms())),
        }
    }
    put(out, "END:VEVENT");
}

fn write_task(out: &mut String, t: &Task, stamp: &str) {
    put(out, "BEGIN:VTODO");
    put(out, &format!("UID:{}", escape_text(&t.uid)));
    put(out, &format!("DTSTAMP:{stamp}"));
    put(out, &format!("SUMMARY:{}", escape_text(&t.summary)));
    if let Some(due) = t.due {
        put(out, &format!("DUE;VALUE=DATE:{}", due.to_ymd()));
    }
    if t.done {
        put(out, "STATUS:COMPLETED");
        let c: String = match &t.completed_stamp {
            Some(c) => c.chars().filter(|ch| !ch.is_control()).collect(),
            None => stamp.to_string(),
        };
        put(out, &format!("COMPLETED:{c}"));
    } else {
        put(out, "STATUS:NEEDS-ACTION");
    }
    put(out, "END:VTODO");
}
