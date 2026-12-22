//! Local wall-clock time and the UI's date/time/greeting wording.
use ink_ui::lang::{fill, tr, word};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 = Sunday.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

impl LocalTime {
    pub const EPOCH: LocalTime = LocalTime { year: 1970, month: 1, day: 1, weekday: 4, hour: 0, minute: 0 };
}

const WEEKDAYS: &str = "Monday Tuesday Wednesday Thursday Friday Saturday Sunday";
const SHORT_WEEKDAYS: &str = "Mon Tue Wed Thu Fri Sat Sun";
const MONTHS: &str = "January February March April May June July August September October November December";
const SHORT_MONTHS: &str = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec";

extern "C" {
    // Not exported by the `libc` crate for Linux targets; present in both glibc and musl.
    fn tzset();
}

static TZ_INIT: std::sync::Once = std::sync::Once::new();

/// Sets `TZ` from `Paths::tz_file()` (trimmed, if present and non-empty) once per process.
fn init_tz() {
    TZ_INIT.call_once(|| {
        let path = crate::Paths::from_env().tz_file();
        match std::fs::read_to_string(&path) {
            Ok(s) if !s.trim().is_empty() => std::env::set_var("TZ", s.trim()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("revive: clock: cannot read {}: {e}", path.display()),
        }
        unsafe { tzset() };
    });
}

/// Uses the clock rule `tz` (a POSIX `TZ` string, see `zones`) from now on.
pub fn set_zone(tz: &str) {
    init_tz();
    std::env::set_var("TZ", tz);
    unsafe { tzset() };
}

/// Current local time (see `local_at`).
pub fn local_now() -> LocalTime {
    local_at(unsafe { libc::time(std::ptr::null_mut()) } as i64)
}

/// The local time `unix` seconds after 1970 in UTC. Falls back to 1 January 1970 (Thursday, 00:00) if the C library
/// cannot convert the clock; never panics.
pub fn local_at(unix: i64) -> LocalTime {
    init_tz();
    let now = unix as _; // time_t: 32 or 64 bits, as the target has it
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return LocalTime::EPOCH;
    }
    let ok = (0..12).contains(&tm.tm_mon)
        && (1..=31).contains(&tm.tm_mday)
        && (0..7).contains(&tm.tm_wday)
        && (0..24).contains(&tm.tm_hour)
        && (0..60).contains(&tm.tm_min);
    if !ok {
        return LocalTime::EPOCH;
    }
    LocalTime {
        year: tm.tm_year.saturating_add(1900),
        month: tm.tm_mon as u32 + 1,
        day: tm.tm_mday as u32,
        weekday: tm.tm_wday as u32,
        hour: tm.tm_hour as u32,
        minute: tm.tm_min as u32,
    }
}

/// `Good morning` 05–11, `Good afternoon` 12–16, `Good evening` 17–21, else `Good night`.
pub fn greeting(hour: u32) -> &'static str {
    tr(match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Good night",
    })
}

/// `Good evening, Alex` with a name (trimmed), else just `Good evening`.
pub fn greeting_line(hour: u32, name: &str) -> String {
    match name.trim() {
        "" => greeting(hour).to_string(),
        name => fill("{1}, {2}", &[&greeting(hour), &name]),
    }
}

/// `Sunday, 6 December`. Out-of-range fields are wrapped/clamped rather than panicking.
pub fn format_date(t: &LocalTime) -> String {
    let month = word(MONTHS, (t.month.clamp(1, 12) - 1) as usize);
    fill("{1}, {2} {3}", &[&word(WEEKDAYS, (t.weekday as usize + 6) % 7), &t.day, &month])
}

/// `Fri 11 Dec`; `weekday` from 0 = Monday.
pub fn format_short(weekday: u32, day: u32, month: u32) -> String {
    let month = word(SHORT_MONTHS, (month.clamp(1, 12) - 1) as usize);
    fill("{1} {2} {3}", &[&word(SHORT_WEEKDAYS, weekday as usize % 7), &day, &month])
}

/// `December 2026`.
pub fn format_month(year: i32, month: u32) -> String {
    let month = word(MONTHS, (month.clamp(1, 12) - 1) as usize);
    fill("{1} {2}", &[&month, &year])
}

/// `14:32` (24-hour, zero-padded hour) or `2:32 PM` (12-hour).
pub fn format_time(t: &LocalTime, h24: bool) -> String {
    let (h, m) = (t.hour % 24, t.minute % 60);
    if h24 {
        format!("{h:02}:{m:02}")
    } else {
        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
        format!("{h12}:{m:02} {}", tr(if h < 12 { "AM" } else { "PM" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn greetings() { assert_eq!(greeting(5), "Good morning"); assert_eq!(greeting(12), "Good afternoon"); assert_eq!(greeting(17), "Good evening"); assert_eq!(greeting(22), "Good night"); assert_eq!(greeting(3), "Good night"); }
    #[test] fn greeting_boundaries() { assert_eq!(greeting(4), "Good night"); assert_eq!(greeting(11), "Good morning"); assert_eq!(greeting(16), "Good afternoon"); assert_eq!(greeting(21), "Good evening"); assert_eq!(greeting(99), "Good night"); }
    #[test] fn greeting_with_name() {
        assert_eq!(greeting_line(18, "Alex"), "Good evening, Alex");
        assert_eq!(greeting_line(18, "  Alex \t"), "Good evening, Alex");
        assert_eq!(greeting_line(9, ""), "Good morning");
        assert_eq!(greeting_line(9, "   "), "Good morning");
    }
    #[test] fn date_and_time_format() { let t = LocalTime{year:2026,month:12,day:6,weekday:0,hour:14,minute:32}; assert_eq!(format_date(&t), "Sunday, 6 December"); assert_eq!(format_time(&t,true), "14:32"); assert_eq!(format_time(&t,false), "2:32 PM"); }
    #[test] fn short_dates_and_months() { assert_eq!(format_short(4, 11, 12), "Fri 11 Dec"); assert_eq!(format_month(2026, 12), "December 2026"); }
    #[test] fn dates_in_another_language() {
        ink_ui::set_language(ink_ui::Language::Japanese);
        let t = LocalTime{year:2026,month:12,day:6,weekday:0,hour:14,minute:32};
        assert_eq!((format_date(&t), format_short(6, 6, 12), format_month(2026, 12)), ("12月6日 日曜日".into(), "12月6日(日)".into(), "2026年12月".into()));
        ink_ui::set_language(ink_ui::Language::English);
    }
    #[test] fn twelve_hour_edges() {
        let t = |hour, minute| LocalTime{year:2026,month:1,day:1,weekday:4,hour,minute};
        assert_eq!(format_time(&t(0, 5), false), "12:05 AM"); assert_eq!(format_time(&t(12, 0), false), "12:00 PM");
        assert_eq!(format_time(&t(9, 7), true), "09:07");
    }
    #[test] fn unset_clock_still_formats() { let t = LocalTime{year:1970,month:1,day:1,weekday:4,hour:0,minute:0}; assert_eq!(format_date(&t), "Thursday, 1 January"); }
    #[test] fn out_of_range_fields_do_not_panic() { let t = LocalTime{year:0,month:0,day:0,weekday:9,hour:30,minute:99}; let _ = format_date(&t); let _ = format_time(&t, true); let _ = format_time(&t, false); }
    #[test] fn local_now_is_sane() { let t = local_now(); assert!((1..=12).contains(&t.month) && t.weekday < 7 && t.hour < 24 && t.minute < 60); }
}
