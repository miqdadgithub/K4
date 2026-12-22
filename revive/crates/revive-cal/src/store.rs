//! The calendar and task stores: load a `.ics` file, query it, edit it, save it safely.
//!
//! Every edit is saved at once. A save copies the current file to `<name>.ics.bak`, writes
//! `<name>.ics.tmp`, fsyncs it and renames it over the file, so the disk always holds either
//! the old or the new file. If any step fails the edit is undone in memory and the error
//! returned. Blocks Revive could not read are written back verbatim.
//!
//! A file that exists but cannot be read (permissions, not UTF-8) leaves the store empty and
//! read-only: every edit fails, so that file is never overwritten by an empty one.
//!
//! Before every edit the file's (inode, length, modified time) is compared with what the store
//! last read or wrote; if another program changed it (a file copied in over SSH), it is read
//! again first and the edit applied to the fresh data by uid.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use crate::date::{now_unix, utc_stamp, Date, Time};
use crate::ics::{parse_events, parse_tasks, write_events, write_tasks, Parsed};
use crate::model::{Event, Task};
use crate::recur::{occurrences_between, occurs_on};

/// Longest summary kept, in characters (the keyboard's field limit).
const MAX_SUMMARY: usize = 120;

/// One event as it appears on one day.
#[derive(Clone, PartialEq, Debug)]
pub struct Occurrence {
    pub uid: String,
    pub summary: String,
    pub date: Date,
    pub time: Option<(Time, Time)>,
    pub repeating: bool,
}

/// `"revive-<now>-<counter>@kindle"`; the counter makes uids unique within the process.
pub fn new_uid(now_unix: i64) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("revive-{now_unix}-{n}@kindle")
}

/// Replace `path` with `text` safely: `mkdir -p` the parent, copy the current file to
/// `<path>.bak` (no backup, no save), write `<path>.tmp`, fsync, rename, fsync the directory.
pub fn save_file(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    match File::open(path) {
        Ok(mut current) => {
            let mut bak = File::create(with_suffix(path, ".bak"))?;
            io::copy(&mut current, &mut bak)?;
            bak.sync_all()?;
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let tmp = with_suffix(path, ".tmp");
    let written = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })();
    if let Err(e) = written.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = File::open(parent).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// `calendar.ics` + `.bak` → `calendar.ics.bak` (appended, the extension is kept).
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Read a store file: missing → empty; unreadable → empty plus the reason (read-only).
fn read_file<T>(path: &Path, parse: fn(&str) -> Parsed<T>) -> (Parsed<T>, Option<String>) {
    let empty = || Parsed { items: Vec::new(), kept: Vec::new(), warnings: Vec::new() };
    let reason = match fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return (empty(), None),
        Err(e) => format!("{}: cannot read ({e}); not saving over it", path.display()),
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => return (parse(&text), None),
            Err(_) => format!("{}: not UTF-8 text; not saving over it", path.display()),
        },
    };
    let mut parsed = empty();
    parsed.warnings.push(reason.clone());
    (parsed, Some(reason))
}

/// How the file looked: `None` = missing; else (inode, length, modified).
type Fingerprint = Option<(u64, u64, SystemTime)>;

/// The file's fingerprint, or `None` if it cannot even be looked at (treated as changed).
fn fingerprint(path: &Path) -> Option<Fingerprint> {
    use std::os::unix::fs::MetadataExt;
    match fs::metadata(path) {
        Ok(m) => Some(Some((m.ino(), m.len(), m.modified().ok()?))),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

/// The file behind a store: where it is, how it looked when we last read or wrote it, and
/// why it is read-only (if it is).
struct Disk {
    path: PathBuf,
    seen: Option<Fingerprint>,
    read_only: Option<String>,
}

impl Disk {
    fn open<T>(path: &Path, parse: fn(&str) -> Parsed<T>) -> (Disk, Parsed<T>) {
        // Fingerprint first: a change during the read is then seen (and reloaded) later.
        let seen = fingerprint(path);
        let (parsed, read_only) = read_file(path, parse);
        (Disk { path: path.to_path_buf(), seen, read_only }, parsed)
    }

    /// Before an edit: if the file changed since we last saw it (another program copied a
    /// new one in), read it again and return it. Errs if the store is read-only.
    fn refresh<T>(&mut self, parse: fn(&str) -> Parsed<T>) -> io::Result<Option<Parsed<T>>> {
        let now = fingerprint(&self.path);
        let fresh = if now.is_none() || now != self.seen {
            let (disk, parsed) = Disk::open(&self.path, parse);
            *self = disk;
            Some(parsed)
        } else {
            None
        };
        match &self.read_only {
            Some(reason) => Err(io::Error::new(ErrorKind::PermissionDenied, reason.clone())),
            None => Ok(fresh),
        }
    }

    fn save(&mut self, text: &str) -> io::Result<()> {
        save_file(&self.path, text)?;
        self.seen = fingerprint(&self.path);
        Ok(())
    }
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg.to_string())
}

fn not_found(uid: &str) -> io::Error {
    io::Error::new(ErrorKind::NotFound, format!("no item with uid {uid}"))
}

/// A real date the writer can store (four-digit year, and so is the next day).
fn date_ok(d: Date) -> bool {
    Date::new(d.year, d.month, d.day).is_some()
        && (1000..=9999).contains(&d.year)
        && (1000..=9999).contains(&d.add_days(1).year)
}

pub(crate) fn clean_summary(s: &str) -> String {
    s.trim().chars().take(MAX_SUMMARY).collect::<String>().trim_end().to_string()
}

/// All-day first, then by start time, then by summary.
pub fn sort_day(list: &mut [Occurrence]) {
    list.sort_by(|a, b| {
        let key = |o: &Occurrence| (o.time.is_some(), o.time.map(|(s, _)| s));
        key(a).cmp(&key(b)).then_with(|| a.summary.cmp(&b.summary))
    });
}

fn uid_missing(uid: &str) -> bool {
    uid.trim().is_empty()
}

/// How far after its start an event must occur at least once to be saved: nine years, so
/// a yearly 29 February series whose first day is excluded still counts (2096 → 2104).
const MUST_OCCUR_WITHIN_DAYS: i64 = 9 * 366;

/// Does `e` occur at least once in its first nine years? (An event that never occurs
/// would sit in the file unseen.)
fn ever_occurs(e: &Event) -> bool {
    (0..=MUST_OCCUR_WITHIN_DAYS).any(|n| occurs_on(e.date, e.rule.as_ref(), &e.exdates, e.date.add_days(n)))
}

fn never_occurs() -> io::Error {
    invalid("this event would never occur")
}

/// Check an event and tidy its summary.
fn checked_event(mut e: Event) -> io::Result<Event> {
    if !date_ok(e.date) {
        return Err(invalid("event date out of range"));
    }
    if let Some((start, end)) = e.time {
        if Time::new(start.hour, start.minute).is_none() || Time::new(end.hour, end.minute).is_none() {
            return Err(invalid("event time out of range"));
        }
    }
    if e.rule.as_ref().and_then(|r| r.until).is_some_and(|u| !date_ok(u)) {
        return Err(invalid("repeat end date out of range"));
    }
    if !e.exdates.iter().all(|d| date_ok(*d)) {
        return Err(invalid("excluded date out of range"));
    }
    e.summary = clean_summary(&e.summary);
    Ok(e)
}

/// Check a task, tidy its summary, and make `completed_stamp` agree with `done`.
fn checked_task(mut t: Task, now_unix: i64) -> io::Result<Task> {
    if t.due.is_some_and(|d| !date_ok(d)) {
        return Err(invalid("task due date out of range"));
    }
    t.summary = clean_summary(&t.summary);
    if !t.done {
        t.completed_stamp = None;
    } else if t.completed_stamp.is_none() {
        t.completed_stamp = Some(utc_stamp(now_unix));
    }
    Ok(t)
}

// ---------------------------------------------------------------- calendar

pub struct CalendarStore {
    disk: Disk,
    events: Vec<Event>,
    kept: Vec<String>,
}

impl CalendarStore {
    /// Load `path` (missing → empty). Returns the warnings to log.
    pub fn load(path: &Path) -> (CalendarStore, Vec<String>) {
        let (disk, parsed) = Disk::open(path, parse_events);
        (CalendarStore { disk, events: parsed.items, kept: parsed.kept }, parsed.warnings)
    }

    /// Why edits are refused (the file could not be read), or `None`.
    pub fn read_only(&self) -> Option<&str> {
        self.disk.read_only.as_deref()
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Everything on `day`: all-day first, then by start time, then by summary.
    pub fn on(&self, day: Date) -> Vec<Occurrence> {
        let mut out: Vec<Occurrence> = self
            .events
            .iter()
            .filter(|e| occurs_on(e.date, e.rule.as_ref(), &e.exdates, day))
            .map(|e| Occurrence {
                uid: e.uid.clone(),
                summary: e.summary.clone(),
                date: day,
                time: e.time,
                repeating: e.rule.is_some(),
            })
            .collect();
        sort_day(&mut out);
        out
    }

    /// The days of the month with at least one event, ascending (empty for a bad month).
    pub fn days_with_events(&self, year: i32, month: u32) -> Vec<Date> {
        let Some(first) = Date::new(year, month, 1) else { return Vec::new() };
        let last = Date { day: Date::days_in_month(year, month), ..first };
        let mut days: Vec<Date> = self
            .events
            .iter()
            .flat_map(|e| occurrences_between(e.date, e.rule.as_ref(), &e.exdates, first, last))
            .collect();
        days.sort();
        days.dedup();
        days
    }

    /// Add an event (a new uid if it has none or a taken one); returns its uid.
    pub fn add(&mut self, e: Event) -> io::Result<String> {
        self.refresh()?;
        let mut e = checked_event(e)?;
        if !ever_occurs(&e) {
            return Err(never_occurs());
        }
        if uid_missing(&e.uid) || self.index(&e.uid).is_some() {
            e.uid = new_uid(now_unix());
        }
        let uid = e.uid.clone();
        self.change(|events| {
            events.push(e);
            Ok(())
        })?;
        Ok(uid)
    }

    /// Replace the whole event (every occurrence of a series); the uid stays `uid`.
    pub fn update_all(&mut self, uid: &str, e: Event) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        let mut e = checked_event(e)?;
        e.uid = uid.to_string();
        // Keep "this event only" exclusions: an edit form does not carry them. A single
        // event has none, and a new start day is never excluded.
        if e.rule.is_none() {
            e.exdates.clear();
        } else {
            e.exdates.extend(self.events[i].exdates.iter().copied());
            e.exdates.sort();
            e.exdates.dedup();
            if e.date != self.events[i].date {
                let start = e.date;
                e.exdates.retain(|&d| d != start);
            }
        }
        if !ever_occurs(&e) {
            return Err(never_occurs());
        }
        self.change(|events| {
            events[i] = e;
            Ok(())
        })
    }

    /// Change one occurrence: `on` is left out of the series and `e` added as a new single
    /// event; returns the new uid. For a single event this is `update_all` (same uid).
    pub fn update_one(&mut self, uid: &str, on: Date, e: Event) -> io::Result<String> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        if self.events[i].rule.is_none() {
            self.update_all(uid, e)?;
            return Ok(uid.to_string());
        }
        if !date_ok(on) {
            return Err(invalid("date out of range"));
        }
        let mut e = checked_event(e)?;
        e.uid = new_uid(now_unix());
        e.rule = None;
        e.exdates.clear();
        if !ever_occurs(&e) {
            return Err(never_occurs());
        }
        let new = e.uid.clone();
        self.change(|events| {
            if !events[i].exdates.contains(&on) {
                events[i].exdates.push(on);
            }
            events.push(e);
            Ok(())
        })?;
        Ok(new)
    }

    /// Remove the event (the whole series).
    pub fn delete_all(&mut self, uid: &str) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        self.change(|events| {
            events.remove(i);
            Ok(())
        })
    }

    /// Remove one occurrence: a single event goes; a series gets `on` as an `EXDATE`.
    pub fn delete_one(&mut self, uid: &str, on: Date) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        if self.events[i].rule.is_none() {
            return self.delete_all(uid);
        }
        if !date_ok(on) {
            return Err(invalid("date out of range"));
        }
        self.change(|events| {
            if !events[i].exdates.contains(&on) {
                events[i].exdates.push(on);
            }
            Ok(())
        })
    }

    fn index(&self, uid: &str) -> Option<usize> {
        self.events.iter().position(|e| e.uid == uid)
    }

    /// Reads the file again if another program changed it (every edit starts with this);
    /// an error if the store is read-only.
    pub fn refresh(&mut self) -> io::Result<()> {
        if let Some(p) = self.disk.refresh(parse_events)? {
            self.events = p.items;
            self.kept = p.kept;
        }
        Ok(())
    }

    /// Apply `edit`, save, and put the old events back if the save fails.
    fn change(&mut self, edit: impl FnOnce(&mut Vec<Event>) -> io::Result<()>) -> io::Result<()> {
        let before = self.events.clone();
        let saved = edit(&mut self.events)
            .and_then(|_| self.disk.save(&write_events(&self.events, &self.kept, now_unix())));
        if saved.is_err() {
            self.events = before;
        }
        saved
    }
}

// ---------------------------------------------------------------- tasks

pub struct TaskStore {
    disk: Disk,
    tasks: Vec<Task>,
    kept: Vec<String>,
}

impl TaskStore {
    /// Load `path` (missing → empty). Returns the warnings to log.
    pub fn load(path: &Path) -> (TaskStore, Vec<String>) {
        let (disk, parsed) = Disk::open(path, parse_tasks);
        (TaskStore { disk, tasks: parsed.items, kept: parsed.kept }, parsed.warnings)
    }

    /// Why edits are refused (the file could not be read), or `None`.
    pub fn read_only(&self) -> Option<&str> {
        self.disk.read_only.as_deref()
    }

    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// Add a task (a new uid if it has none or a taken one); returns its uid.
    pub fn add(&mut self, t: Task) -> io::Result<String> {
        self.refresh()?;
        let now = now_unix();
        let mut t = checked_task(t, now)?;
        if uid_missing(&t.uid) || self.index(&t.uid).is_some() {
            t.uid = new_uid(now);
        }
        let uid = t.uid.clone();
        self.change(now, |tasks| {
            tasks.push(t);
            Ok(())
        })?;
        Ok(uid)
    }

    /// Replace the task with the same uid.
    pub fn update(&mut self, t: Task) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(&t.uid).ok_or_else(|| not_found(&t.uid))?;
        let now = now_unix();
        let t = checked_task(t, now)?;
        self.change(now, |tasks| {
            tasks[i] = t;
            Ok(())
        })
    }

    /// Tick or untick; ticking stamps `COMPLETED` with `now_unix`.
    pub fn set_done(&mut self, uid: &str, done: bool, now_unix: i64) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        self.change(now_unix, |tasks| {
            let t = &mut tasks[i];
            t.done = done;
            t.completed_stamp = done.then(|| utc_stamp(now_unix));
            Ok(())
        })
    }

    pub fn delete(&mut self, uid: &str) -> io::Result<()> {
        self.refresh()?;
        let i = self.index(uid).ok_or_else(|| not_found(uid))?;
        self.change(now_unix(), |tasks| {
            tasks.remove(i);
            Ok(())
        })
    }

    /// Open tasks by due date (undated last), then by summary.
    pub fn open_sorted(&self) -> Vec<&Task> {
        let mut out: Vec<&Task> = self.tasks.iter().filter(|t| !t.done).collect();
        out.sort_by(|a, b| {
            let key = |t: &Task| (t.due.is_none(), t.due);
            key(a).cmp(&key(b)).then_with(|| a.summary.cmp(&b.summary))
        });
        out
    }

    /// Tasks due on `day`, open and done.
    pub fn due_on(&self, day: Date) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.due == Some(day)).collect()
    }

    /// Open tasks due before `today`.
    pub fn overdue(&self, today: Date) -> Vec<&Task> {
        self.tasks.iter().filter(|t| !t.done && t.due.is_some_and(|d| d < today)).collect()
    }

    /// Up to `n` done tasks, newest `completed_stamp` first (unstamped last).
    pub fn recently_done(&self, n: usize) -> Vec<&Task> {
        let mut out: Vec<&Task> = self.tasks.iter().filter(|t| t.done).collect();
        out.sort_by(|a, b| b.completed_stamp.cmp(&a.completed_stamp));
        out.truncate(n);
        out
    }

    fn index(&self, uid: &str) -> Option<usize> {
        self.tasks.iter().position(|t| t.uid == uid)
    }

    /// Reads the file again if another program changed it (every edit starts with this);
    /// an error if the store is read-only.
    pub fn refresh(&mut self) -> io::Result<()> {
        if let Some(p) = self.disk.refresh(parse_tasks)? {
            self.tasks = p.items;
            self.kept = p.kept;
        }
        Ok(())
    }

    /// Apply `edit`, save, and put the old tasks back if the save fails.
    fn change(&mut self, now: i64, edit: impl FnOnce(&mut Vec<Task>) -> io::Result<()>) -> io::Result<()> {
        let before = self.tasks.clone();
        let saved = edit(&mut self.tasks)
            .and_then(|_| self.disk.save(&write_tasks(&self.tasks, &self.kept, now)));
        if saved.is_err() {
            self.tasks = before;
        }
        saved
    }
}

#[cfg(test)]
mod tests;
