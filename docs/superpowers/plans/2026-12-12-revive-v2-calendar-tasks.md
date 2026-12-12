# Revive v2 · Plan 2: Calendar, Tasks and the 5-way keyboard

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On the Kindle, the owner can add, edit, tick off and delete tasks and (repeating) events with the 5-way pad, see them in Calendar, Tasks and on the Today page, and find them in standard `.ics` files.

**Architecture:** A new pure-logic crate `revive-cal` holds dates, recurrence, the iCalendar codec and the two stores (host-tested, no UI). `ink-ui` gains a 5-way keyboard and form widgets (state + drawing). `apps/home` gets real Calendar and Tasks apps and a data-aware Today card, all sharing one `Agenda` (the two stores) through `Rc<RefCell<…>>`. Every change is saved at once, atomically, keeping the previous file as `.bak`.

**Tech Stack:** Rust stable, `armv7-unknown-linux-musleabihf` static (as Plan 1). No new third-party crates: the iCalendar subset is hand-written.

**Spec:** [`docs/superpowers/specs/2026-12-06-revive-v2-design.md`](../specs/2026-12-06-revive-v2-design.md) (goals 2–4, 8; decisions "Event and task entry", "Calendar ↔ tasks", "Data format", "Calendar scope"; Claude's call "Data location"; success criterion 2). Builds on Plan 1: [`2026-12-06-revive-v2-foundation.md`](2026-12-06-revive-v2-foundation.md).

## Global Constraints

- All Plan 1 Global Constraints still hold (paths, `REVIVE_ROOT`, display, keys, layout numbers, refresh rules, never panic on bad input files, never modify Amazon files).
- Data files: `/mnt/us/revive/data/calendar.ics` (`VEVENT`s) and `/mnt/us/revive/data/tasks.ics` (`VTODO`s); under `REVIVE_ROOT` → `$REVIVE_ROOT/us/data/…`. Created on first save; a missing file means "no data".
- iCalendar output: `BEGIN:VCALENDAR`, `VERSION:2.0`, `PRODID:-//REVIVE//Revive v2//EN`, CRLF line endings, lines folded at 75 octets (continuation starts with one space), text escaped (`\\`, `\;`, `\,`, `\n`), UTF-8. Every component has `UID`, `DTSTAMP` (UTC, `YYYYMMDDTHHMMSSZ`) and `SUMMARY`.
- Event times are **floating local** (`DTSTART:20261211T143000`, no `TZID`, no `Z`). All-day: `DTSTART;VALUE=DATE:20261211` and `DTEND;VALUE=DATE:<next day>`. Timed events start and end on the same day (`DTEND` = same date, end time).
- Repeats (`RRULE`): `FREQ=DAILY`, `FREQ=WEEKLY;BYDAY=MO,WE,…`, `FREQ=MONTHLY` (day of month of `DTSTART`), `FREQ=YEARLY`; optional `UNTIL` (all-day: `UNTIL=YYYYMMDD`; timed: `UNTIL=YYYYMMDDT235959`). No `INTERVAL`/`COUNT` written. "This one" edits and deletes add `EXDATE` (same value type as `DTSTART`). A month or year without that day (31st, 29 Feb) is skipped, never moved.
- Tasks (`VTODO`): optional `DUE;VALUE=DATE:YYYYMMDD`; `STATUS:NEEDS-ACTION` or `STATUS:COMPLETED` with `COMPLETED:<UTC stamp>`.
- Saving: write the new file with the atomic write, after copying the current file to `<name>.ics.bak`; the temp file is `<name>.ics.tmp` (append `.tmp`, never replace the extension).
- Components Revive cannot parse (bad dates, unsupported `RRULE` parts, unknown components) are **kept verbatim** and written back on save, and logged once at load; they are not shown.
- Week starts on **Monday**; weekday header `M T W T F S S`. Clock format follows `clock_24h`.
- Keyboard: Up/Down/Left/Right move the key cursor (wrapping), Select types the key, Back cancels the editor without saving (asks nothing), the hardware **Keyboard** key (29) switches letters/symbols, **Menu** (139) = "Done". Text fields hold at most 120 characters; only printable ASCII is produced.
- Inside the Calendar and Tasks apps, **Menu** starts "New event"/"New task"; the page keys (`LeftNext`/`RightNext`, `LeftPrev`/`RightPrev`) move a month (Calendar) or a page (Tasks).
- UI copy: `New event`, `New task`, `Nothing planned today`, `No tasks`, `All day`, `Repeats`, `Never`, `Daily`, `Weekly`, `Monthly`, `Yearly`, `Ends`, `Save`, `Delete`, `This event only`, `All events in the series`, `overdue`, `Done`.

## Review Focus

1. **A foreign or damaged `.ics`** (copied in by hand: missing `DTSTART`, garbage lines, unknown `RRULE` parts, a `VTIMEZONE`, a 2 MB file) → Revive starts, shows what it can, keeps the rest verbatim on the next save. Tests in Task 3.
2. **Power loss or crash while saving** → the old file or the new file is on disk, never an empty or half file; the previous version stays in `.bak`. Tests in Task 4.
3. **Calendar edge dates**: monthly on the 31st, yearly on 29 February, `UNTIL` before `DTSTART`, a series with every occurrence excluded, year 1970 (unset clock) and 2099 → no panic, correct occurrences. Tests in Task 2.
4. **A crowded day or long titles** (12 events on one day, a 120-character title) → lists scroll, rows end with `…`, nothing is drawn past its box, the Today card shows `+N more`. Tests in Tasks 7–9.
5. **Text the owner types** containing `,` `;` `\` and line-break characters → saved escaped, read back identical. Tests in Task 3.

---

### Task 1: `revive-cal` crate: dates and times

**Files:**
- Create: `revive/crates/revive-cal/Cargo.toml`, `src/lib.rs`, `src/date.rs`
- Modify: `revive/crates/revive-core/src/fsutil.rs` (temp name), `revive/crates/revive-core/src/paths.rs` (data paths)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)] pub struct Date { pub year: i32, pub month: u32, pub day: u32 }` with `fn new(y, m, d) -> Option<Date>` (validates), `fn weekday(self) -> u32` (0 = Monday … 6 = Sunday), `fn add_days(self, n: i64) -> Date`, `fn days_in_month(year: i32, month: u32) -> u32`, `fn first_of_month(self) -> Date`, `fn add_months(self, n: i32) -> Date` (day clamped to month length, for navigation only), `fn to_ymd(self) -> String` (`"20261211"`), `fn parse_ymd(s: &str) -> Option<Date>`, `fn days_since_epoch(self) -> i64` / `fn from_days_since_epoch(d: i64) -> Date` (1970-01-01 = 0).
  - `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)] pub struct Time { pub hour: u32, pub minute: u32 }` with `fn new(h, m) -> Option<Time>`, `fn to_hms(self) -> String` (`"143000"`), `fn add_minutes(self, n: i32) -> Time` (wraps within the day).
  - `pub fn month_grid(year: i32, month: u32) -> Vec<[Option<Date>; 7]>` (Monday-first weeks; 4–6 rows; `None` outside the month).
  - `pub fn utc_stamp(unix_secs: i64) -> String` (`"20261211T093000Z"`).
  - `pub fn format_short_date(d: Date) -> String` (`"Fri 11 Dec"`), `pub fn format_month(year, month) -> String` (`"December 2026"`).
  - `revive-core`: `Paths::data_dir()` = `us/data`, `Paths::calendar_file()` = `us/data/calendar.ics`, `Paths::tasks_file()` = `us/data/tasks.ics`. `write_atomic` temp file = path + `".tmp"` (e.g. `calendar.ics.tmp`).

- [ ] **Step 1: Write failing tests** (in `date.rs`, plus one each in `fsutil.rs` and `paths.rs`)

```rust
#[test] fn weekday_monday_first() { assert_eq!(Date::new(2026,12,7).unwrap().weekday(), 0); assert_eq!(Date::new(2026,12,6).unwrap().weekday(), 6); assert_eq!(Date::new(1970,1,1).unwrap().weekday(), 3); }
#[test] fn validates() { assert!(Date::new(2026,2,29).is_none()); assert!(Date::new(2028,2,29).is_some()); assert!(Date::new(2026,13,1).is_none()); assert!(Time::new(24,0).is_none()); }
#[test] fn day_arithmetic() { let d = Date::new(2026,12,31).unwrap(); assert_eq!(d.add_days(1), Date::new(2027,1,1).unwrap()); assert_eq!(d.add_days(-365), Date::new(2025,12,31).unwrap()); assert_eq!(Date::from_days_since_epoch(d.days_since_epoch()), d); }
#[test] fn add_months_clamps() { assert_eq!(Date::new(2026,1,31).unwrap().add_months(1), Date::new(2026,2,28).unwrap()); assert_eq!(Date::new(2026,12,15).unwrap().add_months(-12), Date::new(2025,12,15).unwrap()); }
#[test] fn grid_december_2026() { let g = month_grid(2026, 12); assert_eq!(g.len(), 5); assert_eq!(g[0][0], None); assert_eq!(g[0][1], Date::new(2026,12,1)); assert_eq!(g[4][3], Date::new(2026,12,31)); }
#[test] fn ymd_roundtrip() { assert_eq!(Date::parse_ymd("20261211"), Date::new(2026,12,11)); assert_eq!(Date::parse_ymd("2026121"), None); assert_eq!(Date::parse_ymd("20261332"), None); }
#[test] fn stamps() { assert_eq!(utc_stamp(0), "19700101T000000Z"); assert_eq!(utc_stamp(1_797_000_000), "20261211T144000Z"); }
#[test] fn wording() { assert_eq!(format_short_date(Date::new(2026,12,11).unwrap()), "Fri 11 Dec"); assert_eq!(format_month(2026,12), "December 2026"); }
#[test] fn time_wraps() { assert_eq!(Time::new(23,30).unwrap().add_minutes(60), Time::new(0,30).unwrap()); assert_eq!(Time::new(14,30).unwrap().to_hms(), "143000"); }
// fsutil.rs
#[test] fn atomic_tmp_appends_suffix() { /* write_atomic(dir/x.ics) while dir/x.tmp exists with "keep" */ assert_eq!(fs::read(dir.join("x.tmp")).unwrap(), b"keep"); assert!(!dir.join("x.ics.tmp").exists()); }
// paths.rs
#[test] fn data_paths() { let p = Paths::from_root(Some(Path::new("/tmp/x"))); assert_eq!(p.calendar_file(), PathBuf::from("/tmp/x/us/data/calendar.ics")); assert_eq!(p.tasks_file(), PathBuf::from("/tmp/x/us/data/tasks.ics")); }
```

(`Paths::from_root(Option<&Path>)` already exists in `paths.rs`.)

- [ ] **Step 2:** `cargo test -p revive-cal -p revive-core` → FAIL (not defined / old temp name).
- [ ] **Step 3: Implement.** Days-from-civil (Howard Hinnant's algorithm) for `days_since_epoch`/`from_days_since_epoch`; everything else follows from it. Add `revive-cal` to the workspace members (it is matched by `crates/*`). No dependencies.
- [ ] **Step 4:** `cargo test -p revive-cal -p revive-core` → PASS; armv7 release build still passes.
- [ ] **Step 5: Commit** `feat(revive-cal): dates, times, month grid; data paths; .tmp suffix`.

---

### Task 2: Recurrence

**Files:**
- Create: `revive/crates/revive-cal/src/recur.rs`

**Interfaces:**
- Consumes: `Date`, `Time` (Task 1).
- Produces:
  - `#[derive(Clone, PartialEq, Debug)] pub enum Freq { Daily, Weekly { days: [bool; 7] /* Monday-first */ }, Monthly, Yearly }`
  - `#[derive(Clone, PartialEq, Debug)] pub struct Rule { pub freq: Freq, pub until: Option<Date> }`
  - `pub fn occurs_on(start: Date, rule: Option<&Rule>, exdates: &[Date], day: Date) -> bool` — `None` rule = only `start`. Weekly with all-false `days` = the weekday of `start`. Never true before `start` or after `until`.
  - `pub fn occurrences_between(start: Date, rule: Option<&Rule>, exdates: &[Date], from: Date, to: Date) -> Vec<Date>` (inclusive, ascending, at most 400 results).

- [ ] **Step 1: Write failing tests**

```rust
fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y, m, day).unwrap() }
#[test] fn single() { assert!(occurs_on(d(2026,12,11), None, &[], d(2026,12,11))); assert!(!occurs_on(d(2026,12,11), None, &[], d(2026,12,12))); }
#[test] fn daily_until_and_exdate() { let r = Rule { freq: Freq::Daily, until: Some(d(2026,12,20)) }; assert!(occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,20))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,21))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[d(2026,12,15)], d(2026,12,15))); assert!(!occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,10))); }
#[test] fn weekly_chosen_days() { let mut days = [false; 7]; days[0] = true; days[2] = true; let r = Rule { freq: Freq::Weekly { days }, until: None }; assert_eq!(occurrences_between(d(2026,12,7), Some(&r), &[], d(2026,12,7), d(2026,12,20)), vec![d(2026,12,7), d(2026,12,9), d(2026,12,14), d(2026,12,16)]); }
#[test] fn weekly_no_days_uses_start_weekday() { let r = Rule { freq: Freq::Weekly { days: [false; 7] }, until: None }; assert!(occurs_on(d(2026,12,11), Some(&r), &[], d(2026,12,18))); }
#[test] fn monthly_31st_skips_short_months() { let r = Rule { freq: Freq::Monthly, until: None }; assert_eq!(occurrences_between(d(2026,1,31), Some(&r), &[], d(2026,1,1), d(2026,5,31)), vec![d(2026,1,31), d(2026,3,31), d(2026,5,31)]); }
#[test] fn yearly_feb_29() { let r = Rule { freq: Freq::Yearly, until: None }; assert_eq!(occurrences_between(d(2028,2,29), Some(&r), &[], d(2028,1,1), d(2033,1,1)), vec![d(2028,2,29), d(2032,2,29)]); }
#[test] fn until_before_start_means_only_nothing() { let r = Rule { freq: Freq::Daily, until: Some(d(2026,1,1)) }; assert!(occurrences_between(d(2026,6,1), Some(&r), &[], d(2025,1,1), d(2027,1,1)).is_empty()); }
#[test] fn bounded_and_old_dates() { let r = Rule { freq: Freq::Daily, until: None }; assert_eq!(occurrences_between(d(1970,1,1), Some(&r), &[], d(1970,1,1), d(2099,12,31)).len(), 400); }
```

- [ ] **Step 2:** `cargo test -p revive-cal recur` → FAIL.
- [ ] **Step 3: Implement** `occurs_on` arithmetically (no iteration from `start`); `occurrences_between` loops day by day over `[max(from,start), min(to,until)]` calling `occurs_on`, stopping at 400.
- [ ] **Step 4:** `cargo test -p revive-cal` → PASS.
- [ ] **Step 5: Commit** `feat(revive-cal): daily/weekly/monthly/yearly repeats with UNTIL and EXDATE`.

---

### Task 3: iCalendar codec

**Files:**
- Create: `revive/crates/revive-cal/src/ics.rs`, `revive/crates/revive-cal/src/model.rs`

**Interfaces:**
- Consumes: `Date`, `Time`, `Rule`, `Freq`, `utc_stamp` (Tasks 1–2).
- Produces:
  - `#[derive(Clone, PartialEq, Debug)] pub struct Event { pub uid: String, pub summary: String, pub date: Date, pub time: Option<(Time, Time)> /* None = all day; (start, end) same day */, pub rule: Option<Rule>, pub exdates: Vec<Date> }`
  - `#[derive(Clone, PartialEq, Debug)] pub struct Task { pub uid: String, pub summary: String, pub due: Option<Date>, pub done: bool, pub completed_stamp: Option<String> }`
  - `pub struct Parsed<T> { pub items: Vec<T>, pub kept: Vec<String> /* verbatim unfolded-then-refolded blocks Revive could not use */, pub warnings: Vec<String> }`
  - `pub fn parse_events(text: &str) -> Parsed<Event>`, `pub fn parse_tasks(text: &str) -> Parsed<Task>`
  - `pub fn write_events(events: &[Event], kept: &[String], now_unix: i64) -> String`, `pub fn write_tasks(tasks: &[Task], kept: &[String], now_unix: i64) -> String`
  - `pub fn escape_text(s: &str) -> String`, `pub fn unescape_text(s: &str) -> String`, `pub fn fold_line(line: &str) -> String` (CRLF-terminated, 75-octet segments, never splitting a UTF-8 character).

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn roundtrip_all_kinds() { /* one all-day single event, one timed weekly MO,WE until 2027-03-01 with one EXDATE, one monthly, one yearly; write_events then parse_events */ assert_eq!(parsed.items, events); assert!(parsed.kept.is_empty() && parsed.warnings.is_empty()); }
#[test] fn written_shape() { let s = write_events(&[timed_event()], &[], 0); assert!(s.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//REVIVE//Revive v2//EN\r\n")); assert!(s.contains("DTSTART:20261211T143000\r\n")); assert!(s.contains("DTEND:20261211T153000\r\n")); assert!(s.contains("DTSTAMP:19700101T000000Z\r\n")); assert!(s.ends_with("END:VCALENDAR\r\n")); }
#[test] fn all_day_shape() { let s = write_events(&[all_day_event()], &[], 0); assert!(s.contains("DTSTART;VALUE=DATE:20261211\r\n")); assert!(s.contains("DTEND;VALUE=DATE:20261212\r\n")); }
#[test] fn rrule_shape() { /* weekly MO,WE until 2027-03-01, timed */ assert!(s.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20270301T235959\r\n")); assert!(s.contains("EXDATE:20261216T143000\r\n")); }
#[test] fn escaping_roundtrip() { let t = "Call Sam, re: plan; path C:\\x\nline 2"; assert_eq!(unescape_text(&escape_text(t)), t); assert_eq!(escape_text("a,b;c"), "a\\,b\\;c"); }
#[test] fn folding() { let long = format!("SUMMARY:{}", "é".repeat(60)); let f = fold_line(&long); for l in f.split("\r\n").filter(|l| !l.is_empty()) { assert!(l.len() <= 75); } assert_eq!(parse_events(&wrap_in_vevent(&f)).items[0].summary, "é".repeat(60)); }
#[test] fn damaged_input_never_panics() { for text in ["", "garbage", "BEGIN:VEVENT\r\nSUMMARY:x\r\n", "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:no start\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"] { let _ = parse_events(text); let _ = parse_tasks(text); } }
#[test] fn unusable_blocks_are_kept() { /* calendar with: a good event, an event with RRULE:FREQ=WEEKLY;INTERVAL=2, an event without DTSTART, and a VTIMEZONE */ let p = parse_events(&text); assert_eq!(p.items.len(), 1); assert_eq!(p.kept.len(), 3); let again = parse_events(&write_events(&p.items, &p.kept, 0)); assert_eq!(again.kept, p.kept); }
#[test] fn lf_only_and_lowercase_tolerated() { /* same calendar with \n endings and "dtstart" keys */ assert_eq!(parse_events(&lf).items.len(), 1); }
#[test] fn tasks_roundtrip() { /* open task with due, open task without due, completed task with COMPLETED stamp */ assert_eq!(parse_tasks(&write_tasks(&tasks, &[], 0)).items, tasks); assert!(s.contains("STATUS:COMPLETED\r\n") && s.contains("DUE;VALUE=DATE:20261212\r\n")); }
#[test] fn big_file_is_fine() { /* 5000 generated events */ assert_eq!(parse_events(&write_events(&many, &[], 0)).items.len(), 5000); }
```

- [ ] **Step 2:** `cargo test -p revive-cal ics` → FAIL.
- [ ] **Step 3: Implement.** Unfold first (CRLF or LF followed by space/tab), split `NAME;PARAMS:VALUE` at the first `:` outside quotes, names case-insensitive. A `VEVENT`/`VTODO` that lacks a required property or uses anything outside the Global Constraints' subset goes to `kept` (re-folded, verbatim content) with one warning; components other than `VEVENT` (for events) / `VTODO` (for tasks) inside `VCALENDAR` are kept too. Ignore unknown properties on otherwise good components (they are not preserved — documented in the module doc).
- [ ] **Step 4:** `cargo test -p revive-cal` → PASS.
- [ ] **Step 5: Commit** `feat(revive-cal): iCalendar read/write for events and tasks, keeping what it cannot read`.

---

### Task 4: Stores with safe saving

**Files:**
- Create: `revive/crates/revive-cal/src/store.rs`

**Interfaces:**
- Consumes: Tasks 1–3; `write_atomic` from `revive-core` is **not** a dependency (keep `revive-cal` independent): implement `save_file(path, text)` here with the same contract (copy the existing file to `<path>.bak`, write `<path>.tmp`, fsync, rename, `mkdir -p` the parent).
- Produces:
  - `#[derive(Clone, PartialEq, Debug)] pub struct Occurrence { pub uid: String, pub summary: String, pub date: Date, pub time: Option<(Time, Time)>, pub repeating: bool }`
  - `pub struct CalendarStore { path: PathBuf, events: Vec<Event>, kept: Vec<String> }`: `fn load(path: &Path) -> (CalendarStore, Vec<String>)` (missing → empty; returns warnings), `fn events(&self) -> &[Event]`, `fn on(&self, day: Date) -> Vec<Occurrence>` (all-day first, then by start time, then summary), `fn days_with_events(&self, year: i32, month: u32) -> Vec<Date>`, `fn add(&mut self, e: Event) -> io::Result<String>` (assigns a new uid if empty; returns it), `fn update_all(&mut self, uid: &str, e: Event) -> io::Result<()>`, `fn update_one(&mut self, uid: &str, on: Date, e: Event) -> io::Result<String>` (adds `on` to the series' `exdates`, adds `e` as a new single event with a new uid, returns it), `fn delete_all(&mut self, uid: &str) -> io::Result<()>`, `fn delete_one(&mut self, uid: &str, on: Date) -> io::Result<()>` (single event → removed; series → `EXDATE`).
  - `pub struct TaskStore { … }`: `fn load(path) -> (TaskStore, Vec<String>)`, `fn tasks(&self) -> &[Task]`, `fn add(&mut self, t: Task) -> io::Result<String>`, `fn update(&mut self, t: Task) -> io::Result<()>`, `fn set_done(&mut self, uid: &str, done: bool, now_unix: i64) -> io::Result<()>`, `fn delete(&mut self, uid: &str) -> io::Result<()>`, `fn open_sorted(&self) -> Vec<&Task>` (by due date, undated last, then summary), `fn due_on(&self, day: Date) -> Vec<&Task>` (open and done), `fn overdue(&self, today: Date) -> Vec<&Task>` (open, due before today), `fn recently_done(&self, n: usize) -> Vec<&Task>` (newest `completed_stamp` first).
  - `pub fn new_uid(now_unix: i64) -> String` (`"revive-<now>-<counter>@kindle"`, counter per process).
  - Every mutating method saves immediately; on a save error the in-memory change is rolled back and the error returned.

- [ ] **Step 1: Write failing tests** (temp dirs; tests run in parallel)

```rust
#[test] fn missing_file_is_empty() { let (s, w) = CalendarStore::load(&dir.join("calendar.ics")); assert!(s.events().is_empty() && w.is_empty()); }
#[test] fn add_saves_and_reloads() { s.add(ev("Dentist", d(2026,12,14), Some((t(9,0), t(10,0))))).unwrap(); let (r, _) = CalendarStore::load(&p); assert_eq!(r.on(d(2026,12,14))[0].summary, "Dentist"); }
#[test] fn this_one_vs_all() { /* weekly series on Mondays from 2026-12-07 */ let new = s.update_one(&uid, d(2026,12,14), moved).unwrap(); assert!(s.on(d(2026,12,14)).iter().all(|o| o.uid == new)); assert_eq!(s.on(d(2026,12,21))[0].uid, uid); s.delete_one(&uid, d(2026,12,21)).unwrap(); assert!(s.on(d(2026,12,21)).is_empty()); s.delete_all(&uid).unwrap(); assert!(s.on(d(2026,12,28)).is_empty()); }
#[test] fn ordering_in_a_day() { /* all-day "B", 14:00 "A", 09:00 "C" */ assert_eq!(names(s.on(day)), ["B", "C", "A"]); }
#[test] fn month_marks() { assert_eq!(s.days_with_events(2026, 12), vec![d(2026,12,7), d(2026,12,14)]); }
#[test] fn backup_and_no_tmp_left() { s.add(a).unwrap(); s.add(b).unwrap(); assert!(p.with_file_name("calendar.ics.bak").exists()); assert!(!p.with_file_name("calendar.ics.tmp").exists()); assert_eq!(CalendarStore::load(&p.with_file_name("calendar.ics.bak")).0.events().len(), 1); }
#[test] fn failed_save_rolls_back() { /* make the data dir read-only (skip the test when running as root) */ assert!(s.add(e).is_err()); assert!(s.events().is_empty()); }
#[test] fn kept_blocks_survive_edits() { /* file with one good event + one INTERVAL=2 event */ s.add(e).unwrap(); assert!(fs::read_to_string(&p).unwrap().contains("INTERVAL=2")); }
#[test] fn task_lists() { /* tasks: due yesterday (open), due today (open), due today (done), undated (open) */ assert_eq!(ts.overdue(today).len(), 1); assert_eq!(ts.due_on(today).len(), 2); assert_eq!(ts.open_sorted().last().unwrap().due, None); ts.set_done(&uid, true, 100).unwrap(); assert!(ts.tasks().iter().find(|t| t.uid == uid).unwrap().done); }
#[test] fn uids_are_unique() { assert_ne!(new_uid(5), new_uid(5)); }
```

- [ ] **Step 2:** `cargo test -p revive-cal store` → FAIL.
- [ ] **Step 3: Implement.** Keep a copy of the vector before mutating; on save error restore it.
- [ ] **Step 4:** `cargo test -p revive-cal` → PASS.
- [ ] **Step 5: Commit** `feat(revive-cal): calendar and task stores with backup and atomic saves`.

---

### Task 5: `ink-ui` keyboard

**Files:**
- Create: `revive/crates/ink-ui/src/widgets/keyboard.rs` (+ `pub mod`/re-exports in `widgets/mod.rs`)
- Test: inline tests + `revive/crates/ink-ui/tests/widgets.rs`

**Interfaces:**
- Consumes: `Canvas`, `Fonts`, `TextStyle`, `draw_card`, `Rect`, `Key`.
- Produces:
  - Layout, letters page: `1234567890` / `qwertyuiop` / `asdfghjkl'` / `zxcvbnm,.-` / bottom row `[⇧] [?123] [space ×4 wide] [⌫] [Done]`. Symbols page: row 1 stays `1234567890`; then `!@#$%&*()/`, `:;"?+=_'.\`, `[]{}<>~^|` plus the backtick; same bottom row with `[abc]` in place of `[?123]`.
  - `pub enum KeyboardEvent { None, Changed, Done, Cancel }`
  - `pub struct Keyboard { pub text: String, .. }`: `fn new(initial: &str) -> Self` (cursor on `q`), `fn on_key(&mut self, key: Key) -> KeyboardEvent` (Up/Down/Left/Right move with wrap — on the bottom row Left/Right step over whole keys, Up/Down map to the nearest column; Select types; Keyboard (29) switches page; Menu = Done; Back = Cancel; Shift is one-shot, `⌫` removes the last char; text capped at 120 chars), `fn draw(&self, c: &mut Canvas, f: &Fonts, area: Rect, darkness: u8)` (text field card with the text and a caret on top, keys below; selected key inverted; long text shows its end).
  - `pub const KEYBOARD_H: i32 = 360;` (field + 5 key rows; fits in the 670 px content area with a 44 px header above it).

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn types_hello() { let mut k = Keyboard::new(""); /* from q: Right×? Select … typing "hi" via moves */ assert_eq!(k.text, "hi"); }
#[test] fn shift_is_one_shot() { /* move to ⇧, Select, then to "a", Select, Select */ assert_eq!(k.text, "Aa"); }
#[test] fn wrap_and_bottom_row() { let mut k = Keyboard::new(""); k.on_key(Key::Left); /* from q (col 0 row 1) wraps to p */ k.on_key(Key::Select); assert_eq!(k.text, "p"); }
#[test] fn backspace_done_cancel() { let mut k = Keyboard::new("ab"); /* move to ⌫, Select */ assert_eq!(k.text, "a"); assert_eq!(k.on_key(Key::Menu), KeyboardEvent::Done); assert_eq!(Keyboard::new("x").on_key(Key::Back), KeyboardEvent::Cancel); }
#[test] fn symbols_page_and_cap() { let mut k = Keyboard::new(&"x".repeat(120)); k.on_key(Key::Select); assert_eq!(k.text.len(), 120); k.on_key(Key::Keyboard); /* select first symbol on page 2 */ assert!(k.text.chars().all(|c| c.is_ascii_graphic() || c == ' ')); }
#[test] fn draw_stays_in_area() { let mut c = Canvas::new(600, 800); let area = Rect{x:0,y:300,w:600,h:KEYBOARD_H}; Keyboard::new(&"long ".repeat(30)).draw(&mut c, &f, area, 8); for y in (0..300).chain(300+KEYBOARD_H..800) { for x in 0..600 { assert_eq!(c.frame.get(x, y as u32), 255); } } }
```

(The test writer works out the exact move sequences from the fixed layout above.)

- [ ] **Step 2:** `cargo test -p ink-ui --features host keyboard` → FAIL.
- [ ] **Step 3: Implement.** Keys drawn as rounded rects (radius 8, 2 px border); selected key filled black with white label; labels Bold 22 px; key height 52, gap 6.
- [ ] **Step 4:** `cargo test -p ink-ui --features host` → PASS. Add `revive-preview --screen keyboard` (title field "Dentist" above the letters page) and look at the PNG.
- [ ] **Step 5: Commit** `feat(ink-ui): 5-way on-screen keyboard`.

---

### Task 6: `ink-ui` form, list and picker widgets

**Files:**
- Create: `revive/crates/ink-ui/src/widgets/form.rs`, `revive/crates/ink-ui/src/widgets/list.rs`

**Interfaces:**
- Consumes: `Canvas`, `Fonts`, `TextStyle`, `Rect`.
- Produces:
  - `pub struct ListRow { pub text: String, pub detail: Option<String> /* right-aligned, e.g. "14:00" */, pub checkbox: Option<bool>, pub muted: bool }`
  - `pub struct ListView { pub selected: usize, pub top: usize }`: `fn move_by(&mut self, delta: i32, len: usize)` (clamped, no wrap), `fn page(&mut self, delta: i32, len: usize, visible: usize)`, `fn draw(&mut self, c, f, area: Rect, rows: &[ListRow], focused: bool, darkness: u8)` (row height 56, keeps `selected` visible by adjusting `top`, selected row inverted only when `focused`, text `draw_fit` before the detail, checkbox square 22 px on the left).
  - `pub struct FormRow { pub label: String, pub value: String, pub choice: bool /* Left/Right change it */ }`, `pub fn draw_form(c, f, area: Rect, rows: &[FormRow], selected: usize, darkness: u8)` (label muted 16 px above value 22 px; choice rows show `‹ value ›`; selected row inverted; row height 64).
  - `pub fn draw_header(c, f, area: Rect, title: &str, hint: &str, darkness: u8) -> Rect` (title Bold 28 px at the top of `area`, hint 16 px muted right-aligned, returns the remaining area below a 1 px rule; header height 52).

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn list_scrolls_to_keep_selection_visible() { let mut v = ListView::default(); let rows: Vec<ListRow> = (0..12).map(|i| row(&format!("Event {i}"))).collect(); v.move_by(11, 12); v.draw(&mut c, &f, Rect{x:0,y:44,w:600,h:300}, &rows, true, 8); assert!(v.top > 0 && v.selected == 11); }
#[test] fn list_move_is_clamped() { let mut v = ListView::default(); v.move_by(-3, 5); assert_eq!(v.selected, 0); v.move_by(10, 5); assert_eq!(v.selected, 4); }
#[test] fn long_row_text_stays_left_of_detail() { /* 120-char text with detail "14:00": no ink between the text box end and the detail's left edge - 8 */ }
#[test] fn form_selected_row_inverted() { draw_form(&mut c, &f, area, &rows3(), 1, 8); assert_eq!(c.frame.get(5, (area.y + 64 + 5) as u32), 0); assert_eq!(c.frame.get(5, (area.y + 5) as u32), 255); }
#[test] fn empty_list_draws_nothing_and_does_not_panic() { ListView::default().draw(&mut c, &f, area, &[], true, 8); }
```

- [ ] **Step 2:** `cargo test -p ink-ui --features host` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test -p ink-ui --features host` → PASS.
- [ ] **Step 5: Commit** `feat(ink-ui): list, form and header widgets`.

---

### Task 7: Shared agenda, Back routing, Tasks app

**Files:**
- Create: `revive/apps/home/src/agenda.rs`, `revive/apps/home/src/tasks.rs`, `revive/apps/home/src/editor.rs` (shared editor plumbing: keyboard mode, date row, delete confirm)
- Modify: `revive/crates/revive-core/src/layout.rs` (Back routing), `revive/apps/home/src/shell.rs` (build the agenda and the Tasks app; `Shell::new` takes `Rc<RefCell<Agenda>>`), `revive/apps/home/src/main.rs` (load the agenda from `Paths`), `revive/apps/preview/src/main.rs` (`--screen tasks`, `--screen task-edit`)

**Interfaces:**
- Consumes: `CalendarStore`, `TaskStore`, `Task`, `Date`, `new_uid` (Tasks 1–4); `Keyboard` (Task 5); `ListView`, `ListRow`, `draw_form`, `FormRow`, `draw_header` (Task 6); Plan 1 `App`, `AppAction`, `Gesture`, `RenderCx`, `LocalTime`.
- Produces:
  - `pub struct Agenda { pub calendar: CalendarStore, pub tasks: TaskStore, pub warnings: Vec<String> }`, `fn load(paths: &Paths) -> Agenda` (warnings printed to stderr once), `fn today(now: &LocalTime) -> Date` (falls back to `Date::new(1970,1,1)` for an impossible `LocalTime`).
  - `pub type SharedAgenda = Rc<RefCell<Agenda>>;`
  - Layout change: while an app is focused, `Tap(Back)` is passed to the app first; only if it answers `AppAction::None` does focus return to the tab bar (same rule as `Tap(Up)`). Existing layout tests keep passing; add one.
  - `TasksApp::new(agenda: SharedAgenda)`; `takes_focus() == true`. List view: rows = `New task`, then open tasks (`open_sorted`, detail = `format_short_date(due)` or empty, `overdue` rows show detail `overdue`), then a muted `Done` divider and `recently_done(20)`. Select on a task toggles done (saves at once); Select on `New task` or **Menu** opens the editor for a new task; **Right** on a task opens the editor for it. Editor form rows: `Title` (Select → keyboard), `Due` (choice: `None`, `Today`, `Tomorrow`, then ±1 day with Left/Right from the shown date), `Save`, `Delete` (existing tasks only; Select asks "Delete? Select again to confirm"). Back in the editor = discard; Back in the list = `AppAction::None` (layout unfocuses). Save with an empty title is ignored (stays in the editor, shows `Title is empty`).
  - Hint line in the header: `Select: done · Right: edit · Menu: new`.

- [ ] **Step 1: Write failing tests** (`apps/home/tests/tasks.rs`, temp `REVIVE_ROOT`-style dirs via `Paths::from_root`)

```rust
#[test] fn back_goes_to_app_first() { /* layout test: focused probe app answering Redraw to Back keeps focus; answering None unfocuses */ }
#[test] fn add_task_through_the_ui() { /* focus Tasks; Select on "New task"; Select on Title; type "milk" with keyboard moves; Menu (Done); move to Save; Select */ assert_eq!(agenda.borrow().tasks.tasks()[0].summary, "milk"); assert!(fs::read_to_string(paths.tasks_file()).unwrap().contains("SUMMARY:milk")); }
#[test] fn select_ticks_and_unticks() { /* one open task */ app.on_gesture(down); app.on_gesture(sel); assert!(agenda.borrow().tasks.tasks()[0].done); }
#[test] fn back_in_editor_discards() { /* open editor, type, Back */ assert!(agenda.borrow().tasks.tasks().is_empty()); }
#[test] fn empty_title_is_not_saved() { /* New task → Save */ assert!(agenda.borrow().tasks.tasks().is_empty()); }
#[test] fn many_long_tasks_render_inside_content() { /* 30 tasks with 120-char titles; render; nothing outside CONTENT changed vs a render with 0 tasks */ }
```

- [ ] **Step 2:** `cargo test -p revive-home -p revive-core` → FAIL.
- [ ] **Step 3: Implement.** The editor owns a `Keyboard` while the title is edited; Back inside the keyboard returns to the form without changing the title.
- [ ] **Step 4:** `cargo test --workspace` → PASS; render `--screen tasks` (sample tasks) and `--screen task-edit`, look at both.
- [ ] **Step 5: Commit** `feat(home): Tasks app with on-Kindle editing; shared agenda; Back goes to the app first`.

---

### Task 8: Calendar app

**Files:**
- Create: `revive/apps/home/src/calendar.rs`, `revive/apps/home/src/event_editor.rs`
- Modify: `revive/apps/home/src/shell.rs` (Calendar tab = `CalendarApp`), `revive/apps/preview/src/main.rs` (`--screen calendar`, `--screen event-edit`)

**Interfaces:**
- Consumes: Task 7's `SharedAgenda`, editor plumbing, Tasks 1–6.
- Produces:
  - `CalendarApp::new(agenda: SharedAgenda)`; `takes_focus() == true`; `selected_day` starts at today each time focus enters.
  - Screen: header `format_month(year, month)` with hint `Menu: new event`; weekday row `M T W T F S S`; month grid (cells 80×44, today with a 2 px outline, days with events or due tasks marked with a 6 px dot under the number, selected day inverted when the grid has focus); below it the day's agenda list (`ListView`): `CalendarStore::on(day)` rows (detail = `All day` or `09:00–10:00` per `clock_24h`, repeating events end with ` ↻`) then that day's tasks (`TaskStore::due_on`, with checkbox).
  - Keys, grid focused: arrows move the day (crossing months), page keys ±1 month, Select → agenda list focus, Menu → new event on the selected day. Agenda focused: Up/Down move, Up on the first row → back to the grid, Select on an event → editor, Select on a task → toggle done, Back → grid. Back on the grid → `AppAction::None`.
  - Event editor rows: `Title`, `Date` (choice, ±1 day; Up/Down on the row do not change it), `Time` (choice: `All day`, then 30-minute steps 06:00–22:00), `Length` (choice, hidden for all day: `30 min`, `1 h`, `1 h 30`, `2 h`, `3 h`; end time clamped to 23:59), `Repeats` (choice: `Never`, `Daily`, `Weekly`, `Monthly`, `Yearly`), `On` (only for Weekly: 7 toggles `M T W T F S S`, Left/Right move, Select toggles; default = the event's weekday), `Ends` (choice, hidden for Never: `Never`, then dates from the event date + 7 days in 1-week steps), `Save`, `Delete`. Saving or deleting an occurrence of a repeating event first asks with a two-row list `This event only` / `All events in the series`.
  - New events default to the selected day, `All day` off, the next full hour after now (or 09:00 when the day isn't today), length `1 h`, `Never`.

- [ ] **Step 1: Write failing tests** (`apps/home/tests/calendar.rs`)

```rust
#[test] fn add_weekly_event_through_the_ui() { /* selected day Mon 2026-12-07; Menu; title "Gym"; Time 18:00; Repeats Weekly; On M+W; Save */ assert!(cal.on(d(2026,12,9)).iter().any(|o| o.summary == "Gym")); assert!(fs::read_to_string(paths.calendar_file()).unwrap().contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE")); }
#[test] fn edit_one_occurrence() { /* existing daily series; select 2026-12-10 occurrence; change title; Save; choose "This event only" */ assert_eq!(cal.on(d(2026,12,10))[0].summary, "Changed"); assert_eq!(cal.on(d(2026,12,11))[0].summary, "Original"); }
#[test] fn delete_all_in_series() { /* … choose "All events in the series" */ assert!(cal.events().is_empty()); }
#[test] fn navigation_crosses_months() { /* selected 2026-12-31, Right → 2027-01-01, header "January 2027"; RightNext → February */ }
#[test] fn tasks_show_on_their_day() { /* task due 2026-12-14 */ assert!(agenda_rows_for(d(2026,12,14)).iter().any(|r| r.text == "Buy milk" && r.checkbox == Some(false))); }
#[test] fn crowded_day_and_unset_clock() { /* now = 1970-01-01 00:00; 12 events on that day; render calendar; no panic; list scrolls to the 12th with Down presses */ }
```

- [ ] **Step 2:** `cargo test -p revive-home` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test --workspace` → PASS; render `--screen calendar` (December 2026 with sample events and a task) and `--screen event-edit`, look at both.
- [ ] **Step 5: Commit** `feat(home): Calendar with month view, day agenda and repeating events`.

---

### Task 9: Today card with real data

**Files:**
- Modify: `revive/apps/home/src/today.rs`, `revive/apps/home/src/shell.rs`, `revive/apps/preview/src/main.rs` (`--screen today` gets sample data; `--screen today-empty` keeps the empty card)

**Interfaces:**
- Consumes: `SharedAgenda`, `ListView`/`ListRow`, `CalendarStore::on`, `TaskStore::due_on`/`overdue`.
- Produces:
  - `TodayApp::new(agenda: SharedAgenda)`; `takes_focus()` = there is at least one task row in the card.
  - TODAY card: today's occurrences (detail = time or `All day`), then overdue open tasks (detail `overdue`), then today's tasks (with checkboxes; done ones muted). At most 5 rows fit; if there are more, the last row reads `+N more` (muted) and opens the Calendar tab on today when selected: the app returns a new `AppAction::SwitchTab(2)` (add the variant in `revive-core/src/app.rs`; `TodayTabsLayout` unfocuses the app and switches the tab, like Left/Right). Empty → `Nothing planned today` (unchanged).
  - Card height grows with rows (row height 44 inside the card), never past `CONTENT`.
  - Focused: Up/Down move between task rows (events are skipped), Select toggles the task, Back/Up past the top → `AppAction::None`.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn today_lists_events_then_tasks() { /* event 09:00 "Standup", all-day "Holiday", overdue "Taxes", due today "Milk" */ assert_eq!(card_texts(), ["Holiday", "Standup", "Taxes", "Milk"]); }
#[test] fn tick_from_today() { /* focus, Select on "Milk" */ assert!(agenda.borrow().tasks.tasks().iter().find(|t| t.summary == "Milk").unwrap().done); }
#[test] fn more_than_five_shows_more_row() { /* 8 items */ assert_eq!(card_texts().last().unwrap(), "+4 more"); }
#[test] fn more_row_switches_to_calendar() { assert_eq!(shell.selected(), 2); }
#[test] fn empty_card_unchanged() { assert_eq!(card_texts(), ["Nothing planned today"]); }
#[test] fn card_never_leaves_content() { /* 50 items; render; tab bar pixels identical to an empty render */ }
```

- [ ] **Step 2:** `cargo test -p revive-home` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test --workspace` → PASS; render `--screen today`, look at it.
- [ ] **Step 5: Commit** `feat(home): TODAY card shows today's events and tasks; tick tasks from Today`.

---

### Task 10: On the Kindle, docs, push

**Files:**
- Modify: `docs/revive.md`, `docs/status.md`, `README.md` (Calendar/Tasks section, screenshots from the device and the previews)

- [ ] **Step 1:** Deploy `home` (`tools/deploy.sh <ip> --bin home`); enable Revive (`tools/enable-revive.sh <ip>`) only with the owner present; reboot with `shutdown -r now`.
- [ ] **Step 2: With the owner at the Kindle:** add a task with a due date of today, add a weekly event, see both on Today and in Calendar, tick the task on Today, edit one occurrence ("This event only"), delete a task. Expected: every step works without a full-screen flash on key moves.
- [ ] **Step 3: Files.** `ssh … cat /mnt/us/revive/data/calendar.ics /mnt/us/revive/data/tasks.ics`. Expected: valid iCalendar matching the Global Constraints, with the edits made in Step 2; `.bak` files present. Import a copy into a desktop calendar (e.g. `khal`/GNOME Calendar/Thunderbird) as a sanity check if one is at hand.
- [ ] **Step 4: Robustness on the device.** Append a garbage line and a `VEVENT` with `RRULE:FREQ=WEEKLY;INTERVAL=2` to a copy of `calendar.ics` on the device, restart home (`/etc/init.d/revive-session restart`), add one event. Expected: home starts, the new event is saved, the `INTERVAL=2` block is still in the file.
- [ ] **Step 5:** Capture the Calendar and Today screens from the device (`dd if=/dev/fb0`, invert, PNG), update the docs, switch Revive off again unless the owner says otherwise (`tools/disable-revive.sh <ip>`; no sleep handling until Plan 3).
- [ ] **Step 6: Commit** `docs: Calendar and Tasks on the Kindle` and push.
