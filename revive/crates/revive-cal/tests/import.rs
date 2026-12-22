//! Calendar files from other programs, shown in the Kindle's own time zone (here: UTC+1,
//! +2 in summer 2027).
use revive_cal::{import_events, Date, Occurrence, Time};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

/// Rome's clock, near enough for these tests.
fn rome(unix: i64) -> (Date, Time) {
    let summer = |y| (d(y, 3, 28).days_since_epoch() * 86_400 + 3600)..(d(y, 10, 31).days_since_epoch() * 86_400 + 3600);
    let local = unix + if summer(2027).contains(&unix) { 7200 } else { 3600 };
    let secs = local.rem_euclid(86_400) as u32;
    (Date::from_days_since_epoch(local.div_euclid(86_400)), Time::new(secs / 3600, secs / 60 % 60).unwrap())
}

const NEW_YORK: &str = "BEGIN:VTIMEZONE\nTZID:America/New_York\nBEGIN:DAYLIGHT\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nDTSTART:20070311T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\nEND:DAYLIGHT\nBEGIN:STANDARD\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nDTSTART:20071104T020000\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nEND:VTIMEZONE\n";
const EUROPE: &str = "BEGIN:VTIMEZONE\nTZID:W. Europe Standard Time\nBEGIN:STANDARD\nDTSTART:16010101T030000\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:16010101T020000\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE\n";

fn load(body: &str, from: Date, to: Date) -> (Vec<Occurrence>, Vec<String>) {
    let text = format!("BEGIN:VCALENDAR\nVERSION:2.0\nX-WR-CALNAME:Work\n{body}END:VCALENDAR\n");
    import_events(&text.replace('\n', "\r\n"), from, to, &rome)
}

fn event(props: &str) -> String {
    format!("BEGIN:VEVENT\nUID:a@google.com\nSUMMARY:Call\n{props}\nEND:VEVENT\n")
}

/// `2026-12-23 09:00-10:00`, `2026-12-23 all day`.
fn show(list: &[Occurrence]) -> Vec<String> {
    let line = |o: &Occurrence| {
        let day = format!("{:04}-{:02}-{:02}", o.date.year, o.date.month, o.date.day);
        match o.time {
            None => format!("{day} all day"),
            Some((a, b)) => format!("{day} {:02}:{:02}-{:02}:{:02}", a.hour, a.minute, b.hour, b.minute),
        }
    };
    list.iter().map(line).collect()
}

fn dates(body: &str, from: Date, to: Date) -> Vec<String> {
    let (list, warnings) = load(body, from, to);
    assert_eq!(warnings, Vec::<String>::new(), "{body}");
    show(&list)
}

fn winter(props: &str) -> Vec<String> {
    dates(&event(props), d(2026, 12, 1), d(2027, 2, 28))
}

#[test]
fn a_single_event_in_utc_and_in_another_zone() {
    assert_eq!(winter("DTSTART:20261223T080000Z\nDTEND:20261223T090000Z"), ["2026-12-23 09:00-10:00"]);
    let ny = format!("{NEW_YORK}{}", event("DTSTART;TZID=America/New_York:20261223T100000\nDTEND;TZID=America/New_York:20261223T113000"));
    assert_eq!(dates(&ny, d(2026, 12, 1), d(2026, 12, 31)), ["2026-12-23 16:00-17:30"]);
    // Two weeks a year the clocks change apart: 5 hours, not 6.
    let ny = format!("{}{NEW_YORK}", event("DTSTART;TZID=\"America/New_York\":20270315T100000\nDTEND;TZID=America/New_York:20270315T110000"));
    assert_eq!(dates(&ny, d(2027, 3, 1), d(2027, 3, 31)), ["2027-03-15 15:00-16:00"]);
}

#[test]
fn a_series_keeps_its_local_hour_over_the_clock_change() {
    let weekly = "DTSTART;TZID=W. Europe Standard Time:20250106T090000\nDTEND;TZID=W. Europe Standard Time:20250106T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO;WKST=SU";
    assert_eq!(
        dates(&format!("{EUROPE}{}", event(weekly)), d(2027, 3, 20), d(2027, 4, 5)),
        ["2027-03-22 09:00-09:30", "2027-03-29 09:00-09:30", "2027-04-05 09:00-09:30"]
    );
}

#[test]
fn a_floating_time_is_local() {
    assert_eq!(winter("DTSTART:20261223T080000\nDTEND:20261223T090000"), ["2026-12-23 08:00-09:00"]);
}

#[test]
fn lengths() {
    assert_eq!(winter("DTSTART:20261223T080000\nDURATION:PT1H30M"), ["2026-12-23 08:00-09:30"]);
    assert_eq!(winter("DTSTART:20261223T080000"), ["2026-12-23 08:00-08:00"]);
    assert_eq!(winter("DTSTART;VALUE=DATE:20261223\nDURATION:P2D"), ["2026-12-23 all day", "2026-12-24 all day"]);
    assert_eq!(winter("DTSTART;VALUE=DATE:20261223"), ["2026-12-23 all day"]);
    // Three days off: the end day is not part of it.
    assert_eq!(winter("DTSTART;VALUE=DATE:20261230\nDTEND;VALUE=DATE:20270102"), ["2026-12-30 all day", "2026-12-31 all day", "2027-01-01 all day"]);
}

#[test]
fn past_midnight_and_over_days() {
    // A party is on its first day; the end says the rest.
    assert_eq!(winter("DTSTART:20261231T220000\nDTEND:20270101T020000"), ["2026-12-31 22:00-02:00"]);
    assert_eq!(winter("DTSTART:20261231T220000\nDTEND:20270101T000000"), ["2026-12-31 22:00-00:00"]);
    // A trip is on every day it touches.
    assert_eq!(winter("DTSTART:20261228T180000\nDTEND:20261230T100000"), ["2026-12-28 18:00-23:59", "2026-12-29 all day", "2026-12-30 00:00-10:00"]);
}

#[test]
fn repeats() {
    let w = |rule: &str| winter(&format!("DTSTART;VALUE=DATE:20261201\nRRULE:{rule}"));
    let days = |list: &[&str]| list.iter().map(|s| format!("{s} all day")).collect::<Vec<_>>();
    assert_eq!(w("FREQ=DAILY;INTERVAL=10;COUNT=3"), days(&["2026-12-01", "2026-12-11", "2026-12-21"]));
    // 1 December 2026 is a Tuesday.
    assert_eq!(w("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;UNTIL=20261230"), days(&["2026-12-01", "2026-12-03", "2026-12-15", "2026-12-17", "2026-12-29"]));
    assert_eq!(w("FREQ=MONTHLY;BYDAY=1TU"), days(&["2026-12-01", "2027-01-05", "2027-02-02"]));
    assert_eq!(w("FREQ=MONTHLY;BYDAY=-1FR"), days(&["2026-12-01", "2026-12-25", "2027-01-29", "2027-02-26"]));
    assert_eq!(w("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1"), days(&["2026-12-01", "2026-12-31", "2027-01-29", "2027-02-26"]));
    assert_eq!(w("FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3"), days(&["2026-12-01", "2026-12-31", "2027-01-31"]));
    assert_eq!(w("FREQ=MONTHLY;INTERVAL=2"), days(&["2026-12-01", "2027-02-01"]));
    assert_eq!(w("FREQ=YEARLY"), days(&["2026-12-01"]));
    let birthday = event("DTSTART;VALUE=DATE:19900210\nDTEND;VALUE=DATE:19900211\nRRULE:FREQ=YEARLY");
    assert_eq!(dates(&birthday, d(2026, 12, 1), d(2028, 3, 1)), days(&["2027-02-10", "2028-02-10"]));
    let thanksgiving = event("DTSTART;VALUE=DATE:20201126\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH");
    assert_eq!(dates(&thanksgiving, d(2026, 1, 1), d(2027, 12, 31)), days(&["2026-11-26", "2027-11-25"]));
}

#[test]
fn a_count_begun_long_ago_is_over() {
    let old = event("DTSTART;VALUE=DATE:20200101\nRRULE:FREQ=DAILY;COUNT=10");
    assert_eq!(dates(&old, d(2020, 1, 9), d(2027, 1, 1)).len(), 2);
}

#[test]
fn the_end_of_a_series_is_exact() {
    // 22:00 in Rome is 21:00 UTC: the 23rd is the last one.
    let s = "DTSTART:20261221T210000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;UNTIL=20261223T210000Z";
    assert_eq!(winter(s).len(), 3);
    let s = "DTSTART:20261221T210000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;UNTIL=20261223T205959Z";
    assert_eq!(winter(s).len(), 2);
}

#[test]
fn left_out_moved_and_cancelled_ones() {
    let series = "DTSTART;TZID=America/New_York:20261221T100000\nDTEND;TZID=America/New_York:20261221T110000\nRRULE:FREQ=DAILY;COUNT=5\nEXDATE;TZID=America/New_York:20261222T100000";
    let moved = "BEGIN:VEVENT\nUID:a@google.com\nSUMMARY:Moved\nRECURRENCE-ID:20261223T150000Z\nDTSTART:20261223T180000Z\nDTEND:20261223T190000Z\nEND:VEVENT\n";
    let gone = "BEGIN:VEVENT\nUID:a@google.com\nSTATUS:CANCELLED\nRECURRENCE-ID;TZID=America/New_York:20261224T100000\nDTSTART;TZID=America/New_York:20261224T100000\nEND:VEVENT\n";
    let body = format!("{NEW_YORK}{moved}{}{gone}", event(series));
    let (list, warnings) = load(&body, d(2026, 12, 1), d(2026, 12, 31));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(show(&list), ["2026-12-21 16:00-17:00", "2026-12-23 19:00-20:00", "2026-12-25 16:00-17:00"]);
    assert_eq!(list[1].summary, "Moved");
    assert_eq!(winter("DTSTART:20261223T080000\nSTATUS:CANCELLED"), Vec::<String>::new());
    assert_eq!(winter("DTSTART;VALUE=DATE:20261223\nRDATE;VALUE=DATE:20270105,20270107"), ["2026-12-23 all day", "2027-01-05 all day", "2027-01-07 all day"]);
}

#[test]
fn what_cannot_be_read_is_said_and_never_hides_the_rest() {
    let body = format!(
        "{}{}{}{}garbage\n",
        event("DTSTART:nonsense"),
        event("DTSTART;TZID=Mars/Base:20261223T080000"),
        event("DTSTART;VALUE=DATE:20261224\nRRULE:FREQ=HOURLY"),
        event("DTSTART;VALUE=DATE:20261225")
    );
    let (list, warnings) = load(&body, d(2026, 12, 1), d(2026, 12, 31));
    // An unknown zone is shown as written; a rule Revive does not know shows its first day.
    assert_eq!(show(&list), ["2026-12-23 08:00-08:00", "2026-12-24 all day", "2026-12-25 all day"]);
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert_eq!(load("", d(2026, 1, 1), d(2026, 12, 31)).0, vec![]);
}

#[test]
fn hostile_numbers_do_not_hang_or_panic() {
    for props in [
        "DTSTART:20261223T080000\nDURATION:P99999999999999999D",
        "DTSTART;VALUE=DATE:10000101\nDTEND;VALUE=DATE:99991231",
        "DTSTART;VALUE=DATE:10000101\nRRULE:FREQ=DAILY;INTERVAL=0",
        "DTSTART;VALUE=DATE:10000101\nRRULE:FREQ=DAILY;COUNT=99999999999",
        "DTSTART;VALUE=DATE:20261223\nRRULE:FREQ=MONTHLY;BYDAY=99MO,XX;BYMONTHDAY=0,-99",
        "DTSTART;VALUE=DATE:20261223\nDURATION:-P5D",
        "DTSTART:20261223T080000\nDTEND:20261222T080000",
    ] {
        assert!(load(&event(props), d(2026, 12, 1), d(2026, 12, 31)).0.len() <= 31, "{props}");
    }
}
