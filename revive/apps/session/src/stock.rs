use std::fs;
use std::io;
use std::process::{Command, Stdio};

use revive_core::Paths;

use crate::log::Logger;

pub const DEFAULT_FRAMEWORK_CMD: &str = "/etc/init.d/framework";

/// The stock UI start script; `REVIVE_FRAMEWORK_CMD` overrides it (host tests).
pub fn framework_cmd() -> String {
    std::env::var("REVIVE_FRAMEWORK_CMD")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_FRAMEWORK_CMD.to_string())
}

/// Return to the Amazon UI for this boot only and exit 0. Never touches ENABLED.
pub fn return_to_stock(paths: &Paths, reason: &str) -> ! {
    leave_to_stock(paths, reason, &framework_cmd());
    std::process::exit(0);
}

/// The work of `return_to_stock` without the exit: log `reason`, remove
/// DONT_START_FRAMEWORK (before starting the framework), run `<cmd> start`, remove the
/// pid file. Returns whether the framework start command succeeded.
pub fn leave_to_stock(paths: &Paths, reason: &str, cmd: &str) -> bool {
    let log = Logger::new(paths.log_file());
    log.log(reason);
    let flag = paths.dont_start_framework();
    match fs::remove_file(&flag) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => log.log(&format!("cannot remove {}: {e}", flag.display())),
    }
    let ok = match Command::new(cmd)
        .arg("start")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(st) if st.success() => {
            log.log(&format!("{cmd} start: ok"));
            true
        }
        Ok(st) => {
            log.log(&format!("{cmd} start failed: {st}"));
            false
        }
        Err(e) => {
            log.log(&format!("cannot run {cmd} start: {e}"));
            false
        }
    };
    let _ = fs::remove_file(paths.pid_file());
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use revive_core::Paths;

    #[test]
    fn return_to_stock_removes_flag() {
        let root = std::env::temp_dir().join(format!("revive-session-stock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::from_root(Some(&root));
        std::fs::create_dir_all(paths.us.join("logs")).unwrap();
        std::fs::create_dir_all(&paths.var).unwrap();
        std::fs::create_dir_all(&paths.run).unwrap();
        let flag = paths.dont_start_framework();
        std::fs::write(&flag, b"").unwrap();
        std::fs::write(paths.enabled_flag(), b"").unwrap();
        std::fs::write(paths.pid_file(), b"1").unwrap();

        let ok = leave_to_stock(&paths, "test reason", "true");

        assert!(ok);
        assert!(!flag.exists());
        assert!(!paths.pid_file().exists());
        assert!(paths.enabled_flag().exists(), "ENABLED must never be touched");
        let log = std::fs::read_to_string(paths.log_file()).unwrap();
        assert!(log.contains("test reason"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failing_framework_cmd_still_removes_flag() {
        let root = std::env::temp_dir().join(format!("revive-session-stock2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::from_root(Some(&root));
        std::fs::create_dir_all(&root).unwrap();
        let flag = paths.dont_start_framework();
        std::fs::write(&flag, b"").unwrap();

        assert!(!leave_to_stock(&paths, "x", "/nonexistent/framework"));
        assert!(!flag.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
