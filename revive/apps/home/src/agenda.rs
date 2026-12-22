//! The calendar and task stores, loaded once and shared by the Home, Calendar and Tasks
//! tabs, with the events of other programs' calendar files (read-only) next to them.
use revive_cal::{import_events, sort_day, CalendarStore, Date, Occurrence, TaskStore, Time};
use revive_core::{local_at, local_now, LocalTime, Paths};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use crate::event_choices::{format_short_date, time_label};

/// shortcut: other calendars are laid out for a year back and two ahead of the day they are
/// read; make it follow the month shown if someone needs more.
const DAYS_BACK: i64 = 366;
const DAYS_AHEAD: i64 = 731;
/// Larger files would take most of the Kindle's memory to read.
const MAX_FILE: u64 = 8 << 20;

pub struct Agenda {
    pub calendar: CalendarStore,
    pub tasks: TaskStore,
    /// The events of the files in `folder`, by day.
    imported: BTreeMap<Date, Vec<Occurrence>>,
    folder: PathBuf,
    /// Those files as last read: path, length, modified time.
    seen: Vec<(PathBuf, u64, Option<SystemTime>)>,
    /// What could not be read at load (already printed to stderr).
    pub warnings: Vec<String>,
}

/// One agenda for the whole home screen (single-threaded).
pub type SharedAgenda = Rc<RefCell<Agenda>>;

impl Agenda {
    /// Loads `calendar.ics`, `tasks.ics` and the files in `calendars/` (missing files mean
    /// no data) and prints any warnings to stderr once.
    pub fn load(paths: &Paths) -> Agenda {
        let (calendar, mut warnings) = CalendarStore::load(&paths.calendar_file());
        let (tasks, task_warnings) = TaskStore::load(&paths.tasks_file());
        warnings.extend(task_warnings);
        for w in &warnings {
            eprintln!("home: {w}");
        }
        let mut agenda = Agenda { calendar, tasks, imported: BTreeMap::new(), folder: paths.calendars_dir(), seen: Vec::new(), warnings };
        agenda.refresh();
        agenda
    }

    pub fn shared(self) -> SharedAgenda {
        Rc::new(RefCell::new(self))
    }

    /// Reads again what other programs changed on the disk. While the folder is away (a
    /// computer holds the drive) everything stays as it was.
    pub fn refresh(&mut self) {
        if !self.folder.parent().is_some_and(|data| data.is_dir()) {
            return;
        }
        // A file that cannot be read makes its store read-only, which the tabs show.
        let _ = self.calendar.refresh();
        let _ = self.tasks.refresh();
        let mut files: Vec<_> = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("ics")))
            .filter_map(|e| Some((e.path(), e.metadata().ok()?)))
            .map(|(path, m)| (path, m.len(), m.modified().ok()))
            .collect();
        files.sort();
        if files != self.seen {
            self.seen = files;
            self.import();
        }
    }

    /// Lays the other calendars out again, in the clock's time zone of now.
    pub fn import(&mut self) {
        self.imported.clear();
        let today = Agenda::today(&local_now());
        let local = |unix: i64| {
            let t = local_at(unix);
            (Agenda::today(&t), Time { hour: t.hour, minute: t.minute })
        };
        for (path, len, _) in &self.seen {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if *len > MAX_FILE {
                eprintln!("home: {name}: too large for the Kindle ({} MB)", len >> 20);
                continue;
            }
            let bytes = match fs::read(path) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("home: {name}: {e}");
                    continue;
                }
            };
            let (events, warnings) = import_events(&String::from_utf8_lossy(&bytes), today.add_days(-DAYS_BACK), today.add_days(DAYS_AHEAD), &local);
            for w in warnings {
                eprintln!("home: {name}: {w}");
            }
            for o in events {
                self.imported.entry(o.date).or_default().push(o);
            }
        }
    }

    /// Everything on `day` from all calendars: all-day first, then by time.
    pub fn on(&self, day: Date) -> Vec<Occurrence> {
        let mut out = self.calendar.on(day);
        if let Some(more) = self.imported.get(&day) {
            out.extend(more.iter().cloned());
            sort_day(&mut out);
        }
        out
    }

    /// The days of the month with at least one event.
    pub fn days_with_events(&self, year: i32, month: u32) -> Vec<Date> {
        let mut days = self.calendar.days_with_events(year, month);
        days.extend(self.imported.keys().filter(|d| (d.year, d.month) == (year, month)));
        days
    }

    /// The next event of the coming week: one that starts later today, else the first of
    /// the days after.
    pub fn next(&self, now: &LocalTime) -> Option<Occurrence> {
        let (today, clock) = (Agenda::today(now), Time { hour: now.hour, minute: now.minute });
        (0..7).find_map(|n| self.on(today.add_days(n)).into_iter().find(|o| n > 0 || o.time.is_some_and(|(start, _)| start > clock)))
    }

    /// The local date of `now`; 1 January 1970 for an impossible `LocalTime`.
    pub fn today(now: &LocalTime) -> Date {
        Date::new(now.year, now.month, now.day).unwrap_or(Date { year: 1970, month: 1, day: 1 })
    }
}

/// When an event starts: `Wed 23 Dec 09:00`, or just the day.
pub fn when(o: &Occurrence, h24: bool) -> String {
    let day = format_short_date(o.date);
    match o.time {
        Some((start, _)) => format!("{day} · {}", time_label(start, h24)),
        None => day,
    }
}
