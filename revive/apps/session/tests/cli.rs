use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_revive-session");

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("revive-session-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn session(root: &Path) -> Command {
    let mut c = Command::new(BIN);
    // Never touch the host's real /sys: point the e-ink driver dir at the temp root.
    let eink = root.join("eink");
    fs::create_dir_all(&eink).unwrap();
    c.env("REVIVE_ROOT", root).env("REVIVE_FRAMEWORK_CMD", "true").env("REVIVE_EINK_SYSFS", &eink);
    c
}

fn fake_home(root: &Path, script: &str) {
    let bin = root.join("us/bin");
    fs::create_dir_all(&bin).unwrap();
    let p = bin.join("home");
    fs::write(&p, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn log_text(root: &Path) -> String {
    fs::read_to_string(root.join("us/logs/session.log")).unwrap_or_default()
}

#[test]
fn boot_check_cli_with_revive_root() {
    let r = root("boot");
    let st = session(&r).arg("--boot-check").status().unwrap();
    assert_ne!(st.code(), Some(0), "not enabled must not boot Revive");
    fs::create_dir_all(r.join("var")).unwrap();
    fs::write(r.join("var/ENABLED"), b"").unwrap();
    // key_held fails on the host (no /dev/input/event0 access) -> treated as not held.
    let st = session(&r).arg("--boot-check").status().unwrap();
    assert_eq!(st.code(), Some(0));
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn handoff_return_to_stock() {
    let r = root("rts");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    fs::create_dir_all(r.join("var")).unwrap();
    fs::write(r.join("var/ENABLED"), b"").unwrap();
    fake_home(&r, r#"printf '{"kind":"ReturnToStock"}' > "$REVIVE_ROOT/run/next.json"; exit 0"#);
    let st = session(&r).status().unwrap();
    assert_eq!(st.code(), Some(0));
    assert!(!r.join("DONT_START_FRAMEWORK").exists());
    assert!(r.join("var/ENABLED").exists());
    assert!(!r.join("run/session.pid").exists());
    let log = log_text(&r);
    assert!(log.contains("session start"), "{log}");
    assert!(log.contains("user chose Return to Amazon UI (this boot only)"), "{log}");
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn crash_loop_falls_back_to_stock() {
    let r = root("crash");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    fs::create_dir_all(r.join("eink")).unwrap();
    fs::write(r.join("eink/override_upd_mode"), "1").unwrap();
    fs::write(r.join("eink/skip_buffers_equal"), "0").unwrap();
    fake_home(&r, "echo run >> \"$REVIVE_ROOT/runs\"; exit 1");
    let st = session(&r).status().unwrap();
    assert_eq!(st.code(), Some(0));
    assert!(!r.join("DONT_START_FRAMEWORK").exists());
    assert_eq!(fs::read_to_string(r.join("runs")).unwrap().lines().count(), 3);
    let log = log_text(&r);
    assert!(log.contains("home kept crashing: removing DONT_START_FRAMEWORK and starting the stock UI"), "{log}");
    // A crashed home never reset the partial-update override; the fallback must.
    assert_eq!(fs::read_to_string(r.join("eink/override_upd_mode")).unwrap(), "0");
    assert_eq!(fs::read_to_string(r.join("eink/skip_buffers_equal")).unwrap(), "1");
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn missing_home_falls_back_to_stock() {
    let r = root("nohome");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    let st = session(&r).status().unwrap();
    assert_eq!(st.code(), Some(0));
    assert!(!r.join("DONT_START_FRAMEWORK").exists());
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn launch_external_then_back_to_home() {
    let r = root("ext");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    // First home run hands off to an external program that fails (not a home crash);
    // the second run returns to stock.
    fake_home(
        &r,
        r#"if [ ! -f "$REVIVE_ROOT/ext_ran" ]; then
  printf '{"kind":"LaunchExternal","program":"/bin/sh","args":["-c","touch \\"$REVIVE_ROOT/ext_ran\\"; grep SigBlk /proc/$$/status > \\"$REVIVE_ROOT/ext_blk\\"; exit 3"],"handles_power":true}' > "$REVIVE_ROOT/run/next.json"
else
  printf '{"kind":"ReturnToStock"}' > "$REVIVE_ROOT/run/next.json"
fi
exit 0"#,
    );
    let st = session(&r).status().unwrap();
    assert_eq!(st.code(), Some(0));
    assert!(r.join("ext_ran").exists(), "{}", log_text(&r));
    // Only home starts with the power signals blocked.
    let blocked = mask(&fs::read_to_string(r.join("ext_blk")).unwrap(), "SigBlk");
    assert_eq!(blocked & POWER_SIGNALS, 0, "{blocked:x}");
    assert!(!r.join("DONT_START_FRAMEWORK").exists());
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn refuses_when_another_session_is_live() {
    let r = root("live");
    fs::create_dir_all(r.join("run")).unwrap();
    fs::write(r.join("run/session.pid"), std::process::id().to_string()).unwrap();
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    fake_home(&r, "exit 1");
    let st = session(&r).status().unwrap();
    assert_eq!(st.code(), Some(1));
    assert!(r.join("DONT_START_FRAMEWORK").exists());
    assert_eq!(fs::read_to_string(r.join("run/session.pid")).unwrap(), std::process::id().to_string());
    assert!(log_text(&r).contains("another session is already running"));
    let _ = fs::remove_dir_all(&r);
}

#[test]
fn sigterm_stops_child_and_cleans_up() {
    let r = root("term");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    fake_home(&r, "echo $$ > \"$REVIVE_ROOT/home.pid\"; exec sleep 30");
    let mut child = session(&r).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let home_pid = r.join("home.pid");
    let t0 = Instant::now();
    while !home_pid.exists() && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(r.join("run/session.pid").exists());
    let hp: i32 = fs::read_to_string(&home_pid).unwrap().trim().parse().unwrap();
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let t0 = Instant::now();
    let st = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        assert!(t0.elapsed() < Duration::from_secs(5), "session did not stop");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(st.code(), Some(0));
    assert!(!r.join("run/session.pid").exists());
    assert!(!Path::new(&format!("/proc/{hp}")).exists(), "home still running");
    assert!(r.join("DONT_START_FRAMEWORK").exists(), "stop is not a return to stock");
    assert!(log_text(&r).contains("session stop"));
    let _ = fs::remove_dir_all(&r);
}

/// SIGHUP, SIGUSR1 and SIGUSR2 as bits of a `/proc/<pid>/status` signal mask.
const POWER_SIGNALS: u64 = 1 << (libc::SIGHUP - 1) | 1 << (libc::SIGUSR1 - 1) | 1 << (libc::SIGUSR2 - 1);

/// The `field` mask (`SigBlk`, `ShdPnd`, …) in `/proc/<pid>/status` text (0 if missing).
fn mask(status: &str, field: &str) -> u64 {
    let line = status.lines().find_map(|l| l.strip_prefix(field)?.strip_prefix(':'));
    line.and_then(|v| u64::from_str_radix(v.trim(), 16).ok()).unwrap_or(0)
}

#[test]
fn power_events_reach_home_as_signals_and_the_watcher_dies_with_the_session() {
    let r = root("power");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    // A home that never sets handlers: the signals must wait for it, never kill it (the real
    // home unblocks them once its handlers are set).
    fake_home(&r, r#"echo $$ >> "$REVIVE_ROOT/home.pids"
while :; do sleep 0.1; done"#);
    // A fake lipc-wait-event: powerd's lines (and others) the moment home has started.
    let watcher = r.join("lipc-wait-event");
    fs::write(
        &watcher,
        r#"#!/bin/sh
echo "$$ $*" > "$REVIVE_ROOT/watcher"
while [ ! -f "$REVIVE_ROOT/home.pids" ]; do sleep 0.01; done
for line in "goingToScreenSaver 2" "readyToSuspend 60" "resuming" "  outOfScreenSaver   1 " "userShutdown"; do
  echo "$line"
done
exec sleep 30
"#,
    )
    .unwrap();
    fs::set_permissions(&watcher, fs::Permissions::from_mode(0o755)).unwrap();
    let mut child = session(&r).env("REVIVE_LIPC_WAIT_EVENT", &watcher).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let home = || fs::read_to_string(r.join("home.pids")).unwrap_or_default().lines().next().and_then(|p| p.parse::<i32>().ok());
    let status = || home().and_then(|p| fs::read_to_string(format!("/proc/{p}/status")).ok()).unwrap_or_default();
    let t0 = Instant::now();
    while mask(&status(), "ShdPnd") & POWER_SIGNALS != POWER_SIGNALS && t0.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let home_status = status();
    let w = fs::read_to_string(r.join("watcher")).unwrap_or_default();
    // Stopped before any assert, so a failure never leaves the session running.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let log = log_text(&r);
    assert_eq!(fs::read_to_string(r.join("home.pids")).unwrap().lines().count(), 1, "home was killed and restarted: {log}");
    assert_eq!(mask(&home_status, "SigBlk") & POWER_SIGNALS, POWER_SIGNALS, "home starts with them blocked");
    assert_eq!(mask(&home_status, "ShdPnd") & POWER_SIGNALS, POWER_SIGNALS, "all three are waiting for home: {log}");
    let (pid, args) = w.trim().split_once(' ').unwrap();
    assert_eq!(args, "-m com.lab126.powerd *");
    assert!(wait_gone(pid.parse().unwrap(), 3), "the watcher survived the stop");
    assert!(log.contains("power: goingToScreenSaver -> home") && log.contains("power: userShutdown -> home"), "{log}");
    // A resume goes back to the screensaver: only outOfScreenSaver wakes home.
    assert!(!log.contains("resuming") && !log.contains("readyToSuspend"), "{log}");
    let _ = fs::remove_dir_all(&r);
}

fn wait_gone(pid: i32, secs: u64) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn sigterm_kills_grandchildren_that_ignore_term() {
    let r = root("grand");
    fs::write(r.join("DONT_START_FRAMEWORK"), b"").unwrap();
    // home starts a grandchild that ignores SIGTERM (like a slow luajit), then waits.
    fake_home(
        &r,
        r#"sh -c 'trap "" TERM; echo $$ > "$REVIVE_ROOT/gc.pid"; while :; do sleep 1; done' &
echo $$ > "$REVIVE_ROOT/home.pid"
wait"#,
    );
    let mut child = session(&r).spawn().unwrap();
    let gc = r.join("gc.pid");
    let t0 = Instant::now();
    while !(gc.exists() && r.join("home.pid").exists()) && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(100));
    let gp: i32 = fs::read_to_string(&gc).unwrap().trim().parse().unwrap();
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let st = child.wait().unwrap();
    assert_eq!(st.code(), Some(0));
    assert!(wait_gone(gp, 3), "grandchild {gp} survived the stop");
    let _ = fs::remove_dir_all(&r);
}
