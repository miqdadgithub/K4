use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use k4_platform::{set_update_override_at, System};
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

pub const DEFAULT_EINK_SYSFS: &str = "/sys/devices/platform/eink_fb.0";

/// The e-ink driver's sysfs dir; `REVIVE_EINK_SYSFS` overrides it (host tests).
pub fn eink_sysfs_dir() -> PathBuf {
    std::env::var_os("REVIVE_EINK_SYSFS")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_EINK_SYSFS))
}

/// Put the e-ink driver back the way the stock UI expects it, as `/etc/init.d/revive-session
/// stop` does: `override_upd_mode` = 0, `skip_buffers_equal` = 1. A crashed `home` never
/// reset the override itself. Failures are only logged.
pub fn reset_eink_driver(dir: &Path, log: &Logger) {
    let ov = dir.join("override_upd_mode");
    if let Err(e) = set_update_override_at(&ov, false) {
        log.log(&format!("cannot reset {}: {e}", ov.display()));
    }
    let skip = dir.join("skip_buffers_equal");
    if let Err(e) = fs::write(&skip, "1") {
        log.log(&format!("cannot reset {}: {e}", skip.display()));
    }
}

/// Runs `system.sh`, one call at a time: "stock" waits for a "start" that is still busy.
pub fn system_script(paths: &Paths, log: &Logger, args: &[&str]) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    match System::real().script(&paths.system_script(), args) {
        Ok(()) => log.log(&format!("system.sh {}: ok", args.join(" "))),
        Err(why) => log.log(&format!("system.sh {}: {why}", args.join(" "))),
    }
}

/// Return to the Amazon UI for this boot only and exit 0. Never touches ENABLED.
pub fn return_to_stock(paths: &Paths, reason: &str) -> ! {
    leave_to_stock(paths, reason, &framework_cmd(), &eink_sysfs_dir());
    std::process::exit(0);
}

/// The work of `return_to_stock` without the exit: log `reason`, remove
/// DONT_START_FRAMEWORK, reset the e-ink driver, offer the USB drive again, start Amazon's
/// background programs (all before starting the framework), run `<cmd> start`, remove the pid file. Returns whether the
/// framework start command succeeded.
pub fn leave_to_stock(paths: &Paths, reason: &str, cmd: &str, eink_dir: &Path) -> bool {
    let log = Logger::new(paths.log_file());
    log.log(reason);
    let flag = paths.dont_start_framework();
    match fs::remove_file(&flag) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => log.log(&format!("cannot remove {}: {e}", flag.display())),
    }
    reset_eink_driver(eink_dir, &log);
    if let Err(e) = System::real().set_usb_drive(true) {
        log.log(&format!("cannot switch the USB drive on: {e}"));
    }
    system_script(paths, &log, &["stock"]);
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

        let eink = root.join("eink");
        std::fs::create_dir_all(&eink).unwrap();
        std::fs::write(eink.join("override_upd_mode"), "1").unwrap();
        std::fs::write(eink.join("skip_buffers_equal"), "0").unwrap();
        // The fake framework records the driver state it sees when it starts.
        let fw = root.join("framework");
        std::fs::write(
            &fw,
            format!("#!/bin/sh\ncat {0}/override_upd_mode {0}/skip_buffers_equal > {0}/seen\n", eink.display()),
        )
        .unwrap();
        std::fs::set_permissions(&fw, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

        let ok = leave_to_stock(&paths, "test reason", fw.to_str().unwrap(), &eink);

        assert!(ok);
        assert!(!flag.exists());
        assert_eq!(std::fs::read_to_string(eink.join("seen")).unwrap(), "01", "override 0, skip 1 before start");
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

        // Missing sysfs dir and missing framework command: only logged, flag still removed.
        assert!(!leave_to_stock(&paths, "x", "/nonexistent/framework", &root.join("no-eink")));
        assert!(!flag.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
