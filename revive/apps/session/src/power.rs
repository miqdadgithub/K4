//! powerd's events, forwarded to `home` as signals. `lipc-wait-event` prints one line per
//! event (`goingToScreenSaver 2`, `userShutdown`, …); a watcher thread reads them and
//! signals home while it is the program in front. An external app runs instead of home,
//! so nothing is sent then: KOReader (`handles_power`) does its own sleep screen.
use std::io::{self, BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::log::Logger;

/// Every powerd event (measured on this Kindle); `signal_for` picks the ones home needs.
const ARGS: [&str; 3] = ["-m", "com.lab126.powerd", "*"];
/// A watcher that ran less than this (or could not start) is started again after this long.
const RETRY: Duration = Duration::from_secs(5);

/// `$REVIVE_LIPC_WAIT_EVENT` if set (tests use a fake), else the Kindle's.
fn program() -> PathBuf {
    std::env::var_os("REVIVE_LIPC_WAIT_EVENT").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/bin/lipc-wait-event"))
}

/// The program in front of the owner.
#[derive(Clone, Debug, PartialEq)]
pub enum Front {
    /// Between programs.
    Nothing,
    /// `home`, by pid.
    Home(u32),
    App { program: String, handles_power: bool },
}

/// The signal for one line of `lipc-wait-event` output: sleep (USR1), wake (USR2), restart
/// or turn off pending (HUP). Other events are `None`.
pub fn signal_for(line: &str) -> Option<libc::c_int> {
    match line.split_whitespace().next()? {
        "goingToScreenSaver" => Some(libc::SIGUSR1),
        // Not `resuming`: a resume from suspend (RTC, USB, charger) goes back to the
        // screensaver; only outOfScreenSaver means the owner is back.
        "outOfScreenSaver" | "outOfShutdown" => Some(libc::SIGUSR2),
        "userShutdown" => Some(libc::SIGHUP),
        _ => None,
    }
}

/// Home's pid while it is in front, else why an event is not sent.
pub fn route(front: &Front) -> Result<u32, String> {
    match front {
        Front::Home(pid) => Ok(*pid),
        Front::App { program, handles_power: true } => Err(format!("{program} handles power itself")),
        Front::App { program, handles_power: false } => Err(format!("not forwarded: {program} is in front")),
        Front::Nothing => Err("not forwarded: home is not running".into()),
    }
}

/// The watcher thread and what it needs to know.
pub struct PowerWatcher {
    front: Arc<Mutex<Front>>,
    /// The running `lipc-wait-event`'s process group (0: none).
    group: Arc<AtomicI32>,
}

impl PowerWatcher {
    /// Starts watching powerd until the session ends.
    pub fn start(log: Logger) -> PowerWatcher {
        let front = Arc::new(Mutex::new(Front::Nothing));
        let group = Arc::new(AtomicI32::new(0));
        let (f, g, thread_log) = (front.clone(), group.clone(), log.clone());
        let started = std::thread::Builder::new().name("power".into()).spawn(move || loop {
            let run = std::time::Instant::now();
            match spawn_watcher() {
                Ok(mut child) => {
                    g.store(child.id() as i32, Ordering::SeqCst);
                    if let Some(out) = child.stdout.take() {
                        for line in BufReader::new(out).lines().map_while(Result::ok) {
                            forward(&line, &f, &thread_log);
                        }
                    }
                    let st = child.wait().map_or_else(|e| e.to_string(), |s| s.to_string());
                    g.store(0, Ordering::SeqCst);
                    thread_log.log(&format!("power: lipc-wait-event ended ({st}) after {} s", run.elapsed().as_secs()));
                }
                Err(e) => thread_log.log(&format!("power: cannot start {}: {e}", program().display())),
            }
            std::thread::sleep(pause_after(run.elapsed()));
        });
        if let Err(e) = started {
            log.log(&format!("power: cannot start the watcher thread: {e}"));
        }
        PowerWatcher { front, group }
    }

    /// Who gets the next events.
    pub fn set_front(&self, front: Front) {
        *self.front.lock().unwrap_or_else(|e| e.into_inner()) = front;
    }

    /// Kills `lipc-wait-event` (its process group) when the session stops.
    pub fn stop(&self) {
        let g = self.group.swap(0, Ordering::SeqCst);
        if g > 0 {
            unsafe {
                libc::kill(-g, libc::SIGKILL);
            }
        }
    }
}

/// How long to wait before starting a watcher again that ran for `ran`: a pause only if it
/// ended at once (a missing program, a crash loop).
fn pause_after(ran: Duration) -> Duration {
    if ran < RETRY { RETRY } else { Duration::ZERO }
}

/// `lipc-wait-event` in its own process group; it also dies with the session (any exit,
/// even a return to the stock UI) because the thread that starts it never ends.
fn spawn_watcher() -> io::Result<std::process::Child> {
    let mut cmd = Command::new(program());
    cmd.args(ARGS).stdin(Stdio::null()).stdout(Stdio::piped()).process_group(0);
    // SAFETY: prctl is async-signal-safe; nothing else runs before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong);
            Ok(())
        });
    }
    cmd.spawn()
}

fn forward(line: &str, front: &Mutex<Front>, log: &Logger) {
    let Some(sig) = signal_for(line) else { return };
    let event = line.split_whitespace().next().unwrap_or("");
    // shortcut: home may be reaped just before the supervisor marks it gone; its pid would have to be reused in that instant.
    let front = front.lock().unwrap_or_else(|e| e.into_inner());
    match route(&front) {
        Ok(pid) => {
            if unsafe { libc::kill(pid as libc::pid_t, sig) } != 0 {
                log.log(&format!("power: cannot signal home ({pid}) for {event}: {}", io::Error::last_os_error()));
            } else {
                log.log(&format!("power: {event} -> home"));
            }
        }
        Err(why) => log.log(&format!("power: {event} {why}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_lines_map_to_signals() {
        assert_eq!(signal_for("goingToScreenSaver 2"), Some(libc::SIGUSR1));
        assert_eq!(signal_for("outOfScreenSaver 1"), Some(libc::SIGUSR2));
        assert_eq!(signal_for("userShutdown"), Some(libc::SIGHUP));
        assert_eq!(signal_for("outOfShutdown 1"), Some(libc::SIGUSR2));
        // Extra spaces, tabs, more arguments, a CR.
        assert_eq!(signal_for("   goingToScreenSaver\t2  extra args\r"), Some(libc::SIGUSR1));
        assert_eq!(signal_for("userShutdown   "), Some(libc::SIGHUP));
        // Other powerd events, prefixes and noise are not forwarded.
        // A resume (RTC, USB, charger) goes back to the screensaver: not a wake.
        for line in ["resuming", "resuming 1", "readyToSuspend 60", "suspending 1", "battLevelChanged 88", "", "   ", "goingToScreenSaverX 2", "outOf", "GOINGTOSCREENSAVER 2"] {
            assert_eq!(signal_for(line), None, "{line:?}");
        }
    }

    #[test]
    fn a_watcher_that_dies_at_once_is_restarted_after_a_pause() {
        assert_eq!(pause_after(Duration::ZERO), RETRY);
        assert_eq!(pause_after(Duration::from_millis(4900)), RETRY);
        assert_eq!(pause_after(Duration::from_secs(5)), Duration::ZERO);
        assert_eq!(pause_after(Duration::from_secs(3600)), Duration::ZERO);
    }

    #[test]
    fn events_go_only_to_home() {
        assert_eq!(route(&Front::Home(1234)), Ok(1234));
        let koreader = Front::App { program: "/mnt/us/koreader/koreader.sh".into(), handles_power: true };
        assert!(route(&koreader).unwrap_err().contains("handles power itself"));
        // An app that does not handle power: home is not running, so nothing to signal.
        let chess = Front::App { program: "/mnt/us/chess/run.sh".into(), handles_power: false };
        let why = route(&chess).unwrap_err();
        assert!(why.contains("/mnt/us/chess/run.sh") && why.contains("not forwarded"), "{why}");
        assert!(route(&Front::Nothing).is_err());
    }
}
