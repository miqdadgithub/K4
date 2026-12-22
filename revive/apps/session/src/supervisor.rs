use std::collections::VecDeque;
use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use k4_platform::System;
use revive_core::zones::tz_string;
use revive_core::{load_settings, take_handoff, write_atomic, Handoff, Paths, Settings};

use crate::log::Logger;
use crate::power::{Front, PowerWatcher};
use crate::ready::Ready;
use crate::stock::{return_to_stock, system_script};

pub const CRASH_WINDOW_S: u64 = 120;
pub const CRASH_MAX: usize = 3;
pub const MSG_RETURN: &str = "user chose Return to Amazon UI (this boot only)";
pub const MSG_CRASHING: &str = "home kept crashing: removing DONT_START_FRAMEWORK and starting the stock UI";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Restart,
    GiveUp,
}

/// Gives up once `max` abnormal exits fall within `window_s` seconds.
pub struct CrashTracker {
    window_s: u64,
    max: usize,
    exits: VecDeque<u64>,
}

impl CrashTracker {
    pub fn new(window_s: u64, max: usize) -> Self {
        CrashTracker { window_s, max, exits: VecDeque::new() }
    }

    /// Record an exit of `home` at `now_s` (monotonic seconds). Clean exits clear the history.
    pub fn record(&mut self, now_s: u64, clean: bool) -> Verdict {
        if clean {
            self.exits.clear();
            return Verdict::Restart;
        }
        self.exits.push_back(now_s);
        while let Some(&t) = self.exits.front() {
            if now_s.saturating_sub(t) >= self.window_s {
                self.exits.pop_front();
            } else {
                break;
            }
        }
        if self.exits.len() >= self.max {
            Verdict::GiveUp
        } else {
            Verdict::Restart
        }
    }
}

/// The pid in `pid_file` if it names a live process other than us.
pub fn live_session_pid(pid_file: &Path) -> Option<u32> {
    let pid: u32 = fs::read_to_string(pid_file).ok()?.trim().parse().ok()?;
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    Path::new(&format!("/proc/{pid}")).exists().then_some(pid)
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop_signal(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    for sig in [libc::SIGTERM, libc::SIGINT] {
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_stop_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

pub(crate) fn stopping() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Sleep up to `d`, waking early on a stop signal. Returns true if stopping.
fn sleep_or_stop(d: Duration) -> bool {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if stopping() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    stopping()
}

/// Set to `1` for external apps: the Kindle Companion KOReader plugin then quits KOReader
/// when a book opened from Revive is closed, so Revive comes back.
pub const LAUNCHED_ENV: &str = "REVIVE_LAUNCHED";

pub const NOT_OPENED: &str = "Could not open this book";
pub const APP_FAILED: &str = "The app stopped by itself";
/// KOReader back this soon without having opened its book: it could not.
const GAVE_UP_WITHIN: Duration = Duration::from_secs(20);

/// KOReader's own exit code for "start me again" (after an update, or from its menu).
const START_AGAIN: i32 = 85;
/// The plugin's exit code for a book KOReader cannot open.
const CANNOT_OPEN: i32 = 3;

/// What home should say after an external app, if anything went wrong. `ok`: it ran and ended
/// normally; `opened`: the plugin saw the book open; `book`: it was given one.
fn notice_after(ok: bool, opened: bool, book: bool, ran: Duration) -> Option<&'static str> {
    match (ok, book && !opened) {
        (_, true) if !ok || ran < GAVE_UP_WITHIN => Some(NOT_OPENED),
        (false, _) => Some(APP_FAILED),
        _ => None,
    }
}

/// An external app (KOReader) started from a hand-off, with the clock rule and the language
/// chosen in Settings. KOReader's own language setting, if there is one, comes first.
pub(crate) fn external(program: &Path, args: &[String], s: &Settings) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args).env(LAUNCHED_ENV, "1");
    if let Some(tz) = tz_string(&s.time_zone) {
        cmd.env("TZ", tz);
    }
    if s.language != Default::default() {
        cmd.env("LANGUAGE", s.language.koreader());
    }
    cmd
}

/// `home`, started with the power signals blocked: one sent before its handlers are set
/// stays pending instead of killing it. home unblocks them; external apps never get this.
fn home_command(home: &Path) -> Command {
    let mut cmd = Command::new(home);
    // SAFETY: mask_power_signals is async-signal-safe; the mask survives exec.
    unsafe {
        cmd.pre_exec(|| k4_platform::mask_power_signals(libc::SIG_BLOCK));
    }
    cmd
}

/// Spawn `cmd` in its own process group so a stop can kill everything it started.
pub(crate) fn spawn(mut cmd: Command) -> std::io::Result<Child> {
    cmd.stdin(Stdio::null()).process_group(0).spawn()
}

fn signal_group(child: &Child, sig: libc::c_int) {
    unsafe {
        libc::kill(-(child.id() as libc::pid_t), sig);
    }
}

fn group_alive(child: &Child) -> bool {
    unsafe { libc::kill(-(child.id() as libc::pid_t), 0) == 0 }
}

/// SIGTERM the child's process group; once the whole group is gone (or after ~2 s) SIGKILL
/// the group anyway and reap the child. Grandchildren (e.g. KOReader's luajit) die too.
fn terminate(mut child: Child) {
    signal_group(&child, libc::SIGTERM);
    let end = Instant::now() + Duration::from_secs(2);
    let mut reaped = false;
    while Instant::now() < end {
        if !reaped {
            reaped = matches!(child.try_wait(), Ok(Some(_)));
        }
        if reaped && !group_alive(&child) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    signal_group(&child, libc::SIGKILL);
    if !reaped {
        let _ = child.wait();
    }
}

/// Wait for the child; `None` if a stop signal arrived (the child is then terminated).
fn wait_or_stop(mut child: Child, log: &Logger) -> Option<ExitStatus> {
    loop {
        if stopping() {
            terminate(child);
            return None;
        }
        match child.try_wait() {
            Ok(Some(st)) => return Some(st),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                log.log(&format!("wait failed: {e}"));
                terminate(child);
                return Some(ExitStatus::from_raw(1 << 8));
            }
        }
    }
}

/// Runs `wait` with `front` getting the power events, then nobody.
fn in_front<T>(power: &PowerWatcher, front: Front, wait: impl FnOnce() -> T) -> T {
    power.set_front(front);
    let r = wait();
    power.set_front(Front::Nothing);
    r
}

fn describe(st: &ExitStatus) -> String {
    match (st.code(), st.signal()) {
        (Some(c), _) => format!("exit code {c}"),
        (None, Some(s)) => format!("signal {s}"),
        _ => st.to_string(),
    }
}

fn stop(paths: &Paths, log: &Logger, power: &PowerWatcher) -> i32 {
    power.stop();
    let _ = fs::remove_file(paths.pid_file());
    log.log("session stop");
    0
}

/// `revive-session` with no arguments: supervise `home` until stopped or handed back to stock.
/// Returns the exit code (only on stop or refusal; stock hand-back exits inside).
pub fn run(paths: &Paths) -> i32 {
    let _ = fs::create_dir_all(paths.us.join("logs"));
    let log = Logger::new(paths.log_file());

    if let Some(pid) = live_session_pid(&paths.pid_file()) {
        log.log(&format!("another session is already running (pid {pid})"));
        return 1;
    }
    install_signal_handlers();
    if let Err(e) = fs::create_dir_all(&paths.run) {
        return_to_stock(paths, &format!("cannot create {}: {e}; starting the stock UI", paths.run.display()));
    }
    if let Err(e) = write_atomic(&paths.pid_file(), format!("{}\n", std::process::id()).as_bytes()) {
        log.log(&format!("cannot write {}: {e}", paths.pid_file().display()));
    }
    log.log("session start");
    // Only the stock UI can share the books with a computer; for Revive a drive on the cable
    // would just block sleep.
    if let Err(e) = System::real().set_usb_drive(false) {
        log.log(&format!("cannot switch the USB drive off: {e}"));
    }
    let remote = if load_settings(&paths.settings()).remote_access { "on" } else { "off" };
    let (p, l) = (paths.clone(), log.clone());
    // Takes a few seconds; the home screen does not wait for it.
    std::thread::spawn(move || system_script(&p, &l, &["start", remote]));
    let power = PowerWatcher::start(log.clone());
    // A hand-off left over from an earlier session must not be acted on.
    let _ = take_handoff(&paths.handoff());

    let home = paths.us.join("bin").join("home");
    let started = Instant::now();
    let mut tracker = CrashTracker::new(CRASH_WINDOW_S, CRASH_MAX);
    let mut ready: Option<Ready> = None;
    loop {
        if stopping() {
            return stop(paths, &log, &power);
        }
        let settings = load_settings(&paths.settings());
        if !ready.as_mut().is_some_and(|r| r.usable(&settings)) {
            if let Some(old) = ready.take() {
                old.end();
            }
            ready = Ready::start(&paths.koreader_dir(), paths.next_book(), &settings);
        }
        let status = match spawn(home_command(&home)) {
            Ok(child) => match in_front(&power, Front::Home(child.id()), || wait_or_stop(child, &log)) {
                Some(st) => {
                    log.log(&format!("home exited: {}", describe(&st)));
                    Some(st)
                }
                None => return stop(paths, &log, &power),
            },
            Err(e) => {
                log.log(&format!("cannot start {}: {e}", home.display()));
                None
            }
        };
        // `revive-session stop` signals home too: if its exit was seen before our own
        // signal flag, it must not count as a crash or act on a hand-off.
        if stopping() {
            return stop(paths, &log, &power);
        }
        match take_handoff(&paths.handoff()) {
            Some(Handoff::LaunchExternal { program, args, handles_power }) => {
                log.log(&format!("launching {program} {args:?}"));
                let settings = load_settings(&paths.settings());
                // KOReader's own library is opened without a book.
                let book = args.last().filter(|a| Path::new(a).starts_with(paths.documents_dir()));
                loop {
                    let _ = fs::remove_file(paths.book_opened());
                    let waiting = ready.take().and_then(|r| match book {
                        Some(book) => r.open(book, &settings),
                        None => {
                            r.end();
                            None
                        }
                    });
                    let was_waiting = waiting.is_some();
                    let (since, mut code) = (Instant::now(), None);
                    match waiting.map_or_else(|| spawn(external(Path::new(&program), &args, &settings)), Ok) {
                        Ok(child) => match in_front(&power, Front::App { program: program.clone(), handles_power }, || wait_or_stop(child, &log)) {
                            Some(st) => {
                                log.log(&format!("{program} exited: {}", describe(&st)));
                                code = st.code();
                                if stopping() {
                                    return stop(paths, &log, &power);
                                }
                            }
                            None => return stop(paths, &log, &power),
                        },
                        Err(e) => log.log(&format!("cannot start {program}: {e}")),
                    }
                    let notice = notice_after(code == Some(0), paths.book_opened().exists(), book.is_some(), since.elapsed());
                    if was_waiting && (code == Some(START_AGAIN) || (notice == Some(NOT_OPENED) && code != Some(CANNOT_OPEN))) {
                        log.log("the waiting KOReader did not do; starting it the normal way");
                        continue;
                    }
                    if let Some(text) = notice {
                        if let Err(e) = fs::write(paths.notice(), text) {
                            log.log(&format!("cannot write {}: {e}", paths.notice().display()));
                        }
                    }
                    break;
                }
            }
            Some(Handoff::ReturnToStock) => return_to_stock(paths, MSG_RETURN),
            Some(Handoff::Launch { app_id }) => {
                log.log(&format!("Launch {app_id}: not supported yet, restarting home"));
            }
            None => {
                let clean = status.is_some_and(|s| s.success());
                match tracker.record(started.elapsed().as_secs(), clean) {
                    Verdict::GiveUp => return_to_stock(paths, MSG_CRASHING),
                    Verdict::Restart => {
                        if sleep_or_stop(Duration::from_secs(1)) {
                            return stop(paths, &log, &power);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_crashes_in_window_give_up() {
        let mut t = CrashTracker::new(120, 3);
        assert_eq!(t.record(0, false), Verdict::Restart);
        assert_eq!(t.record(30, false), Verdict::Restart);
        assert_eq!(t.record(60, false), Verdict::GiveUp);
    }

    #[test]
    fn crashes_outside_window_restart() {
        let mut t = CrashTracker::new(120, 3);
        t.record(0, false);
        t.record(100, false);
        assert_eq!(t.record(300, false), Verdict::Restart);
    }

    #[test]
    fn clean_exit_resets() {
        let mut t = CrashTracker::new(120, 3);
        t.record(0, false);
        t.record(1, false);
        t.record(2, true);
        assert_eq!(t.record(3, false), Verdict::Restart);
    }

    #[test]
    fn a_book_that_did_not_open_is_told() {
        let (short, long) = (Duration::from_secs(6), Duration::from_secs(600));
        assert_eq!(notice_after(true, true, true, long), None);
        assert_eq!(notice_after(true, true, true, short), None, "read for a moment");
        assert_eq!(notice_after(true, false, true, short), Some(NOT_OPENED));
        // An older plugin never tells: a long read must not end with a false alarm.
        assert_eq!(notice_after(true, false, true, long), None);
        assert_eq!(notice_after(false, false, true, long), Some(NOT_OPENED));
        assert_eq!(notice_after(false, true, true, long), Some(APP_FAILED));
        assert_eq!(notice_after(true, false, false, short), None);
        assert_eq!(notice_after(false, false, false, short), Some(APP_FAILED));
    }

    #[test]
    fn external_apps_know_revive_started_them() {
        let c = external(Path::new("/mnt/us/koreader/koreader.sh"), &["/mnt/us/documents/a.epub".into()], &Settings { time_zone: "Europe/Rome".into(), language: ink_ui::Language::Italian, ..Default::default() });
        let env: Vec<_> = c.get_envs().collect();
        let set = |name: &'static str, value: &'static str| (std::ffi::OsStr::new(name), Some(std::ffi::OsStr::new(value)));
        assert_eq!(env, [set("LANGUAGE", "it_IT"), set(LAUNCHED_ENV, "1"), set("TZ", "CET-1CEST,M3.5.0,M10.5.0/3")]);
        assert_eq!(external(Path::new("k"), &[], &Settings::default()).get_envs().count(), 1, "no zone chosen: the system's own");
        assert_eq!(LAUNCHED_ENV, "REVIVE_LAUNCHED");
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["/mnt/us/documents/a.epub"]);
    }

    #[test]
    fn pid_liveness() {
        let d = std::env::temp_dir().join(format!("revive-session-pid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("session.pid");
        assert_eq!(live_session_pid(&p), None); // missing
        std::fs::write(&p, "garbage").unwrap();
        assert_eq!(live_session_pid(&p), None);
        std::fs::write(&p, format!("{}\n", std::process::id())).unwrap();
        assert_eq!(live_session_pid(&p), None); // our own pid does not count
        std::fs::write(&p, "1").unwrap();
        assert_eq!(live_session_pid(&p), Some(1)); // init is always alive
        std::fs::write(&p, "999999999").unwrap();
        assert_eq!(live_session_pid(&p), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
