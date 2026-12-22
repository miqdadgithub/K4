//! The agenda over Revive's own calendar and other programs' files next to it.
use revive_cal::{Date, Event, Time};
use revive_core::{local_now, Paths};
use revive_home::agenda::Agenda;
use std::fs;
use std::path::PathBuf;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("revive-agenda-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(Paths::from_root(Some(&dir)).calendars_dir()).unwrap();
        TempRoot(dir)
    }
    fn paths(&self) -> Paths {
        Paths::from_root(Some(&self.0))
    }
    fn calendar(&self, name: &str, day: Date, summary: &str) {
        let next = day.add_days(1).to_ymd();
        let text = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\nSUMMARY:{summary}\r\nDTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{next}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", day.to_ymd());
        fs::write(self.paths().calendars_dir().join(name), text).unwrap();
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(a: &Agenda, day: Date) -> Vec<String> {
    a.on(day).into_iter().map(|o| o.summary).collect()
}

fn timed(summary: &str, date: Date, hour: u32) -> Event {
    let time = Some((Time::new(hour, 0).unwrap(), Time::new(hour, 30).unwrap()));
    Event { uid: String::new(), summary: summary.into(), date, time, rule: None, exdates: vec![] }
}

#[test]
fn files_copied_in_show_up_and_go_away_without_a_restart() {
    let root = TempRoot::new("files");
    let day = Agenda::today(&local_now()).add_days(3);
    root.calendar("google.ics", day, "Fair");
    root.calendar("notes.txt", day, "Not a calendar");
    let mut a = Agenda::load(&root.paths());
    a.calendar.add(timed("Dentist", day, 9)).unwrap();
    assert_eq!(names(&a, day), ["Fair", "Dentist"]);
    assert!(a.days_with_events(day.year, day.month).contains(&day));

    root.calendar("work.ICS", day, "Meeting");
    assert_eq!(names(&a, day), ["Fair", "Dentist"], "read only when asked");
    a.refresh();
    assert_eq!(names(&a, day), ["Fair", "Meeting", "Dentist"]);

    fs::remove_file(root.paths().calendars_dir().join("google.ics")).unwrap();
    // Revive's own file, changed by another program.
    let own = fs::read_to_string(root.paths().calendar_file()).unwrap();
    fs::write(root.paths().calendar_file(), own.replace("SUMMARY:Dentist", "SUMMARY:Dentist moved")).unwrap();
    a.refresh();
    assert_eq!(names(&a, day), ["Meeting", "Dentist moved"]);
}

#[test]
fn the_storage_going_away_keeps_what_was_read() {
    let root = TempRoot::new("usb");
    let day = Agenda::today(&local_now());
    root.calendar("google.ics", day, "Fair");
    let mut a = Agenda::load(&root.paths());
    a.calendar.add(timed("Dentist", day, 9)).unwrap();
    // A computer holds the drive.
    fs::rename(root.paths().data_dir(), root.0.join("away")).unwrap();
    a.refresh();
    assert_eq!(names(&a, day), ["Fair", "Dentist"]);
}

#[test]
fn the_next_event_is_later_today_or_in_the_coming_week() {
    let root = TempRoot::new("next");
    let now = revive_core::LocalTime { hour: 12, minute: 0, ..local_now() };
    let today = Agenda::today(&now);
    let mut a = Agenda::load(&root.paths());
    let next = |a: &Agenda| a.next(&now).map(|o| o.summary);
    assert_eq!(next(&a), None);
    a.calendar.add(timed("Too far", today.add_days(8), 9)).unwrap();
    a.calendar.add(timed("Over", today, 9)).unwrap();
    assert_eq!(next(&a), None);
    root.calendar("google.ics", today.add_days(2), "Fair");
    root.calendar("today.ics", today, "All day today");
    a.refresh();
    assert_eq!(next(&a).as_deref(), Some("Fair"));
    a.calendar.add(timed("Tonight", today, 19)).unwrap();
    assert_eq!(next(&a).as_deref(), Some("Tonight"));
}
