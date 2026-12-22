//! Calendar dates, times of day and month layout. No time zones: everything is local/floating.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Time {
    pub hour: u32,
    pub minute: u32,
}

/// Seconds since 1970 (0 if the clock is before it).
pub fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

impl Date {
    /// A valid date, or `None`.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if !(1..=12).contains(&month) || day < 1 || day > Date::days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// 0 = Monday ... 6 = Sunday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday (3).
        (self.days_since_epoch() + 3).rem_euclid(7) as u32
    }

    pub fn add_days(self, n: i64) -> Date {
        Date::from_days_since_epoch(self.days_since_epoch() + n)
    }

    /// Days in `month` (1..=12) of `year`; 0 for an invalid month.
    pub fn days_in_month(year: i32, month: u32) -> u32 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap(year) => 29,
            2 => 28,
            _ => 0,
        }
    }

    pub fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    /// Move by whole months; the day is clamped to the target month (for navigation only).
    pub fn add_months(self, n: i32) -> Date {
        let idx = self.year as i64 * 12 + (self.month as i64 - 1) + n as i64;
        let year = idx.div_euclid(12) as i32;
        let month = idx.rem_euclid(12) as u32 + 1;
        Date { year, month, day: self.day.min(Date::days_in_month(year, month)) }
    }

    /// `"20261211"`.
    pub fn to_ymd(self) -> String {
        format!("{:04}{:02}{:02}", self.year, self.month, self.day)
    }

    /// Exactly eight ASCII digits forming a valid date.
    pub fn parse_ymd(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 8 || !b.iter().all(u8::is_ascii_digit) {
            return None;
        }
        Date::new(s[0..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?)
    }

    /// Days since 1970-01-01 (Howard Hinnant's days-from-civil).
    pub fn days_since_epoch(self) -> i64 {
        let y = self.year as i64 - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Inverse of `days_since_epoch` (civil-from-days).
    pub fn from_days_since_epoch(d: i64) -> Date {
        let z = d + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + (month <= 2) as i64) as i32;
        Date { year, month, day }
    }
}

impl Time {
    pub fn new(hour: u32, minute: u32) -> Option<Time> {
        (hour < 24 && minute < 60).then_some(Time { hour, minute })
    }

    /// `"143000"`.
    pub fn to_hms(self) -> String {
        format!("{:02}{:02}00", self.hour, self.minute)
    }

    /// Add (or subtract) minutes, wrapping within the day.
    pub fn add_minutes(self, n: i32) -> Time {
        let total = (self.hour as i32 * 60 + self.minute as i32 + n).rem_euclid(24 * 60);
        Time { hour: (total / 60) as u32, minute: (total % 60) as u32 }
    }
}

/// Monday-first weeks covering the month (4 to 6 rows); `None` outside the month.
pub fn month_grid(year: i32, month: u32) -> Vec<[Option<Date>; 7]> {
    let Some(first) = Date::new(year, month, 1) else { return Vec::new() };
    let lead = first.weekday() as usize;
    let days = Date::days_in_month(year, month) as usize;
    let rows = (lead + days).div_ceil(7);
    let mut grid = vec![[None; 7]; rows];
    for i in 0..days {
        let cell = lead + i;
        grid[cell / 7][cell % 7] = Date::new(year, month, i as u32 + 1);
    }
    grid
}

/// `"20261211T093000Z"` for a Unix time (UTC).
pub fn utc_stamp(unix_secs: i64) -> String {
    let d = Date::from_days_since_epoch(unix_secs.div_euclid(86_400));
    let s = unix_secs.rem_euclid(86_400);
    format!("{}T{:02}{:02}{:02}Z", d.to_ymd(), s / 3600, s % 3600 / 60, s % 60)
}

/// `"Fri 11 Dec"`.
pub fn format_short_date(d: Date) -> String {
    format!("{} {} {}", WEEKDAYS[d.weekday() as usize], d.day, &MONTHS[(d.month as usize - 1) % 12][..3])
}

/// `"December 2026"`.
pub fn format_month(year: i32, month: u32) -> String {
    format!("{} {}", MONTHS[(month as usize).clamp(1, 12) - 1], year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn weekday_monday_first() { assert_eq!(Date::new(2026,12,7).unwrap().weekday(), 0); assert_eq!(Date::new(2026,12,6).unwrap().weekday(), 6); assert_eq!(Date::new(1970,1,1).unwrap().weekday(), 3); }
    #[test] fn validates() { assert!(Date::new(2026,2,29).is_none()); assert!(Date::new(2028,2,29).is_some()); assert!(Date::new(2026,13,1).is_none()); assert!(Time::new(24,0).is_none()); }
    #[test] fn day_arithmetic() { let d = Date::new(2026,12,31).unwrap(); assert_eq!(d.add_days(1), Date::new(2027,1,1).unwrap()); assert_eq!(d.add_days(-365), Date::new(2025,12,31).unwrap()); assert_eq!(Date::from_days_since_epoch(d.days_since_epoch()), d); }
    #[test] fn add_months_clamps() { assert_eq!(Date::new(2026,1,31).unwrap().add_months(1), Date::new(2026,2,28).unwrap()); assert_eq!(Date::new(2026,12,15).unwrap().add_months(-12), Date::new(2025,12,15).unwrap()); }
    #[test] fn grid_december_2026() { let g = month_grid(2026, 12); assert_eq!(g.len(), 5); assert_eq!(g[0][0], None); assert_eq!(g[0][1], Date::new(2026,12,1)); assert_eq!(g[4][3], Date::new(2026,12,31)); }
    #[test] fn ymd_roundtrip() { assert_eq!(Date::parse_ymd("20261211"), Date::new(2026,12,11)); assert_eq!(Date::parse_ymd("2026121"), None); assert_eq!(Date::parse_ymd("20261332"), None); }
    #[test] fn stamps() { assert_eq!(utc_stamp(0), "19700101T000000Z"); assert_eq!(utc_stamp(1_797_000_000), "20261211T144000Z"); }
    #[test] fn wording() { assert_eq!(format_short_date(Date::new(2026,12,11).unwrap()), "Fri 11 Dec"); assert_eq!(format_month(2026,12), "December 2026"); }
    #[test] fn time_wraps() { assert_eq!(Time::new(23,30).unwrap().add_minutes(60), Time::new(0,30).unwrap()); assert_eq!(Time::new(14,30).unwrap().to_hms(), "143000"); }
}
