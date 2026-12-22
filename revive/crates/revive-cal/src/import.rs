//! Calendar files from other programs (Google, Apple, Outlook), read-only.
//!
//! Revive's own `calendar.ics` is strict, because it is written back; these files never
//! are, so everything usable is shown and the rest only warned about. All events are laid
//! out day by day in the Kindle's local time for a range of dates.
//!
//! Known: UTC times, `TZID`s described by the file's own `VTIMEZONE`s, floating times,
//! `DTEND`/`DURATION`, events over several days, `RRULE` (`INTERVAL`, `COUNT`, `UNTIL`,
//! `BYDAY` with ordinals, `BYMONTHDAY`, `BYMONTH`, `BYSETPOS`, `WKST`), `RDATE`, `EXDATE`,
//! single changed occurrences (`RECURRENCE-ID`) and `STATUS:CANCELLED`.

use std::collections::{HashMap, HashSet};

use crate::date::{Date, Time};
use crate::ics::lines::{marker, pieces, properties, unescape_text, unfold, ContentLine, Marker, Piece};
use crate::ics::values::{date_time, DAY_CODES};
use crate::store::{clean_summary, Occurrence};

const DAY: i64 = 86_400;
/// Longest event laid out on every one of its days.
const MAX_DAYS: i64 = 400;

/// When something starts: a day, or a moment in seconds since 1970 (UTC).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Start {
    Day(Date),
    At(i64),
}

/// The events of `text` between `from` and `to` (both included), and one warning per item
/// that could not be read fully. `to_local` turns a UTC moment into the Kindle's time.
pub fn import_events(text: &str, from: Date, to: Date, to_local: &dyn Fn(i64) -> (Date, Time)) -> (Vec<Occurrence>, Vec<String>) {
    let (mut events, mut zones, mut warnings) = (Vec::new(), HashMap::new(), Vec::new());
    for piece in pieces(unfold(text)) {
        if let Piece::Block { name, lines, .. } = piece {
            match name.as_str() {
                "VEVENT" => events.push(lines),
                "VTIMEZONE" => {
                    if let Some((id, zone)) = Zone::read(&lines, from, to) {
                        zones.insert(id, zone);
                    }
                }
                _ => {}
            }
        }
    }
    let mut read = Vec::new();
    for lines in &events {
        match properties(lines).and_then(|props| Item::read(&props, &zones, &mut warnings)) {
            Ok(item) => read.push(item),
            Err(why) => warnings.push(format!("skipped an event: {why}")),
        }
    }
    // One changed occurrence replaces the one the series would have at that moment.
    let changed: HashSet<(String, Start)> = read.iter().filter_map(|i| Some((i.uid.clone(), i.replaces?))).collect();
    let mut out = Vec::new();
    for item in read.iter().filter(|i| !i.cancelled) {
        for start in item.starts(from, to) {
            if item.replaces.is_none() && changed.contains(&(item.uid.clone(), start)) {
                continue;
            }
            item.lay_out(start, from, to, to_local, &mut out);
        }
    }
    out.sort_by_key(|o| (o.date, o.time));
    (out, warnings)
}

/// Seconds since 1970 of a wall clock, as if it were UTC.
fn wall(date: Date, time: Time) -> i64 {
    date.days_since_epoch() * DAY + i64::from(time.hour * 60 + time.minute) * 60
}

fn day_of(wall: i64) -> Date {
    Date::from_days_since_epoch(wall.div_euclid(DAY))
}

// ---------------------------------------------------------------- time zones

/// The changes of a zone's clock: from this wall-clock moment on, this offset (seconds).
struct Zone {
    first: i64,
    changes: Vec<(i64, i64)>,
}

impl Zone {
    /// A `VTIMEZONE` block's name and its changes up to `to`.
    fn read(block: &[String], from: Date, to: Date) -> Option<(String, Zone)> {
        let id = properties(block).ok()?.iter().find(|p| p.name == "TZID")?.value.trim().to_string();
        let (mut changes, mut first) = (Vec::new(), None);
        let mut begin = None;
        for (i, line) in block.iter().enumerate() {
            match marker(line) {
                Some(Marker::Begin(n)) if n == "STANDARD" || n == "DAYLIGHT" => begin = Some(i),
                Some(Marker::End(n)) if n == "STANDARD" || n == "DAYLIGHT" => {
                    let props = properties(&block[begin.take()?..=i]).ok()?;
                    let get = |name: &str| props.iter().find(|p| p.name == name).map(|p| p.value.trim());
                    let (date, time) = date_time(get("DTSTART")?)?;
                    let (before, after) = (offset(get("TZOFFSETFROM")?)?, offset(get("TZOFFSETTO")?)?);
                    let rule = match get("RRULE") {
                        Some(r) => Some(Recur::read(r).ok()?.0),
                        None => None,
                    };
                    let start = wall(date, time);
                    if first.is_none_or(|(at, _)| start < at) {
                        first = Some((start, before));
                    }
                    // The change before the range still counts in it.
                    let since = if rule.is_some() { from.add_days(-400) } else { date };
                    let days = days(date, rule.as_ref(), since, to.add_days(1));
                    changes.extend(days.into_iter().map(|d| (wall(d, time), after)));
                }
                _ => {}
            }
        }
        changes.sort_unstable();
        Some((id, Zone { first: first?.1, changes }))
    }

    /// The UTC moment at which this zone's clock shows `wall`.
    fn utc(&self, wall: i64) -> i64 {
        let past = self.changes.partition_point(|&(at, _)| at <= wall);
        wall - past.checked_sub(1).map_or(self.first, |i| self.changes[i].1)
    }
}

/// `+0100`, `-053000` in seconds.
fn offset(s: &str) -> Option<i64> {
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let digits = s.trim_start_matches(['+', '-']);
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |i: usize| digits.get(i..i + 2).map_or(0, |p| p.parse::<i64>().unwrap_or(0));
    Some(sign * (part(0) * 3600 + part(2) * 60 + part(4)))
}

// ---------------------------------------------------------------- events

/// How the times of an event are written.
#[derive(Clone, Copy)]
enum Clock<'a> {
    Utc,
    Floating,
    In(&'a Zone),
}

impl Clock<'_> {
    /// The occurrence whose clock shows `w`. Floating times stay wall-clock seconds.
    fn moment(self, w: i64) -> i64 {
        match self {
            Clock::In(zone) => zone.utc(w),
            _ => w,
        }
    }
}

struct Item<'a> {
    uid: String,
    summary: String,
    clock: Clock<'a>,
    /// The first day, and the time on the event's own clock (none: all day).
    date: Date,
    time: Option<Time>,
    /// Seconds (all day: whole days).
    length: i64,
    rule: Option<Recur>,
    until: Option<Start>,
    also: Vec<Start>,
    without: HashSet<Start>,
    replaces: Option<Start>,
    cancelled: bool,
}

impl<'a> Item<'a> {
    fn read(props: &[ContentLine], zones: &'a HashMap<String, Zone>, warnings: &mut Vec<String>) -> Result<Item<'a>, String> {
        let get = |name: &str| props.iter().find(|p| p.name == name);
        let text = |name: &str| get(name).map(|p| unescape_text(p.value)).unwrap_or_default();
        let summary = clean_summary(&text("SUMMARY"));
        let first = get("DTSTART").ok_or("no DTSTART")?;
        let bad = |p: &ContentLine| format!("{summary}: unreadable {}", p.name);
        let clock = clock_of(first, zones).unwrap_or_else(|zone| {
            warnings.push(format!("{summary}: unknown time zone {zone}, shown as written"));
            Clock::Floating
        });
        let (date, time) = value(first.value).ok_or_else(|| bad(first))?;
        // Every start this event can name: `EXDATE`, `RDATE`, `RECURRENCE-ID`, `UNTIL`.
        let starts = |p: &ContentLine| -> Vec<Start> {
            let clock = clock_of(p, zones).unwrap_or(clock);
            p.value.split(',').filter_map(|v| value(v.split('/').next()?)).map(|(d, t)| start(d, t, clock)).collect()
        };
        let all = |name: &str| props.iter().filter(|p| p.name == name).flat_map(starts).collect::<Vec<_>>();
        let length = match (get("DTEND"), get("DURATION")) {
            (Some(p), _) => match (start(date, time, clock), starts(p).first()) {
                (Start::Day(a), Some(Start::Day(b))) => (b.days_since_epoch() - a.days_since_epoch()) * DAY,
                (Start::At(a), Some(Start::At(b))) => b - a,
                _ => return Err(bad(p)),
            },
            (None, Some(p)) => duration(p.value.trim()).ok_or_else(|| bad(p))?,
            (None, None) => 0,
        };
        let mut until = None;
        let rule = get("RRULE").and_then(|p| match Recur::read(p.value) {
            Ok((rule, end)) => {
                // In UTC even if the event is not; a bare date counts to its end.
                let end_of_day = Time { hour: 23, minute: 59 };
                until = end.map(|(d, t, utc)| start(d, time.and(t.or(Some(end_of_day))), if utc { Clock::Utc } else { clock }));
                Some(rule)
            }
            Err(why) => {
                warnings.push(format!("{summary}: {why}; only the first day is shown"));
                None
            }
        });
        Ok(Item {
            uid: text("UID"),
            clock,
            date,
            time,
            length: length.max(0),
            rule,
            until,
            also: all("RDATE"),
            without: all("EXDATE").into_iter().collect(),
            replaces: get("RECURRENCE-ID").and_then(|p| starts(p).first().copied()),
            cancelled: get("STATUS").is_some_and(|p| p.value.trim().eq_ignore_ascii_case("CANCELLED")),
            summary,
        })
    }

    /// The starts whose event may touch `from..=to`.
    fn starts(&self, from: Date, to: Date) -> Vec<Start> {
        let since = from.add_days(-(self.length / DAY).min(MAX_DAYS) - 2);
        let mut out: Vec<Start> = days(self.date, self.rule.as_ref(), since, to.add_days(1)).into_iter().map(|d| start(d, self.time, self.clock)).collect();
        out.retain(|s| self.until.is_none_or(|end| *s <= end));
        out.extend(self.also.iter().filter(|s| !out.contains(s)).copied().collect::<Vec<_>>());
        out.retain(|s| !self.without.contains(s));
        out
    }

    /// Puts the event starting at `at` on its days.
    fn lay_out(&self, at: Start, from: Date, to: Date, to_local: &dyn Fn(i64) -> (Date, Time), out: &mut Vec<Occurrence>) {
        let mut put = |date: Date, time: Option<(Time, Time)>| {
            if from <= date && date <= to {
                out.push(Occurrence { uid: self.uid.clone(), summary: self.summary.clone(), date, time, repeating: self.rule.is_some() });
            }
        };
        let local = |moment: i64| match self.clock {
            Clock::Floating => (day_of(moment), Time { hour: (moment.rem_euclid(DAY) / 3600) as u32, minute: (moment.rem_euclid(DAY) / 60 % 60) as u32 }),
            _ => to_local(moment),
        };
        match at {
            Start::Day(first) => (0..(self.length / DAY).clamp(1, MAX_DAYS)).for_each(|n| put(first.add_days(n), None)),
            Start::At(moment) => {
                let length = self.length.min(MAX_DAYS * DAY);
                let ((first, begin), (last, end)) = (local(moment), local(moment + length));
                if length < DAY {
                    return put(first, Some((begin, end)));
                }
                put(first, Some((begin, Time { hour: 23, minute: 59 })));
                let nights = last.days_since_epoch() - first.days_since_epoch();
                (1..nights).for_each(|n| put(first.add_days(n), None));
                let midnight = Time { hour: 0, minute: 0 };
                if end > midnight {
                    put(last, Some((midnight, end)));
                }
            }
        }
    }
}

fn start(date: Date, time: Option<Time>, clock: Clock) -> Start {
    time.map_or(Start::Day(date), |t| Start::At(clock.moment(wall(date, t))))
}

/// The clock a date property is written in; `Err` with the name of an unknown zone.
fn clock_of<'a>(p: &ContentLine, zones: &'a HashMap<String, Zone>) -> Result<Clock<'a>, String> {
    if p.value.trim_end().ends_with(['Z', 'z']) {
        return Ok(Clock::Utc);
    }
    match p.params.iter().find(|(n, _)| n == "TZID") {
        Some((_, id)) => zones.get(id.trim()).map(Clock::In).ok_or_else(|| id.clone()),
        None => Ok(Clock::Floating),
    }
}

/// `20261223`, `20261223T080000` or `20261223T080000Z`.
fn value(v: &str) -> Option<(Date, Option<Time>)> {
    let v = v.trim();
    if v.len() == 8 {
        return Date::parse_ymd(v).map(|d| (d, None));
    }
    date_time(v.trim_end_matches(['Z', 'z'])).map(|(d, t)| (d, Some(t)))
}

/// `P1W`, `P2D`, `PT1H30M`, `P1DT12H` in seconds.
fn duration(s: &str) -> Option<i64> {
    let (sign, s) = s.strip_prefix('-').map_or((1, s.trim_start_matches('+')), |rest| (-1, rest));
    let (mut total, mut number) = (0i64, 0i64);
    for c in s.strip_prefix(['P', 'p'])?.chars() {
        let unit = match c.to_ascii_uppercase() {
            'T' => continue,
            c if c.is_ascii_digit() => {
                number = number.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?;
                continue;
            }
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(std::mem::take(&mut number).checked_mul(unit)?)?;
    }
    Some(sign * total)
}

// ---------------------------------------------------------------- repeats

#[derive(Clone, Copy, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

struct Recur {
    every: Every,
    interval: i64,
    count: Option<u64>,
    /// `(ordinal, weekday)`: 0 = every one, 2 = the second, -1 = the last of the month.
    by_day: Vec<(i32, u32)>,
    by_month_day: Vec<i32>,
    by_month: Vec<u32>,
    by_set_pos: Vec<i32>,
    week_start: u32,
}

/// The last day of a series, its time if it has one, and whether that is UTC.
type Until = (Date, Option<Time>, bool);

impl Recur {
    fn read(v: &str) -> Result<(Recur, Option<Until>), String> {
        fn numbers<T: std::str::FromStr>(v: &str) -> Option<Vec<T>> {
            v.split(',').map(|n| n.trim().parse().ok()).collect()
        }
        let mut r = Recur { every: Every::Day, interval: 1, count: None, by_day: vec![], by_month_day: vec![], by_month: vec![], by_set_pos: vec![], week_start: 0 };
        let (mut every, mut until) = (None, None);
        for part in v.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let unknown = || format!("unknown repeat {part}");
            let (key, val) = part.split_once('=').ok_or_else(unknown)?;
            let val = val.trim().to_ascii_uppercase();
            let weekday = |code: &str| DAY_CODES.iter().position(|c| *c == code).map(|i| i as u32);
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    every = Some(match val.as_str() {
                        "DAILY" => Every::Day,
                        "WEEKLY" => Every::Week,
                        "MONTHLY" => Every::Month,
                        "YEARLY" => Every::Year,
                        _ => return Err(unknown()),
                    })
                }
                "INTERVAL" => r.interval = val.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(unknown)?,
                "COUNT" => r.count = Some(val.parse().map_err(|_| unknown())?),
                "UNTIL" => until = Some(value(&val).map(|(d, t)| (d, t, val.ends_with('Z'))).ok_or_else(unknown)?),
                "WKST" => r.week_start = weekday(&val).ok_or_else(unknown)?,
                "BYDAY" => {
                    for d in val.split(',').map(str::trim) {
                        let (nth, code) = d.split_at_checked(d.len().saturating_sub(2)).ok_or_else(unknown)?;
                        let nth = if nth.is_empty() { 0 } else { nth.parse().map_err(|_| unknown())? };
                        r.by_day.push((nth, weekday(code).ok_or_else(unknown)?));
                    }
                }
                "BYMONTHDAY" => r.by_month_day = numbers(&val).ok_or_else(unknown)?,
                "BYMONTH" => r.by_month = numbers(&val).ok_or_else(unknown)?,
                "BYSETPOS" => r.by_set_pos = numbers(&val).ok_or_else(unknown)?,
                _ => return Err(unknown()),
            }
        }
        r.every = every.ok_or("a repeat without FREQ")?;
        // Ordinals of a year ("the 20th Monday") and positions in a week or a year.
        let odd = r.every == Every::Year && r.by_month.is_empty() && r.by_day.iter().any(|d| d.0 != 0);
        if odd || (!r.by_set_pos.is_empty() && r.every != Every::Month) {
            return Err(format!("unknown repeat {v}"));
        }
        Ok((r, until))
    }

    /// Does a series begun on `start` fall on `day` (after `start`)?
    fn falls_on(&self, start: Date, day: Date) -> bool {
        let monday_weeks = |d: Date| (d.days_since_epoch() + 3 - i64::from(self.week_start)).div_euclid(7);
        let apart = match self.every {
            Every::Day => day.days_since_epoch() - start.days_since_epoch(),
            Every::Week => monday_weeks(day) - monday_weeks(start),
            Every::Month => i64::from(day.year - start.year) * 12 + i64::from(day.month) - i64::from(start.month),
            Every::Year => i64::from(day.year - start.year),
        };
        if apart % self.interval != 0 || !self.fits(start, day) {
            return false;
        }
        if self.by_set_pos.is_empty() {
            return true;
        }
        let fitting: Vec<u32> = (1..=Date::days_in_month(day.year, day.month)).filter(|&n| self.fits(start, Date { day: n, ..day })).collect();
        let at = fitting.iter().position(|&n| n == day.day).map_or(0, |i| i as i32);
        self.by_set_pos.iter().any(|&p| p == at + 1 || p == at - fitting.len() as i32)
    }

    /// The `BY…` parts, with what the start date fills in.
    fn fits(&self, start: Date, day: Date) -> bool {
        let length = Date::days_in_month(day.year, day.month) as i32;
        let (n, by_day, by_month_day) = (day.day as i32, !self.by_day.is_empty(), !self.by_month_day.is_empty());
        let month = if self.by_month.is_empty() { self.every != Every::Year || day.month == start.month } else { self.by_month.contains(&day.month) };
        let weekday = if by_day {
            self.by_day.iter().any(|&(nth, wd)| wd == day.weekday() && (nth == 0 || nth == (n - 1) / 7 + 1 || nth == -((length - n) / 7 + 1)))
        } else {
            self.every != Every::Week || day.weekday() == start.weekday()
        };
        let month_day = if by_month_day {
            self.by_month_day.iter().any(|&m| m == n || m == n - length - 1)
        } else {
            by_day || !matches!(self.every, Every::Month | Every::Year) || day.day == start.day
        };
        month && weekday && month_day
    }
}

/// The days between `from` and `to` on which something begun on `start` happens; `start`
/// itself always counts.
fn days(start: Date, rule: Option<&Recur>, from: Date, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    if from <= start && start <= to {
        out.push(start);
    }
    let Some(rule) = rule else { return out };
    // Only a COUNT has to be counted from the start.
    let mut left = rule.count.map(|c| c.saturating_sub(1));
    let mut day = if left.is_some() { start.add_days(1) } else { from.max(start.add_days(1)) };
    while day <= to && left != Some(0) {
        if rule.falls_on(start, day) {
            left = left.map(|n| n - 1);
            if day >= from {
                out.push(day);
            }
        }
        day = day.add_days(1);
    }
    out
}
