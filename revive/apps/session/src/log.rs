use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotate `session.log` to `session.log.1` once it grows past this size.
pub const MAX_LOG_BYTES: u64 = 64 * 1024;

/// Appends `<unix time> <message>` lines to the session log. Never panics: if the
/// log cannot be written the line goes to stderr instead.
#[derive(Clone)]
pub struct Logger {
    path: PathBuf,
}

impl Logger {
    pub fn new(path: PathBuf) -> Self {
        Logger { path }
    }

    pub fn log(&self, msg: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let line = format!("{now} {msg}\n");
        if let Ok(meta) = fs::metadata(&self.path) {
            if meta.len() > MAX_LOG_BYTES {
                let mut old = self.path.clone().into_os_string();
                old.push(".1");
                let _ = fs::rename(&self.path, PathBuf::from(old));
            }
        }
        let res = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| f.write_all(line.as_bytes()));
        if res.is_err() {
            eprint!("revive-session: {line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_time_prefixed_lines_and_rotates() {
        let d = std::env::temp_dir().join(format!("revive-session-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("session.log");
        let log = Logger::new(f.clone());
        log.log("session start");
        let text = std::fs::read_to_string(&f).unwrap();
        let (t, msg) = text.trim_end().split_once(' ').unwrap();
        assert!(t.parse::<u64>().is_ok());
        assert_eq!(msg, "session start");

        std::fs::write(&f, vec![b'x'; 70 * 1024]).unwrap();
        log.log("after rotate");
        assert_eq!(std::fs::metadata(d.join("session.log.1")).unwrap().len(), 70 * 1024);
        assert!(std::fs::read_to_string(&f).unwrap().ends_with("after rotate\n"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unwritable_log_does_not_panic() {
        Logger::new("/nonexistent-dir/x/session.log".into()).log("hello");
    }
}
