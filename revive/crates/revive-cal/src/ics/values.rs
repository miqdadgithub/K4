//! Date, date-time and `RRULE` values of Revive's iCalendar subset.

use super::lines::ContentLine;
use super::short;
use crate::date::{Date, Time};
use crate::recur::{Freq, Rule};

pub(super) enum When {
    Day(Date),
    At(Date, Time),
}

/// Only a `VALUE` parameter is allowed on date properties (no `TZID`).
pub(super) fn check_params(p: &ContentLine) -> Result<(), String> {
    match p.params.iter().find(|(n, _)| n != "VALUE") {
        Some((n, _)) => Err(format!("{} has {n}", p.name)),
        None => Ok(()),
    }
}

pub(super) fn when(p: &ContentLine) -> Result<When, String> {
    check_params(p)?;
    when_value(p.value.trim(), p)
}

/// `YYYYMMDD` (also without `VALUE=DATE`) or floating `YYYYMMDDTHHMMSS`.
pub(super) fn when_value(v: &str, p: &ContentLine) -> Result<When, String> {
    let bad = || format!("unreadable {}", p.name);
    let value_type = p.param("VALUE");
    if v.len() == 8 && value_type.as_deref().is_none_or(|t| t == "DATE") {
        return date(v).map(When::Day).ok_or_else(bad);
    }
    if value_type.as_deref().is_some_and(|t| t != "DATE-TIME") {
        return Err(bad());
    }
    if v.ends_with(['Z', 'z']) {
        return Err(format!("{} is in UTC", p.name));
    }
    date_time(v).map(|(d, t)| When::At(d, t)).ok_or_else(bad)
}

/// Eight digits, a valid date with a four-digit year.
fn date(s: &str) -> Option<Date> {
    Date::parse_ymd(s).filter(|d| year_ok(*d))
}

pub(super) fn year_ok(d: Date) -> bool {
    (1000..=9999).contains(&d.year)
}

/// `YYYYMMDDTHHMMSS`; seconds are checked and dropped.
pub(crate) fn date_time(s: &str) -> Option<(Date, Time)> {
    let b = s.as_bytes();
    if b.len() != 15 || !matches!(b[8], b'T' | b't') || !b[9..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    let time = Time::new(num(9..11)?, num(11..13)?)?;
    (num(13..15)? <= 60).then_some(())?;
    Some((date(&s[..8])?, time))
}

pub(crate) const DAY_CODES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

pub(super) fn parse_rrule(v: &str) -> Result<Rule, String> {
    let unsupported = |part: &str| format!("unsupported RRULE part {}", short(part));
    let (mut freq, mut days, mut until) = (None, None, None);
    let mut seen: Vec<String> = Vec::new();
    for part in v.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (key, val) = part.split_once('=').ok_or_else(|| unsupported(part))?;
        let (key, val) = (key.trim().to_ascii_uppercase(), val.trim().to_ascii_uppercase());
        if seen.contains(&key) {
            return Err(format!("RRULE repeats {}", short(&key)));
        }
        seen.push(key.clone());
        match key.as_str() {
            "FREQ" => {
                freq = Some(match val.as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly { days: [false; 7] },
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return Err(unsupported(part)),
                })
            }
            "BYDAY" => {
                let mut mask = [false; 7];
                for code in val.split(',') {
                    let i = DAY_CODES.iter().position(|c| *c == code.trim()).ok_or_else(|| unsupported(part))?;
                    mask[i] = true;
                }
                days = Some(mask);
            }
            "UNTIL" => until = Some(until_date(&val).ok_or_else(|| unsupported(part))?),
            "INTERVAL" if val == "1" => {}
            "WKST" if DAY_CODES.contains(&val.as_str()) => {}
            _ => return Err(unsupported(part)),
        }
    }
    let freq = match (freq.ok_or("RRULE without FREQ")?, days) {
        (Freq::Weekly { .. }, Some(days)) => Freq::Weekly { days },
        (_, Some(_)) => return Err("BYDAY outside a weekly RRULE".into()),
        (f, None) => f,
    };
    Ok(Rule { freq, until })
}

/// `YYYYMMDD`, `YYYYMMDDTHHMMSS` or `YYYYMMDDTHHMMSSZ`; only the date counts.
fn until_date(v: &str) -> Option<Date> {
    match v.len() {
        8 => date(v),
        15 => date_time(v).map(|(d, _)| d),
        16 if v.ends_with('Z') => date_time(&v[..15]).map(|(d, _)| d),
        _ => None,
    }
}
