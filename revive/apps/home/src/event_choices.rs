//! The event editor's choice rows: start times, lengths and repeat ends, and their labels.
use ink_ui::fill;
use revive_cal::{Date, Time};
use revive_core::{format_short, format_time, LocalTime};

/// Start times offered after `All day`: 06:00 to 22:00 in 30-minute steps (minutes).
const FIRST_START: u32 = 6 * 60;
const LAST_START: u32 = 22 * 60;
const START_STEP: u32 = 30;
/// Lengths offered, in minutes.
const LENGTHS: [u32; 5] = [30, 60, 90, 120, 180];
pub const DAY_MINUTES: u32 = 24 * 60;

pub fn minutes(t: Time) -> u32 {
    t.hour * 60 + t.minute
}

fn time_of(m: u32) -> Time {
    Time { hour: m / 60, minute: m % 60 }
}

/// `Fri 11 Dec`.
pub fn format_short_date(d: Date) -> String {
    format_short(d.weekday(), d.day, d.month)
}

/// `09:00` or `9:00 AM`, following `clock_24h`.
pub fn time_label(t: Time, clock_24h: bool) -> String {
    format_time(&LocalTime { year: 1970, month: 1, day: 1, weekday: 4, hour: t.hour, minute: t.minute }, clock_24h)
}

/// `30 min`, `1 h`, `1 h 30`, `2 h`.
pub fn length_label(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, m) => fill("{1} min", &[&m]),
        (h, 0) => fill("{1} h", &[&h]),
        (h, m) => fill("{1} h {2}", &[&h, &m]),
    }
}

/// The Time choice: `All day` ↔ 06:00 ↔ … ↔ 22:00. A time off the 30-minute grid moves to
/// the next step in the direction pressed; Left from the first step is `All day`.
pub fn step_start(start: Option<Time>, delta: i32) -> Option<Time> {
    let steps = (FIRST_START..=LAST_START).step_by(START_STEP as usize);
    match (start, delta.signum()) {
        (None, 1) => Some(time_of(FIRST_START)),
        (None, _) => None,
        (Some(t), 1) => Some(steps.clone().find(|&m| m > minutes(t)).map_or(t, time_of)),
        (Some(t), _) => steps.filter(|&m| m < minutes(t)).last().map(time_of),
    }
}

/// The Length choice: the next or previous offered length (an odd length moves onto the list).
pub fn step_length(len: u32, delta: i32) -> u32 {
    if delta > 0 {
        LENGTHS.iter().copied().find(|&l| l > len).unwrap_or(len)
    } else {
        LENGTHS.iter().copied().rev().find(|&l| l < len).unwrap_or(len)
    }
}

/// The Ends choice: `Never` ↔ date + 7 ↔ date + 14 ↔ … (one week at a time).
pub fn step_until(until: Option<Date>, date: Date, delta: i32) -> Option<Date> {
    let weeks = |u: Date| (u.days_since_epoch() - date.days_since_epoch()) as f64 / 7.0;
    let k = match (until, delta.signum()) {
        (None, 1) => 1,
        (None, _) => return None,
        (Some(u), 1) => (weeks(u).floor() as i64 + 1).max(1),
        (Some(u), _) => weeks(u).ceil() as i64 - 1,
    };
    if k < 1 {
        return None;
    }
    let next = date.add_days(7 * k);
    if (1000..=9998).contains(&next.year) {
        Some(next)
    } else {
        until
    }
}

/// `Mon 21 Dec`, with the year when it differs from the event's.
pub fn until_label(date: Date) -> impl Fn(Date) -> String {
    move |u| if u.year == date.year { format_short_date(u) } else { format!("{} {}", format_short_date(u), u.year) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }
    fn t(h: u32, m: u32) -> Time {
        Time::new(h, m).unwrap()
    }

    #[test]
    fn start_steps() {
        assert_eq!(step_start(None, 1), Some(t(6, 0)));
        assert_eq!(step_start(None, -1), None);
        assert_eq!(step_start(Some(t(6, 0)), -1), None);
        assert_eq!(step_start(Some(t(6, 0)), 1), Some(t(6, 30)));
        assert_eq!(step_start(Some(t(22, 0)), 1), Some(t(22, 0)));
        assert_eq!(step_start(Some(t(23, 0)), -1), Some(t(22, 0)));
        assert_eq!(step_start(Some(t(9, 10)), 1), Some(t(9, 30)));
        assert_eq!(step_start(Some(t(9, 10)), -1), Some(t(9, 0)));
        assert_eq!(step_start(Some(t(3, 0)), 1), Some(t(6, 0)));
        assert_eq!(step_start(Some(t(3, 0)), -1), None);
    }

    #[test]
    fn lengths() {
        assert_eq!(step_length(60, 1), 90);
        assert_eq!(step_length(180, 1), 180);
        assert_eq!(step_length(30, -1), 30);
        assert_eq!(step_length(45, -1), 30);
        assert_eq!(step_length(45, 1), 60);
        let labels: Vec<String> = LENGTHS.iter().map(|&m| length_label(m)).collect();
        assert_eq!(labels, ["30 min", "1 h", "1 h 30", "2 h", "3 h"]);
        assert_eq!(length_label(75), "1 h 15");
    }

    #[test]
    fn until_steps() {
        let date = d(2026, 12, 7);
        assert_eq!(step_until(None, date, -1), None);
        assert_eq!(step_until(None, date, 1), Some(d(2026, 12, 14)));
        assert_eq!(step_until(Some(d(2026, 12, 14)), date, 1), Some(d(2026, 12, 21)));
        assert_eq!(step_until(Some(d(2026, 12, 14)), date, -1), None);
        assert_eq!(step_until(Some(d(2026, 12, 21)), date, -1), Some(d(2026, 12, 14)));
        // Off the weekly grid: onto the grid in the direction pressed.
        assert_eq!(step_until(Some(d(2026, 12, 17)), date, 1), Some(d(2026, 12, 21)));
        assert_eq!(step_until(Some(d(2026, 12, 17)), date, -1), Some(d(2026, 12, 14)));
        assert_eq!(step_until(Some(d(2026, 12, 9)), date, -1), None);
        assert_eq!(step_until(Some(d(9998, 12, 28)), d(9998, 12, 21), 1), Some(d(9998, 12, 28)));
    }
}
