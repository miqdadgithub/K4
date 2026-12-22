//! KOReader, loaded and waiting while the home screen shows. A book then opens in about
//! 3 seconds instead of 7; the waiting copy takes about 12 MB of memory.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use revive_core::Settings;

use crate::supervisor::{external, spawn, stopping};

/// In KOReader's folder; comes with the Kindle Companion plugin.
const SCRIPT: &str = "plugins/kindlecompanion.koplugin/ready.lua";
/// Loading takes 6 s; a book opened sooner than that waits for the rest of it.
const LOADS_WITHIN: Duration = Duration::from_secs(10);
/// koreader.sh shortens its log only when it runs itself.
const LOG_MAX: u64 = 500_000;

pub struct Ready {
    child: Child,
    pipe: PathBuf,
    /// It was started with these.
    settings: Settings,
}

impl Ready {
    /// Starts loading the KOReader in folder `koreader`. `None` if it cannot wait: without the
    /// plugin, or when the pipe cannot be made.
    pub fn start(koreader: &Path, pipe: PathBuf, settings: &Settings) -> Option<Ready> {
        if !koreader.join(SCRIPT).exists() {
            return None;
        }
        let load = || -> io::Result<Child> {
            let _ = fs::remove_file(&pipe);
            let name = std::ffi::CString::new(pipe.as_os_str().as_bytes())?;
            if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let log = koreader.join("crash.log");
            let long = fs::metadata(&log).is_ok_and(|m| m.len() > LOG_MAX);
            if long {
                fs::remove_file(&log)?;
            }
            let log = OpenOptions::new().create(true).append(true).open(log)?;
            let mut cmd = external(&koreader.join("luajit"), &[SCRIPT.into(), pipe.to_string_lossy().into()], settings);
            // The variables koreader.sh sets.
            cmd.current_dir(koreader)
                .env("LC_ALL", "en_US.UTF-8")
                .env("STARDICT_DATA_DIR", "data/dict")
                .env("EXT_FONT_DIR", "/usr/java/lib/fonts;/mnt/us/fonts;/var/local/font/mnt;/mnt/us/linkfonts/fonts")
                .stdout(log.try_clone()?)
                .stderr(log);
            // SAFETY: both calls are async-signal-safe.
            unsafe {
                cmd.pre_exec(|| {
                    // Never outlives the session, whatever ends it.
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                    // The home screen comes first.
                    libc::setpriority(libc::PRIO_PROCESS as _, 0, 19);
                    Ok(())
                });
            }
            spawn(cmd)
        };
        Some(Ready { child: load().ok()?, pipe, settings: settings.clone() })
    }

    /// Still there, and with the right clock and language.
    pub fn usable(&mut self, s: &Settings) -> bool {
        (&self.settings.time_zone, self.settings.language) == (&s.time_zone, s.language) && matches!(self.child.try_wait(), Ok(None))
    }

    /// Hands it the book; from then on it is a KOReader like any other. `None`: use koreader.sh.
    pub fn open(mut self, book: &str, s: &Settings) -> Option<Child> {
        let end = Instant::now() + LOADS_WITHIN;
        while self.usable(s) && Instant::now() < end && !stopping() {
            // Opening the pipe fails until KOReader reads from it.
            if let Ok(mut pipe) = OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&self.pipe) {
                unsafe { libc::setpriority(libc::PRIO_PROCESS as _, self.child.id(), 0) };
                if writeln!(pipe, "{book}").is_ok() {
                    return Some(self.child);
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.end();
        None
    }

    pub fn end(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A KOReader folder whose `luajit` is this shell script (`$2` is the pipe).
    fn koreader(name: &str, luajit: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("revive-ready-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join(SCRIPT).parent().unwrap()).unwrap();
        fs::write(d.join(SCRIPT), "").unwrap();
        fs::write(d.join("luajit"), format!("#!/bin/sh\n{luajit}\n")).unwrap();
        fs::set_permissions(d.join("luajit"), fs::Permissions::from_mode(0o755)).unwrap();
        d
    }

    #[test]
    fn a_waiting_koreader_gets_the_book() {
        let d = koreader("book", r#"sleep 0.2; read -r book < "$2"; echo "$1 $REVIVE_LAUNCHED $book""#);
        fs::write(d.join("crash.log"), "x".repeat(LOG_MAX as usize + 1)).unwrap();
        let mut ready = Ready::start(&d, d.join("pipe"), &Settings::default()).unwrap();
        assert!(ready.usable(&Settings::default()));
        let mut child = ready.open("/mnt/us/documents/A book (it's \"new\").pdf", &Settings::default()).unwrap();
        assert!(child.wait().unwrap().success());
        let log = fs::read_to_string(d.join("crash.log")).unwrap();
        assert_eq!(log, format!("{SCRIPT} 1 /mnt/us/documents/A book (it's \"new\").pdf\n"), "and a long log starts again");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn otherwise_koreader_starts_the_normal_way() {
        let d = koreader("gone", "exit 1");
        assert!(Ready::start(&d, d.join("pipe"), &Settings::default()).unwrap().open("b", &Settings::default()).is_none(), "it ended by itself");
        let d2 = koreader("zone", r#"read -r book < "$2""#);
        let ready = Ready::start(&d2, d2.join("pipe"), &Settings::default()).unwrap();
        let pid = ready.child.id();
        assert!(ready.open("b", &Settings { time_zone: "Europe/London".into(), ..Default::default() }).is_none(), "its clock is wrong");
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        fs::remove_file(d.join(SCRIPT)).unwrap();
        assert!(Ready::start(&d, d.join("pipe"), &Settings::default()).is_none(), "an older plugin");
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&d2);
    }
}
