use super::*;
use crate::date::{Date, Time};
use crate::model::{Event, Task};
use crate::recur::{Freq, Rule};

fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
fn t(h: u32, m: u32) -> Time { Time::new(h, m).unwrap() }
fn ev(uid: &str, summary: &str, date: Date, time: Option<(Time, Time)>, rule: Option<Rule>, exdates: Vec<Date>) -> Event {
    Event { uid: uid.into(), summary: summary.into(), date, time, rule, exdates }
}
fn all_day_event() -> Event { ev("a1", "Holiday", d(2026, 12, 11), None, None, vec![]) }
fn timed_event() -> Event { ev("t1", "Dentist", d(2026, 12, 11), Some((t(14, 30), t(15, 30))), None, vec![]) }
fn weekly_event() -> Event {
    let mut days = [false; 7];
    days[0] = true;
    days[2] = true;
    let rule = Rule { freq: Freq::Weekly { days }, until: Some(d(2027, 3, 1)) };
    ev("w1", "Swim", d(2026, 12, 14), Some((t(14, 30), t(15, 30))), Some(rule), vec![d(2026, 12, 16)])
}
fn monthly_event() -> Event { ev("m1", "Rent", d(2026, 1, 31), None, Some(Rule { freq: Freq::Monthly, until: None }), vec![]) }
fn yearly_event() -> Event { ev("y1", "Leap party", d(2028, 2, 29), Some((t(20, 0), t(23, 0))), Some(Rule { freq: Freq::Yearly, until: None }), vec![]) }

fn cal(lines: &[&str]) -> String {
    let mut s = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Other//EN\r\n");
    for l in lines { s.push_str(l); s.push_str("\r\n"); }
    s.push_str("END:VCALENDAR\r\n");
    s
}
fn wrap_in_vevent(folded: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:f1\r\nDTSTART;VALUE=DATE:20261211\r\n{folded}END:VEVENT\r\nEND:VCALENDAR\r\n")
}
fn mixed_calendar() -> String {
    cal(&[
        "BEGIN:VTIMEZONE", "TZID:Europe/Berlin", "BEGIN:STANDARD", "DTSTART:19701025T030000", "TZOFFSETFROM:+0200", "TZOFFSETTO:+0100", "END:STANDARD", "END:VTIMEZONE",
        "BEGIN:VEVENT", "UID:good", "DTSTAMP:20261201T000000Z", "SUMMARY:Good one", "DTSTART:20261211T143000", "DTEND:20261211T153000", "DESCRIPTION:ignored", "END:VEVENT",
        "BEGIN:VEVENT", "UID:every-other", "SUMMARY:Fortnightly", "DTSTART:20261211T090000", "DTEND:20261211T100000", "RRULE:FREQ=WEEKLY;INTERVAL=2", "END:VEVENT",
        "BEGIN:VEVENT", "UID:nostart", "SUMMARY:No start", "END:VEVENT",
    ])
}

// ---- brief tests ----

#[test]
fn roundtrip_all_kinds() {
    let events = vec![all_day_event(), weekly_event(), monthly_event(), yearly_event()];
    let parsed = parse_events(&write_events(&events, &[], 1_797_000_000));
    assert_eq!(parsed.items, events);
    assert!(parsed.kept.is_empty() && parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn written_shape() {
    let s = write_events(&[timed_event()], &[], 0);
    assert!(s.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//REVIVE//Revive v2//EN\r\n"));
    assert!(s.contains("DTSTART:20261211T143000\r\n"));
    assert!(s.contains("DTEND:20261211T153000\r\n"));
    assert!(s.contains("DTSTAMP:19700101T000000Z\r\n"));
    assert!(s.contains("UID:t1\r\n") && s.contains("SUMMARY:Dentist\r\n"));
    assert!(s.ends_with("END:VCALENDAR\r\n"));
}

#[test]
fn all_day_shape() {
    let s = write_events(&[all_day_event()], &[], 0);
    assert!(s.contains("DTSTART;VALUE=DATE:20261211\r\n"));
    assert!(s.contains("DTEND;VALUE=DATE:20261212\r\n"));
}

#[test]
fn rrule_shape() {
    let s = write_events(&[weekly_event()], &[], 0);
    assert!(s.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20270301T235959\r\n"));
    assert!(s.contains("EXDATE:20261216T143000\r\n"));
}

#[test]
fn escaping_roundtrip() {
    let t = "Call Sam, re: plan; path C:\\x\nline 2";
    assert_eq!(unescape_text(&escape_text(t)), t);
    assert_eq!(escape_text("a,b;c"), "a\\,b\\;c");
}

#[test]
fn folding() {
    let long = format!("SUMMARY:{}", "é".repeat(60));
    let f = fold_line(&long);
    for l in f.split("\r\n").filter(|l| !l.is_empty()) {
        assert!(l.len() <= 75);
    }
    assert_eq!(parse_events(&wrap_in_vevent(&f)).items[0].summary, "é".repeat(60));
}

#[test]
fn damaged_input_never_panics() {
    for text in [
        "",
        "garbage",
        "BEGIN:VEVENT\r\nSUMMARY:x\r\n",
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:no start\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    ] {
        let _ = parse_events(text);
        let _ = parse_tasks(text);
    }
}

#[test]
fn unusable_blocks_are_kept() {
    let p = parse_events(&mixed_calendar());
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.items[0].uid, "good");
    assert_eq!(p.kept.len(), 3);
    assert_eq!(p.warnings.len(), 3);
    let again = parse_events(&write_events(&p.items, &p.kept, 0));
    assert_eq!(again.kept, p.kept);
    assert_eq!(again.items, p.items);
}

#[test]
fn lf_only_and_lowercase_tolerated() {
    let lf = mixed_calendar().replace("\r\n", "\n").replace("DTSTART", "dtstart");
    assert_eq!(parse_events(&lf).items.len(), 1);
}

#[test]
fn tasks_roundtrip() {
    let tasks = vec![
        Task { uid: "k1".into(), summary: "Buy milk".into(), due: Some(d(2026, 12, 12)), done: false, completed_stamp: None },
        Task { uid: "k2".into(), summary: "Read, think; write".into(), due: None, done: false, completed_stamp: None },
        Task { uid: "k3".into(), summary: "Done thing".into(), due: None, done: true, completed_stamp: Some("20261210T080000Z".into()) },
    ];
    let s = write_tasks(&tasks, &[], 0);
    assert_eq!(parse_tasks(&s).items, tasks);
    assert!(s.contains("STATUS:COMPLETED\r\n") && s.contains("DUE;VALUE=DATE:20261212\r\n"));
    assert!(s.contains("STATUS:NEEDS-ACTION\r\n") && s.contains("COMPLETED:20261210T080000Z\r\n"));
    assert!(s.contains("BEGIN:VTODO\r\n") && s.contains("DTSTAMP:19700101T000000Z\r\n"));
}

#[test]
fn big_file_is_fine() {
    let many: Vec<Event> = (0..5000)
        .map(|i| ev(&format!("uid-{i}"), &format!("Event number {i} with a reasonably long title"), d(2026, 1, 1).add_days(i), Some((t(9, 0), t(10, 0))), None, vec![]))
        .collect();
    assert_eq!(parse_events(&write_events(&many, &[], 0)).items.len(), 5000);
}

// ---- edges ----

#[test]
fn every_line_is_folded_and_crlf() {
    let long = ev("x".repeat(200).as_str(), &"Ünïcødé, words; more\n".repeat(10), d(2026, 12, 11), None, None, vec![]);
    let s = write_events(std::slice::from_ref(&long), &[], 0);
    assert!(s.ends_with("\r\n"));
    for l in s.split("\r\n") {
        assert!(l.len() <= 75, "{l}");
        assert!(!l.contains('\n') && !l.contains('\r'));
    }
    assert_eq!(parse_events(&s).items, vec![long]);
}

#[test]
fn fold_short_line_and_ascii_boundaries() {
    assert_eq!(fold_line("UID:1"), "UID:1\r\n");
    let s = "A".repeat(75);
    assert_eq!(fold_line(&s), format!("{s}\r\n"));
    let s = "A".repeat(76);
    assert_eq!(fold_line(&s), format!("{}\r\n A\r\n", "A".repeat(75)));
    let s = "A".repeat(75 + 74 + 1);
    assert_eq!(fold_line(&s), format!("{}\r\n {}\r\n A\r\n", "A".repeat(75), "A".repeat(74)));
}

#[test]
fn unescape_is_lenient() {
    assert_eq!(unescape_text("a\\Nb"), "a\nb");
    assert_eq!(unescape_text("trailing\\"), "trailing\\");
    assert_eq!(unescape_text("odd\\x"), "odd\\x");
    assert_eq!(unescape_text("é\\,ü"), "é,ü");
}

#[test]
fn text_with_specials_roundtrips_through_file() {
    let mut e = all_day_event();
    e.summary = "Call Sam, re: plan; path C:\\x\nline 2".into();
    e.uid = "id;with,odd\\chars".into();
    assert_eq!(parse_events(&write_events(&[e.clone()], &[], 0)).items, vec![e]);
}

#[test]
fn an_event_past_midnight_ends_on_the_next_day() {
    let e = Event { uid: "p".into(), summary: "Party".into(), date: d(2026, 12, 31), time: Some((t(22, 0), t(2, 0))), rule: None, exdates: vec![] };
    let text = write_events(std::slice::from_ref(&e), &[], 0);
    assert!(text.contains("DTSTART:20261231T220000\r\nDTEND:20270101T020000\r\n"), "{text}");
    assert_eq!(parse_events(&text).items, [e]);
}

#[test]
fn weekly_without_byday_roundtrips() {
    let e = ev("w0", "Any", d(2026, 12, 11), None, Some(Rule { freq: Freq::Weekly { days: [false; 7] }, until: Some(d(2027, 1, 1)) }), vec![d(2026, 12, 18)]);
    let s = write_events(std::slice::from_ref(&e), &[], 0);
    assert!(s.contains("RRULE:FREQ=WEEKLY;UNTIL=20270101\r\n"));
    assert!(s.contains("EXDATE;VALUE=DATE:20261218\r\n"));
    assert_eq!(parse_events(&s).items, vec![e]);
}

#[test]
fn foreign_rrule_forms_accepted() {
    let p = parse_events(&cal(&[
        "BEGIN:VEVENT", "UID:r1", "SUMMARY:x", "DTSTART:20261211T090000", "DTEND:20261211T100000",
        "RRULE:until=20270101T225959Z;freq=weekly;byday=fr,mo;INTERVAL=1;WKST=SU", "EXDATE:20261218T090000,20261225T090000", "EXDATE;VALUE=DATE:20270101", "END:VEVENT",
    ]));
    assert!(p.kept.is_empty(), "{:?}", p.warnings);
    let e = &p.items[0];
    let mut days = [false; 7];
    days[0] = true;
    days[4] = true;
    assert_eq!(e.rule, Some(Rule { freq: Freq::Weekly { days }, until: Some(d(2027, 1, 1)) }));
    assert_eq!(e.exdates, vec![d(2026, 12, 18), d(2026, 12, 25), d(2027, 1, 1)]);
}

#[test]
fn outside_the_subset_is_kept() {
    let bad: &[&[&str]] = &[
        &["DTSTART;TZID=Europe/Berlin:20261211T090000", "DTEND;TZID=Europe/Berlin:20261211T100000"],
        &["DTSTART:20261211T090000Z", "DTEND:20261211T100000Z"],
        &["DTSTART:20261211T090000"],
        &["DTSTART:20261211T090000", "DTEND:20261212T100000"],
        &["DTSTART:20261211T090000", "DTEND:20261211T080000"],
        &["DTSTART:20261211T090000", "DTEND;VALUE=DATE:20261212"],
        &["DTSTART;VALUE=DATE:20261211", "DTEND;VALUE=DATE:20261214"],
        &["DTSTART;VALUE=DATE:20261211", "DTEND;VALUE=DATE:20261211"],
        &["DTSTART;VALUE=DATE:09991211"],
        &["DTSTART;VALUE=DATE:20261311"],
        &["DTSTART;VALUE=DATE:20261211", "DURATION:P1D"],
        &["DTSTART;VALUE=DATE:20261211", "RDATE;VALUE=DATE:20261220"],
        &["DTSTART;VALUE=DATE:20261211", "RECURRENCE-ID;VALUE=DATE:20261211"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=DAILY;COUNT=3"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=HOURLY"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=MONTHLY;BYDAY=1MO"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=WEEKLY;BYDAY=2MO"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:BYDAY=MO"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=DAILY;FREQ=WEEKLY"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=DAILY;UNTIL=2027"],
        &["DTSTART;VALUE=DATE:20261211", "RRULE:FREQ=DAILY", "RRULE:FREQ=WEEKLY"],
        &["DTSTART;VALUE=DATE:20261211", "EXDATE:20261212T090000Z"],
        &["DTSTART;VALUE=DATE:20261211", "EXDATE;TZID=X:20261212T090000"],
        &["DTSTART;VALUE=DATE:20261211", "DTSTART;VALUE=DATE:20261212"],
        &["DTSTART;VALUE=DATE:20261211", "this line is garbage"],
        &["SUMMARY:no start"],
    ];
    for props in bad {
        let mut lines = vec!["BEGIN:VEVENT", "UID:b"];
        lines.extend_from_slice(props);
        lines.push("END:VEVENT");
        let text = cal(&lines);
        let p = parse_events(&text);
        assert!(p.items.is_empty(), "accepted {props:?}");
        assert_eq!(p.kept.len(), 1, "{props:?}");
        assert_eq!(p.warnings.len(), 1, "{props:?}");
        let again = parse_events(&write_events(&[], &p.kept, 0));
        assert_eq!(again.kept, p.kept, "{props:?}");
    }
}

#[test]
fn missing_uid_is_kept() {
    let p = parse_events(&cal(&["BEGIN:VEVENT", "SUMMARY:x", "DTSTART;VALUE=DATE:20261211", "END:VEVENT"]));
    assert!(p.items.is_empty() && p.kept.len() == 1);
}

#[test]
fn all_day_without_dtend_and_date_only_start() {
    let p = parse_events(&cal(&["BEGIN:VEVENT", "UID:u", "DTSTART:20261211", "END:VEVENT"]));
    assert_eq!(p.items, vec![ev("u", "", d(2026, 12, 11), None, None, vec![])]);
}

#[test]
fn nested_alarm_and_unknown_properties_are_ignored() {
    let p = parse_events(&cal(&[
        "BEGIN:VEVENT", "UID:u", "SUMMARY;LANGUAGE=en:Hi", "DTSTART;VALUE=DATE:20261211", "LOCATION:Home", "X-FOO;X-P=\"a:b\":c",
        "BEGIN:VALARM", "ACTION:DISPLAY", "TRIGGER:-PT15M", "END:VALARM", "END:VEVENT",
    ]));
    assert!(p.kept.is_empty(), "{:?}", p.warnings);
    assert_eq!(p.items[0].summary, "Hi");
}

#[test]
fn other_components_and_calendar_lines_are_kept() {
    let text = cal(&["METHOD:PUBLISH", "X-WR-CALNAME:Mine", "BEGIN:VTODO", "UID:k", "SUMMARY:task", "END:VTODO", "BEGIN:VEVENT", "UID:e", "DTSTART;VALUE=DATE:20261211", "END:VEVENT"]);
    let p = parse_events(&text);
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.kept, vec!["METHOD:PUBLISH\r\n".to_string(), "X-WR-CALNAME:Mine\r\n".into(), "BEGIN:VTODO\r\nUID:k\r\nSUMMARY:task\r\nEND:VTODO\r\n".into()]);
    let q = parse_tasks(&text);
    assert_eq!(q.items.len(), 1);
    assert_eq!(q.kept.len(), 3);
    let again = parse_tasks(&write_tasks(&q.items, &q.kept, 0));
    assert_eq!((again.items, again.kept), (q.items, q.kept));
}

#[test]
fn kept_text_is_verbatim_and_refolded() {
    let long_value = "x".repeat(200);
    let text = format!("BEGIN:VCALENDAR\r\nBEGIN:VJOURNAL\r\nUID:j\r\nDESCRIPTION:{}\r\n {}\r\nEND:VJOURNAL\r\nEND:VCALENDAR\r\n", &long_value[..60], &long_value[60..]);
    let p = parse_events(&text);
    assert_eq!(p.kept, vec![format!("BEGIN:VJOURNAL\r\nUID:j\r\nDESCRIPTION:{long_value}\r\nEND:VJOURNAL\r\n")]);
    let s = write_events(&[], &p.kept, 0);
    assert!(s.split("\r\n").all(|l| l.len() <= 75));
    assert_eq!(parse_events(&s).kept, p.kept);
}

#[test]
fn unterminated_blocks_are_closed_and_stable() {
    let p = parse_events("BEGIN:VCALENDAR\r\nBEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:STANDARD\r\nEND:VCALENDAR\r\n");
    assert_eq!(p.kept, vec!["BEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:STANDARD\r\nEND:VTIMEZONE\r\n".to_string()]);
    assert_eq!(parse_events(&write_events(&[], &p.kept, 0)).kept, p.kept);
    // A truncated but otherwise complete event is still read.
    let p = parse_events("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:u\r\nDTSTART;VALUE=DATE:20261211\r\n");
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.warnings.len(), 1);
    let p = parse_events("BEGIN:VEVENT\r\nSUMMARY:x\r\n");
    assert_eq!(p.kept, vec!["BEGIN:VEVENT\r\nSUMMARY:x\r\nEND:VEVENT\r\n".to_string()]);
}

#[test]
fn garbage_is_kept_and_stray_ends_dropped() {
    let p = parse_events("garbage\n  leading space\nEND:VEVENT\n\u{feff}");
    assert!(p.items.is_empty());
    assert_eq!(p.kept, vec!["garbage leading space\r\n".to_string(), "\u{feff}\r\n".into()]);
    let p = parse_events("\u{feff}BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n");
    assert!(p.kept.is_empty() && p.warnings.is_empty());
}

#[test]
fn continuation_without_previous_line_does_not_start_with_space() {
    let p = parse_events("  \t indented\r\n");
    assert_eq!(p.kept, vec!["indented\r\n".to_string()]);
}

#[test]
fn hostile_inputs_never_panic() {
    let samples = [
        "BEGIN:VEVENT\r\nUID:é\r\nDTSTART:ééééééééTéééééé\r\nEND:VEVENT\r\n",
        "BEGIN:VEVENT\r\nUID:x\r\nDTSTART;VALUE=DATE:2026121é\r\nRRULE:FREQ=WEEKLY;BYDAY=é,MO;UNTIL=ééééé\r\nEND:VEVENT\r\n",
        "BEGIN:\r\nEND:\r\n:\r\n;\r\n;;:\r\n\"\r\nX;P=\"unterminated:value\r\n",
        "BEGIN:VEVENT\r\nBEGIN:VEVENT\r\nEND:VALARM\r\nEND:VEVENT\r\n",
        "BEGIN:VTODO\r\nUID:x\r\nDUE:99999999\r\nSTATUS:\r\nEND:VTODO\r\n",
        "\r\r\r\n\n\n \n\t\n",
        "BEGIN:VCALENDAR\rBEGIN:VEVENT\rUID:x\rEND:VEVENT\rEND:VCALENDAR\r",
    ];
    for text in samples {
        let p = parse_events(text);
        let again = parse_events(&write_events(&p.items, &p.kept, 0));
        assert_eq!(again.kept, p.kept, "{text:?}");
        let q = parse_tasks(text);
        let again = parse_tasks(&write_tasks(&q.items, &q.kept, 0));
        assert_eq!(again.kept, q.kept, "{text:?}");
    }
}

#[test]
fn tasks_subset() {
    let ok = parse_tasks(&cal(&["BEGIN:VTODO", "UID:a", "SUMMARY:x", "DUE:20261212", "END:VTODO", "BEGIN:VTODO", "UID:b", "SUMMARY:y", "STATUS:completed", "END:VTODO"]));
    assert_eq!(ok.items, vec![
        Task { uid: "a".into(), summary: "x".into(), due: Some(d(2026, 12, 12)), done: false, completed_stamp: None },
        Task { uid: "b".into(), summary: "y".into(), due: None, done: true, completed_stamp: None },
    ]);
    for bad in [&["DUE:20261212T090000"][..], &["DUE;VALUE=DATE:2026"], &["STATUS:CANCELLED"], &["RRULE:FREQ=DAILY"], &["DUE;TZID=X:20261212"]] {
        let mut lines = vec!["BEGIN:VTODO", "UID:k"];
        lines.extend_from_slice(bad);
        lines.push("END:VTODO");
        let p = parse_tasks(&cal(&lines));
        assert!(p.items.is_empty() && p.kept.len() == 1, "{bad:?}");
    }
}

#[test]
fn open_task_does_not_write_completed() {
    let task = Task { uid: "k".into(), summary: "x".into(), due: None, done: false, completed_stamp: Some("20261210T080000Z".into()) };
    let s = write_tasks(&[task], &[], 0);
    assert!(!s.contains("COMPLETED:"));
}

#[test]
fn out_of_range_years_are_not_written() {
    let mut e = all_day_event();
    e.date = Date { year: 999, month: 1, day: 1 };
    let mut u = monthly_event();
    u.rule = Some(Rule { freq: Freq::Monthly, until: Some(Date { year: 10000, month: 1, day: 1 }) });
    let mut x = timed_event();
    x.exdates = vec![Date { year: -5, month: 1, day: 1 }];
    let s = write_events(&[e, u, x, yearly_event()], &[], 0);
    assert_eq!(parse_events(&s).items, vec![yearly_event()]);
    let task = Task { uid: "k".into(), summary: "x".into(), due: Some(Date { year: 12026, month: 1, day: 1 }), done: false, completed_stamp: None };
    assert!(parse_tasks(&write_tasks(&[task], &[], 0)).items.is_empty());
}

// ---- review fix round 1 ----

/// Every SUMMARY value in `input` is still in the file written after reading it.
fn assert_nothing_lost(input: &str) {
    let p = parse_events(input);
    let out = write_events(&p.items, &p.kept, 0);
    let again = parse_events(&out);
    for line in super::lines::unfold(input) {
        if let Some(v) = line.strip_prefix("SUMMARY:") {
            assert!(out.contains(&format!("SUMMARY:{v}\r\n")), "lost {v} in {out}");
        }
    }
    assert_eq!(again.items, p.items);
    assert_eq!(again.kept, p.kept);
}

fn ev_lines<'a>(uid: &'a str, summary: &'a str) -> Vec<&'a str> {
    vec!["BEGIN:VEVENT", uid, summary, "DTSTART;VALUE=DATE:20261211"]
}

#[test]
fn wrong_end_does_not_swallow_later_events() {
    let mut lines = ev_lines("UID:a", "SUMMARY:A");
    lines.push("END:VTODO");
    for (u, s) in [("UID:b", "SUMMARY:B"), ("UID:c", "SUMMARY:C")] {
        lines.extend(ev_lines(u, s));
        lines.push("END:VEVENT");
    }
    let text = cal(&lines);
    let p = parse_events(&text);
    let uids: Vec<&str> = p.items.iter().map(|e| e.uid.as_str()).collect();
    assert_eq!(uids, ["a", "b", "c"]);
    assert_nothing_lost(&text);
}

#[test]
fn missing_end_does_not_swallow_later_events() {
    let mut lines = ev_lines("UID:a", "SUMMARY:A");
    for (u, s) in [("UID:b", "SUMMARY:B"), ("UID:c", "SUMMARY:C")] {
        lines.extend(ev_lines(u, s));
        lines.push("END:VEVENT");
    }
    let text = cal(&lines);
    assert_eq!(parse_events(&text).items.len(), 3);
    assert_nothing_lost(&text);
}

#[test]
fn damaged_nesting_is_kept_not_read() {
    // An alarm that never ends, then more events.
    let mut lines = ev_lines("UID:a", "SUMMARY:A");
    lines.extend(["BEGIN:VALARM", "ACTION:DISPLAY", "SUMMARY:alarm text"]);
    lines.extend(ev_lines("UID:b", "SUMMARY:B"));
    lines.push("END:VEVENT");
    let text = cal(&lines);
    let p = parse_events(&text);
    assert_eq!(p.items.iter().map(|e| e.uid.as_str()).collect::<Vec<_>>(), ["b"]);
    assert_eq!(p.kept.len(), 1);
    assert_nothing_lost(&text);
    // Truncated inside a nested component at the end of the file: kept too.
    let p = parse_events("BEGIN:VEVENT\r\nUID:u\r\nDTSTART;VALUE=DATE:20261211\r\nBEGIN:VALARM\r\n");
    assert!(p.items.is_empty() && p.kept.len() == 1);
}

#[test]
fn last_day_of_year_9999_is_not_written() {
    let mut e = all_day_event();
    e.date = d(9999, 12, 31);
    let mut f = all_day_event();
    f.date = d(9999, 12, 30);
    let s = write_events(&[e, f.clone()], &[], 0);
    assert!(!s.contains("10000"), "{s}");
    let p = parse_events(&s);
    assert_eq!((p.items, p.kept.len()), (vec![f], 0));
}

#[test]
fn done_task_without_stamp_gets_now() {
    let task = Task { uid: "k".into(), summary: "x".into(), due: None, done: true, completed_stamp: None };
    let s = write_tasks(&[task], &[], 1_797_000_000);
    assert!(s.contains("COMPLETED:20261211T144000Z\r\n"));
    assert_eq!(parse_tasks(&s).items[0].completed_stamp.as_deref(), Some("20261211T144000Z"));
}

#[test]
fn empty_uid_is_missing() {
    let p = parse_events(&cal(&["BEGIN:VEVENT", "UID:", "DTSTART;VALUE=DATE:20261211", "END:VEVENT"]));
    assert!(p.items.is_empty() && p.kept.len() == 1);
    let q = parse_tasks(&cal(&["BEGIN:VTODO", "UID: ", "SUMMARY:x", "END:VTODO"]));
    assert!(q.items.is_empty() && q.kept.len() == 1);
}
