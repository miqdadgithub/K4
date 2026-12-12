use super::*;
use crate::date::{Date, Time};
use crate::model::{Event, Task};
use crate::recur::{Freq, Rule};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
fn t(h: u32, m: u32) -> Time { Time::new(h, m).unwrap() }
fn ev(summary: &str, date: Date, time: Option<(Time, Time)>) -> Event {
    Event { uid: String::new(), summary: summary.into(), date, time, rule: None, exdates: vec![] }
}
fn weekly_mondays(summary: &str, from: Date) -> Event {
    let mut days = [false; 7];
    days[0] = true;
    Event { rule: Some(Rule { freq: Freq::Weekly { days }, until: None }), ..ev(summary, from, Some((t(18, 0), t(19, 0)))) }
}
fn task(summary: &str, due: Option<Date>) -> Task {
    Task { uid: String::new(), summary: summary.into(), due, done: false, completed_stamp: None }
}
fn names(o: Vec<Occurrence>) -> Vec<String> { o.into_iter().map(|o| o.summary).collect() }

/// A fresh directory per test (tests run in parallel), removed on drop.
struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-cal-store-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn join(&self, s: &str) -> PathBuf { self.0.join(s) }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = set_readonly(&self.0, false);
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn set_readonly(p: &Path, ro: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(if ro { 0o555 } else { 0o755 }))
}
/// Root ignores directory permissions; such tests skip themselves.
fn can_write_anyway(dir: &Path) -> bool {
    let probe = dir.join("probe");
    let ok = fs::write(&probe, b"x").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

// ---------------------------------------------------------------- brief tests

#[test]
fn missing_file_is_empty() {
    let dir = TempDir::new("missing");
    let (s, w) = CalendarStore::load(&dir.join("calendar.ics"));
    assert!(s.events().is_empty() && w.is_empty());
    let (ts, w) = TaskStore::load(&dir.join("tasks.ics"));
    assert!(ts.tasks().is_empty() && w.is_empty());
}

#[test]
fn add_saves_and_reloads() {
    let dir = TempDir::new("add");
    let p = dir.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    let uid = s.add(ev("Dentist", d(2026, 12, 14), Some((t(9, 0), t(10, 0))))).unwrap();
    assert!(!uid.is_empty());
    let (r, w) = CalendarStore::load(&p);
    assert!(w.is_empty());
    assert_eq!(r.on(d(2026, 12, 14))[0].summary, "Dentist");
    assert_eq!(r.on(d(2026, 12, 14))[0].uid, uid);
}

#[test]
fn this_one_vs_all() {
    let dir = TempDir::new("one-vs-all");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let uid = s.add(weekly_mondays("Choir", d(2026, 12, 7))).unwrap();
    let moved = ev("Choir (moved)", d(2026, 12, 15), Some((t(19, 0), t(20, 0))));
    let new = s.update_one(&uid, d(2026, 12, 14), moved).unwrap();
    assert_ne!(new, uid);
    assert!(s.on(d(2026, 12, 14)).iter().all(|o| o.uid == new));
    assert_eq!(s.on(d(2026, 12, 15))[0].uid, new);
    assert_eq!(s.on(d(2026, 12, 21))[0].uid, uid);
    s.delete_one(&uid, d(2026, 12, 21)).unwrap();
    assert!(s.on(d(2026, 12, 21)).is_empty());
    assert_eq!(s.on(d(2026, 12, 28))[0].uid, uid);
    s.delete_all(&uid).unwrap();
    assert!(s.on(d(2026, 12, 28)).is_empty());
    assert_eq!(s.events().len(), 1);
}

#[test]
fn ordering_in_a_day() {
    let dir = TempDir::new("order");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let day = d(2026, 12, 14);
    s.add(ev("A", day, Some((t(14, 0), t(15, 0))))).unwrap();
    s.add(ev("C", day, Some((t(9, 0), t(10, 0))))).unwrap();
    s.add(ev("B", day, None)).unwrap();
    assert_eq!(names(s.on(day)), ["B", "C", "A"]);
}

#[test]
fn month_marks() {
    let dir = TempDir::new("marks");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let mut once = weekly_mondays("Twice", d(2026, 12, 7));
    once.rule.as_mut().unwrap().until = Some(d(2026, 12, 14));
    s.add(once).unwrap();
    s.add(ev("Also 14th", d(2026, 12, 14), None)).unwrap();
    s.add(ev("November", d(2026, 11, 30), None)).unwrap();
    assert_eq!(s.days_with_events(2026, 12), vec![d(2026, 12, 7), d(2026, 12, 14)]);
    assert!(s.days_with_events(2026, 13).is_empty());
}

#[test]
fn backup_and_no_tmp_left() {
    let dir = TempDir::new("backup");
    let p = dir.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    s.add(ev("a", d(2026, 12, 1), None)).unwrap();
    assert!(!p.with_file_name("calendar.ics.bak").exists());
    s.add(ev("b", d(2026, 12, 2), None)).unwrap();
    assert!(p.with_file_name("calendar.ics.bak").exists());
    assert!(!p.with_file_name("calendar.ics.tmp").exists());
    assert_eq!(CalendarStore::load(&p.with_file_name("calendar.ics.bak")).0.events().len(), 1);
    assert_eq!(CalendarStore::load(&p).0.events().len(), 2);
}

#[test]
fn failed_save_rolls_back() {
    let dir = TempDir::new("rollback");
    let data = dir.join("data");
    fs::create_dir_all(&data).unwrap();
    let p = data.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    set_readonly(&data, true).unwrap();
    if can_write_anyway(&data) {
        eprintln!("failed_save_rolls_back: skipped (running as root)");
        return;
    }
    assert!(s.add(ev("e", d(2026, 12, 1), None)).is_err());
    assert!(s.events().is_empty());
    set_readonly(&data, false).unwrap();
    assert!(!p.exists());
}

#[test]
fn kept_blocks_survive_edits() {
    let dir = TempDir::new("kept");
    let p = dir.join("calendar.ics");
    fs::write(&p, concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Other//EN\r\n",
        "BEGIN:VEVENT\r\nUID:good\r\nSUMMARY:Good\r\nDTSTART:20261211T090000\r\nDTEND:20261211T100000\r\nEND:VEVENT\r\n",
        "BEGIN:VEVENT\r\nUID:odd\r\nSUMMARY:Fortnightly\r\nDTSTART:20261211T090000\r\nDTEND:20261211T100000\r\nRRULE:FREQ=WEEKLY;INTERVAL=2\r\nEND:VEVENT\r\n",
        "END:VCALENDAR\r\n",
    )).unwrap();
    let (mut s, w) = CalendarStore::load(&p);
    assert_eq!(s.events().len(), 1);
    assert_eq!(w.len(), 1);
    s.add(ev("New", d(2026, 12, 12), None)).unwrap();
    let text = fs::read_to_string(&p).unwrap();
    assert!(text.contains("INTERVAL=2"));
    assert!(text.contains("UID:good"));
}

#[test]
fn task_lists() {
    let dir = TempDir::new("tasks");
    let (mut ts, _) = TaskStore::load(&dir.join("tasks.ics"));
    let today = d(2026, 12, 14);
    ts.add(task("late", Some(d(2026, 12, 13)))).unwrap();
    let uid = ts.add(task("today open", Some(today))).unwrap();
    let done_uid = ts.add(task("today done", Some(today))).unwrap();
    ts.set_done(&done_uid, true, 50).unwrap();
    ts.add(task("someday", None)).unwrap();
    assert_eq!(ts.overdue(today).len(), 1);
    assert_eq!(ts.due_on(today).len(), 2);
    assert_eq!(ts.open_sorted().last().unwrap().due, None);
    assert_eq!(ts.open_sorted().len(), 3);
    ts.set_done(&uid, true, 100).unwrap();
    assert!(ts.tasks().iter().find(|t| t.uid == uid).unwrap().done);
}

#[test]
fn uids_are_unique() {
    assert_ne!(new_uid(5), new_uid(5));
    assert!(new_uid(5).starts_with("revive-5-") && new_uid(5).ends_with("@kindle"));
}

// ---------------------------------------------------------------- extra safety tests

#[test]
fn save_file_contract() {
    let dir = TempDir::new("save-file");
    let p = dir.join("deep/er/calendar.ics");
    save_file(&p, "one").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "one");
    assert!(!dir.join("deep/er/calendar.ics.bak").exists());
    // A stale .tmp from a crash is simply overwritten.
    fs::write(dir.join("deep/er/calendar.ics.tmp"), "half a fi").unwrap();
    save_file(&p, "two").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "two");
    assert_eq!(fs::read_to_string(dir.join("deep/er/calendar.ics.bak")).unwrap(), "one");
    assert!(!dir.join("deep/er/calendar.ics.tmp").exists());
}

#[test]
fn no_backup_means_no_save() {
    let dir = TempDir::new("no-backup");
    let p = dir.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    s.add(ev("first", d(2026, 12, 1), None)).unwrap();
    let before = fs::read_to_string(&p).unwrap();
    fs::create_dir(dir.join("calendar.ics.bak")).unwrap(); // copying onto a directory fails
    assert!(s.add(ev("second", d(2026, 12, 2), None)).is_err());
    assert_eq!(s.events().len(), 1);
    assert_eq!(fs::read_to_string(&p).unwrap(), before);
}

#[test]
fn unreadable_file_makes_store_read_only() {
    let dir = TempDir::new("unreadable");
    let p = dir.join("calendar.ics");
    let junk = b"BEGIN:VCALENDAR\r\nSUMMARY:\xff\xfe\r\nEND:VCALENDAR\r\n";
    fs::write(&p, junk).unwrap();
    let (mut s, w) = CalendarStore::load(&p);
    assert!(s.events().is_empty());
    assert!(!w.is_empty());
    assert!(s.add(ev("x", d(2026, 12, 1), None)).is_err());
    assert!(s.delete_all("x").is_err());
    assert!(s.events().is_empty());
    assert_eq!(fs::read(&p).unwrap(), junk);

    let tp = dir.join("tasks.ics");
    fs::write(&tp, junk).unwrap();
    let (mut ts, w) = TaskStore::load(&tp);
    assert!(!w.is_empty());
    assert!(ts.add(task("x", None)).is_err());
    assert!(ts.set_done("x", true, 1).is_err());
    assert_eq!(fs::read(&tp).unwrap(), junk);
}

#[test]
fn invalid_input_is_rejected() {
    let dir = TempDir::new("invalid");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let bad_year = ev("old", Date { year: 999, month: 1, day: 1 }, None);
    assert_eq!(s.add(bad_year).unwrap_err().kind(), ErrorKind::InvalidInput);
    let last_day = ev("end", d(9999, 12, 31), None);
    assert_eq!(s.add(last_day).unwrap_err().kind(), ErrorKind::InvalidInput);
    let backwards = ev("back", d(2026, 12, 1), Some((t(10, 0), t(9, 0))));
    assert_eq!(s.add(backwards).unwrap_err().kind(), ErrorKind::InvalidInput);
    let bad_date = ev("feb", Date { year: 2026, month: 2, day: 30 }, None);
    assert_eq!(s.add(bad_date).unwrap_err().kind(), ErrorKind::InvalidInput);
    assert!(s.events().is_empty());
    let (mut ts, _) = TaskStore::load(&dir.join("tasks.ics"));
    let far = task("far", Some(Date { year: 10000, month: 1, day: 1 }));
    assert_eq!(ts.add(far).unwrap_err().kind(), ErrorKind::InvalidInput);
    assert!(ts.tasks().is_empty());
}

#[test]
fn summaries_trimmed_and_capped_uids_assigned() {
    let dir = TempDir::new("summaries");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let mut e = ev(&format!("  {}  ", "x".repeat(200)), d(2026, 12, 1), None);
    e.uid = "   ".into();
    let uid = s.add(e).unwrap();
    assert!(uid.starts_with("revive-"));
    assert_eq!(s.events()[0].summary, "x".repeat(120));
    let (mut ts, _) = TaskStore::load(&dir.join("tasks.ics"));
    let uid = ts.add(task("  milk ", None)).unwrap();
    assert_eq!(ts.tasks()[0].summary, "milk");
    assert_eq!(ts.tasks()[0].uid, uid);
}

#[test]
fn single_event_one_edits() {
    let dir = TempDir::new("single-one");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let uid = s.add(ev("Lunch", d(2026, 12, 3), None)).unwrap();
    let same = s.update_one(&uid, d(2026, 12, 3), ev("Late lunch", d(2026, 12, 4), None)).unwrap();
    assert_eq!(same, uid);
    assert_eq!(s.events().len(), 1);
    assert_eq!(s.on(d(2026, 12, 4))[0].summary, "Late lunch");
    s.delete_one(&uid, d(2026, 12, 4)).unwrap();
    assert!(s.events().is_empty());
    assert_eq!(s.update_all("nope", ev("x", d(2026, 12, 1), None)).unwrap_err().kind(), ErrorKind::NotFound);
}

#[test]
fn done_stamps_and_recent() {
    let dir = TempDir::new("done");
    let p = dir.join("tasks.ics");
    let (mut ts, _) = TaskStore::load(&p);
    let a = ts.add(task("a", None)).unwrap();
    let b = ts.add(task("b", None)).unwrap();
    ts.set_done(&a, true, 1_000).unwrap();
    ts.set_done(&b, true, 2_000).unwrap();
    let recent: Vec<&str> = ts.recently_done(5).iter().map(|t| t.summary.as_str()).collect();
    assert_eq!(recent, ["b", "a"]);
    assert_eq!(ts.recently_done(1).len(), 1);
    ts.set_done(&a, false, 3_000).unwrap();
    let ta = ts.tasks().iter().find(|t| t.uid == a).unwrap();
    assert!(!ta.done && ta.completed_stamp.is_none());
    let (r, _) = TaskStore::load(&p);
    assert_eq!(r.recently_done(5).len(), 1);
    let mut changed = r.tasks().iter().find(|t| t.uid == a).unwrap().clone();
    changed.summary = "a2".into();
    let (mut ts, _) = TaskStore::load(&p);
    ts.update(changed).unwrap();
    ts.delete(&b).unwrap();
    let (r, _) = TaskStore::load(&p);
    assert_eq!(r.tasks().len(), 1);
    assert_eq!(r.tasks()[0].summary, "a2");
}

// ---------------------------------------------------------------- fix round 1

/// What another program (scp) would write: the given events in a fresh file.
fn write_outside(p: &Path, events: &[Event]) {
    fs::write(p, crate::ics::write_events(events, &[], 0)).unwrap();
}
fn uided(uid: &str, summary: &str, date: Date) -> Event { Event { uid: uid.into(), ..ev(summary, date, None) } }

#[test]
fn outside_change_is_reloaded_before_an_edit() {
    let dir = TempDir::new("outside");
    let p = dir.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    s.add(uided("mine", "Mine", d(2026, 12, 1))).unwrap();
    write_outside(&p, &[uided("mine", "Mine", d(2026, 12, 1)), uided("copied", "Copied in", d(2026, 12, 2))]);
    s.add(ev("New", d(2026, 12, 3), None)).unwrap();
    let (r, _) = CalendarStore::load(&p);
    let mut got: Vec<&str> = r.events().iter().map(|e| e.summary.as_str()).collect();
    got.sort();
    assert_eq!(got, ["Copied in", "Mine", "New"]);
}

#[test]
fn file_that_appears_later_is_kept() {
    let dir = TempDir::new("appears");
    let p = dir.join("tasks.ics");
    let (mut ts, _) = TaskStore::load(&p);
    let t1 = Task { uid: "copied".into(), ..task("Copied in", None) };
    fs::write(&p, crate::ics::write_tasks(&[t1], &[], 0)).unwrap();
    ts.add(task("New", None)).unwrap();
    let (r, _) = TaskStore::load(&p);
    assert_eq!(r.tasks().len(), 2);
    assert!(r.tasks().iter().any(|t| t.uid == "copied"));
}

#[test]
fn edited_uid_gone_from_disk_is_not_found() {
    let dir = TempDir::new("gone");
    let p = dir.join("calendar.ics");
    let (mut s, _) = CalendarStore::load(&p);
    let uid = s.add(ev("Old", d(2026, 12, 1), None)).unwrap();
    write_outside(&p, &[uided("other", "Replacement file", d(2026, 12, 9))]);
    let before = fs::read(&p).unwrap();
    assert_eq!(s.update_all(&uid, ev("x", d(2026, 12, 1), None)).unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(fs::read(&p).unwrap(), before);
    assert_eq!(s.events().len(), 1);
    assert_eq!(s.events()[0].uid, "other");
}

#[test]
fn update_all_keeps_excluded_days() {
    let dir = TempDir::new("keep-ex");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let uid = s.add(weekly_mondays("Choir", d(2026, 12, 7))).unwrap();
    s.delete_one(&uid, d(2026, 12, 14)).unwrap();
    s.update_all(&uid, weekly_mondays("Choir!", d(2026, 12, 7))).unwrap();
    assert!(s.on(d(2026, 12, 14)).is_empty());
    assert_eq!(s.on(d(2026, 12, 21))[0].summary, "Choir!");
}

#[test]
fn read_only_reason_is_exposed() {
    let dir = TempDir::new("reason");
    let p = dir.join("calendar.ics");
    let (s, _) = CalendarStore::load(&p);
    assert_eq!(s.read_only(), None);
    fs::write(&p, b"\xff\xfe").unwrap();
    let (s, _) = CalendarStore::load(&p);
    assert!(s.read_only().is_some_and(|r| !r.is_empty()));
    let (ts, _) = TaskStore::load(&p);
    assert!(ts.read_only().is_some());
}

fn daily_from(summary: &str, from: Date) -> Event {
    Event { rule: Some(Rule { freq: Freq::Daily, until: None }), ..ev(summary, from, None) }
}

#[test]
fn update_all_to_single_drops_exclusions() {
    let dir = TempDir::new("all-single");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let uid = s.add(daily_from("Walk", d(2026, 12, 1))).unwrap();
    s.delete_one(&uid, d(2026, 12, 1)).unwrap();
    s.update_all(&uid, ev("Walk", d(2026, 12, 1), None)).unwrap();
    assert!(s.events()[0].exdates.is_empty());
    assert_eq!(names(s.on(d(2026, 12, 1))), ["Walk"]);
}

#[test]
fn update_all_new_start_is_not_excluded() {
    let dir = TempDir::new("all-start");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    let uid = s.add(daily_from("Walk", d(2026, 12, 1))).unwrap();
    s.delete_one(&uid, d(2026, 12, 5)).unwrap();
    s.delete_one(&uid, d(2026, 12, 7)).unwrap();
    s.update_all(&uid, daily_from("Walk", d(2026, 12, 5))).unwrap();
    assert_eq!(s.events()[0].exdates, vec![d(2026, 12, 7)]);
    assert_eq!(names(s.on(d(2026, 12, 5))), ["Walk"]);
}

#[test]
fn events_that_never_occur_are_refused() {
    let dir = TempDir::new("never");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    // Weekly from Wednesday with an end before it.
    let mut ends_early = weekly_mondays("Gym", d(2026, 12, 9));
    ends_early.rule.as_mut().unwrap().until = Some(d(2026, 12, 8));
    let err = s.add(ends_early.clone()).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(err.to_string(), "this event would never occur");
    let excluded = Event { exdates: vec![d(2026, 12, 3)], ..ev("x", d(2026, 12, 3), None) };
    assert_eq!(s.add(excluded).unwrap_err().kind(), ErrorKind::InvalidInput);
    assert!(s.events().is_empty());
    let uid = s.add(weekly_mondays("Gym", d(2026, 12, 7))).unwrap();
    let mut moved = ends_early.clone();
    moved.uid = uid.clone();
    assert_eq!(s.update_all(&uid, moved).unwrap_err().kind(), ErrorKind::InvalidInput);
    assert_eq!(s.events()[0].date, d(2026, 12, 7));
    // "This one" makes a single event, which always occurs: the repeat end is dropped.
    assert!(s.update_one(&uid, d(2026, 12, 14), ends_early).is_ok());
    assert_eq!(s.events().len(), 2);
    assert_eq!(s.events()[0].exdates, vec![d(2026, 12, 14)]);
}

#[test]
fn leap_day_series_with_excluded_start_is_kept() {
    let dir = TempDir::new("leap");
    let (mut s, _) = CalendarStore::load(&dir.join("calendar.ics"));
    // 2100 is not a leap year: after an excluded 29 Feb 2096 the next one is in 2104.
    let yearly = Rule { freq: Freq::Yearly, until: None };
    let e = Event { rule: Some(yearly), exdates: vec![d(2096, 2, 29)], ..ev("Leap", d(2096, 2, 29), None) };
    s.add(e).unwrap();
    assert_eq!(names(s.on(d(2104, 2, 29))), ["Leap"]);
}
