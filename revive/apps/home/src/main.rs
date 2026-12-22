use k4_platform::{
    http_get, mask_power_signals, POWER_SIGNALS, read_status, restore_driver_defaults_at, set_skip_buffers_equal, set_update_mode, DeviceStatus, Display, EinkFb, GrayFrame, InputReader, Rect,
    Refresh, System, UpdateMode, SKIP_BUFFERS_EQUAL_PATH, UPDATE_OVERRIDE_PATH,
};
use revive_core::ui_state::{load_ui_state, save_ui_state};
use revive_core::zones::tz_string;
use revive_core::{load_settings, local_now, scan_apps, set_zone, write_handoff, AppAction, Gesture, GestureTracker, Paths};
use revive_home::agenda::Agenda;
use revive_home::shell::{Presenter, Shell, Update};
use revive_home::sleep::{PowerSignal, Sleeper};
use revive_cal::now_unix;
use revive_home::weather_task::WeatherTask;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// The last power signal from revive-session (SIGUSR1/USR2/HUP), 0 once handled. Only the
/// latest counts: where powerd ended up is what the screen must show.
static POWER: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_power(sig: libc::c_int) {
    POWER.store(sig, Ordering::SeqCst);
}

/// Writes the driver's update mode; failures are logged only (host runs have no sysfs).
fn write_mode(mode: UpdateMode) {
    if let Err(e) = set_update_mode(mode) {
        eprintln!("home: cannot write {} to {UPDATE_OVERRIDE_PATH}: {e}", mode as u8);
    }
}

/// Puts the e-ink driver back the way the stock UI expects it (`override_upd_mode` = 0,
/// `skip_buffers_equal` = 1) when dropped: on every return from `run` (normal exit,
/// hand-off, SIGTERM/SIGINT, I/O error).
struct RestoreDriver;
impl Drop for RestoreDriver {
    fn drop(&mut self) {
        let dir = std::path::Path::new(UPDATE_OVERRIDE_PATH).parent().unwrap_or(std::path::Path::new("/"));
        if let Err(e) = restore_driver_defaults_at(dir) {
            eprintln!("home: cannot restore e-ink driver defaults in {}: {e}", dir.display());
        }
    }
}

const STATUS_EVERY: Duration = Duration::from_secs(60);
/// No key for this long: background work (book covers) may start.
const IDLE_AFTER: Duration = Duration::from_millis(300);
/// No key for this long after a tab switch: the tab bar's ghost is flashed away.
const WIPE_AFTER: Duration = Duration::from_millis(500);
/// How long one weather fetch may take before wget is killed, in seconds.
const WGET_TIMEOUT_S: u32 = 15;
/// How long the "Restarting…" screen waits for init to stop home before giving up.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(60);

/// If the main loop does not come round for this long, home is frozen (seconds; the longest
/// known wait is a 15 s weather fetch).
const FROZEN_AFTER_S: u32 = 90;

/// Restarts the freeze timer. If it runs out, SIGALRM ends home, and revive-session starts it
/// again like after a crash. The timer stands still while the Kindle is suspended.
fn still_alive() {
    unsafe {
        libc::alarm(FROZEN_AFTER_S);
    }
}

/// Prints `label: N ms` to stderr when `REVIVE_TIMING=1`.
struct Timing(bool);
impl Timing {
    fn mark(&self, label: &str, since: Instant) {
        if self.0 {
            eprintln!("timing: {label}: {} ms", since.elapsed().as_millis());
        }
    }
}

/// The home screen main loop. Returns on SIGTERM/SIGINT (Ok) or after writing a hand-off.
fn run() -> std::io::Result<()> {
    // First of all: these signals' default action would kill home. revive-session starts
    // home with them blocked, so any sent before now are still pending.
    for sig in POWER_SIGNALS {
        unsafe {
            libc::signal(sig, on_power as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
    if let Err(e) = mask_power_signals(libc::SIG_UNBLOCK) {
        eprintln!("home: cannot unblock the power signals: {e}");
    }
    let timing = Timing(std::env::var("REVIVE_TIMING").is_ok_and(|v| v == "1"));
    let start = Instant::now();
    let paths = Paths::from_env();
    let settings = load_settings(&paths.settings());
    let mut zone = settings.time_zone.clone();
    if let Some(tz) = tz_string(&zone) {
        set_zone(tz);
    }
    let t = Instant::now();
    let fonts = ink_ui::Fonts::embedded();
    timing.mark("Fonts::embedded", t);
    let manifests = scan_apps(&paths.apps_dir());
    let t = Instant::now();
    let status = read_status(&DeviceStatus::UNKNOWN);
    timing.mark("read_status", t);
    let full_every = settings.full_refresh_every;
    let mut tracker = GestureTracker::new(settings.long_press_ms);
    let t = Instant::now();
    let agenda = Agenda::load(&paths).shared();
    timing.mark("Agenda::load", t);
    let system = System::real();
    let mut shell = Shell::new(fonts, settings, &manifests, local_now(), status, agenda, &paths, system.clone());
    let mut sleeper = Sleeper::new(paths.wallpapers_dir(), system);
    // Back from KOReader (or a restart): the same tab, Books folder and book as before.
    if let Some(s) = load_ui_state(&paths.ui_state(), now_unix()) {
        shell.restore(&s);
    }
    // Once only: a later restart (a crash) starts afresh.
    let _ = std::fs::remove_file(paths.ui_state());
    if let Ok(text) = std::fs::read_to_string(paths.notice()) {
        let _ = std::fs::remove_file(paths.notice());
        shell.tell(ink_ui::lang::known(&text));
    }
    let mut weather = WeatherTask::start(paths.weather_cache(), &mut shell, |url: &str| http_get(url, WGET_TIMEOUT_S));

    let mut fb = EinkFb::open("/dev/fb0")?;
    let mut input = InputReader::open(&["/dev/input/event0", "/dev/input/event1"])?;
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }

    let _restore = RestoreDriver;
    // Home's normal driver state: never skip "unchanged" buffers, GC16 partials without a
    // flash. The first (clearing) frame below writes GrayClear and then GrayNoFlash.
    if let Err(e) = set_skip_buffers_equal(false) {
        eprintln!("home: cannot write 0 to {SKIP_BUFFERS_EQUAL_PATH}: {e}");
    }
    write_mode(UpdateMode::GrayNoFlash);
    let mut presenter = Presenter::with_modes(full_every, Box::new(write_mode), Box::new(std::thread::sleep));
    let t = Instant::now();
    // The sleep screen instead if powerd is in its screensaver (home started while asleep).
    sleeper.first_frame(&mut shell);
    timing.mark("first render", t);
    let t = Instant::now();
    presenter.present(&mut fb, &shell.canvas.frame, true)?;
    timing.mark("first present (full)", t);
    timing.mark("start to first frame", start);

    let mut last_status = Instant::now();
    let mut last_key = Instant::now();
    // What the screen still has to show.
    let mut pending = Update::None;
    while !STOP.load(Ordering::SeqCst) {
        still_alive();
        // Quicker ticks while covers are being built, so they appear soon.
        let mut timeout = if POWER.load(Ordering::SeqCst) != 0 { 0 } else if sleeper.awake() && shell.busy() { 100 } else { 1000 };
        // Back in time for a held key's next move, the end of a flash and the start of one.
        let wipe_in = (sleeper.awake() && presenter.has_ghost()).then(|| WIPE_AFTER.saturating_sub(last_key.elapsed()));
        for wait in [tracker.repeat_in(Instant::now()), presenter.settling(), wipe_in].into_iter().flatten() {
            timeout = timeout.min(wait.as_millis() as i32 + 1);
        }
        let events = input.poll(timeout)?;
        if presenter.settling().is_some_and(|left| left.is_zero()) {
            presenter.settle();
        }
        if let Some(sig) = PowerSignal::from_signal(POWER.swap(0, Ordering::SeqCst)) {
            let status = read_status(&shell.status);
            if let Err(e) = sleeper.handle(sig, &mut shell, &mut presenter, &mut fb, &mut weather, local_now(), status) {
                eprintln!("home: cannot draw the {sig:?} screen: {e}");
            }
            last_status = Instant::now();
            pending = Update::None;
            // Keys pressed before the signal must not act on the new screen.
            tracker.reset();
            continue;
        }
        if shell.settings().time_zone != zone {
            zone = shell.settings().time_zone.clone();
            if let Some(tz) = tz_string(&zone) {
                set_zone(tz);
                shell.agenda.borrow_mut().import();
            }
        }
        // Asleep or shutting down: keys do nothing; the clock, status, weather and covers wait.
        let awake = sleeper.awake();
        let mut gestures: Vec<Gesture> = events.iter().filter_map(|ev| tracker.feed(ev)).collect();
        if let Some(key) = tracker.held() {
            // Asking the driver too: a release that got lost must not leave a key repeating.
            if awake && shell.repeats(key) && input.any_key_held().unwrap_or(false) {
                gestures.extend(tracker.repeat(Instant::now()));
            } else {
                tracker.reset();
            }
        }
        if !events.is_empty() || !gestures.is_empty() {
            last_key = Instant::now();
        }
        // The clock first, so apps see a fresh "today" (after midnight or a suspend) when
        // they handle the gestures below.
        let mut update = Update::None;
        let now = local_now();
        if awake && now != shell.now {
            shell.set_now(now);
            update = Update::Quiet;
        }
        for g in gestures {
            // Tab switches are ordinary redraws (partial, every Nth full) plus a later tab-bar flash.
            let before = shell.selected();
            let action = sleeper.on_gesture(&mut shell, g);
            if let AppAction::Handoff(h) = &action {
                if let Err(e) = shell.announce_handoff(&mut presenter, &mut fb, h) {
                    eprintln!("home: cannot draw hand-off message: {e}");
                }
                let _ = std::fs::create_dir_all(&paths.run);
                if let Err(e) = save_ui_state(&paths.ui_state(), &shell.ui_state(now_unix())) {
                    eprintln!("home: cannot write {}: {e}", paths.ui_state().display());
                }
                match write_handoff(&paths.handoff(), h) {
                    Ok(()) => return Ok(()),
                    Err(e) => eprintln!("home: cannot write {}: {e}", paths.handoff().display()),
                }
            }
            if let AppAction::Power(p) = &action {
                match shell.power(&mut presenter, &mut fb, *p) {
                    // Shutting down: the message stays until init stops this process.
                    Ok(()) => {
                        let deadline = Instant::now() + SHUTDOWN_WAIT;
                        while !STOP.load(Ordering::SeqCst) && Instant::now() < deadline {
                            still_alive();
                            std::thread::sleep(Duration::from_millis(200));
                        }
                        if STOP.load(Ordering::SeqCst) {
                            return Ok(());
                        }
                        eprintln!("home: still running {} s after {p:?}; back to the screen", SHUTDOWN_WAIT.as_secs());
                        // Keys pressed at the message must not act now.
                        let _ = input.poll(0);
                        update = update.max(Update::Counted);
                        break;
                    }
                    Err(e) => {
                        eprintln!("home: cannot {p:?}: {e}");
                        update = update.max(Update::Counted);
                    }
                }
            }
            update = update.max(Update::from_action(&action));
            if shell.selected() != before && update >= Update::Counted {
                update = Update::TabSwitch;
            }
        }
        presenter.set_full_every(shell.settings().full_refresh_every);
        if !awake {
            continue;
        }
        if last_status.elapsed() >= STATUS_EVERY {
            last_status = Instant::now();
            let s = read_status(&shell.status);
            if s != shell.status {
                shell.status = s;
                update = update.max(Update::Quiet);
            }
        }
        if weather.tick(&mut shell) {
            update = update.max(Update::Quiet);
        }
        if shell.tick(last_key.elapsed() >= IDLE_AFTER) {
            update = update.max(Update::Quiet);
        }
        pending = pending.max(update);
        // During a flash keys keep acting; the screen catches up right after it.
        if pending != Update::None && presenter.settling().is_none() {
            let update = std::mem::replace(&mut pending, Update::None);
            let t = Instant::now();
            shell.render();
            timing.mark("render", t);
            let t = Instant::now();
            let mode = presenter.update(&mut fb, &shell.canvas.frame, update)?;
            if timing.0 {
                eprintln!("timing: present {update:?} {mode:?}: {} ms", t.elapsed().as_millis());
            }
        } else if presenter.settling().is_none() && last_key.elapsed() >= WIPE_AFTER {
            presenter.wipe_ghost(&mut fb)?;
        }
    }
    Ok(())
}

fn selftest(secs: u64) -> std::io::Result<()> {
    let mut fb = EinkFb::open("/dev/fb0")?;
    let (w, h) = fb.size();
    println!("fb size {w}x{h}");
    let mut frame = GrayFrame::new(w, h, 255);
    for y in 300..500 {
        for x in 200..400 {
            frame.set(x, y, 0);
        }
    }
    fb.present(&frame, Rect { x: 0, y: 0, w: w as i32, h: h as i32 }, Refresh::Full)?;
    println!("drew black 200x200 square at (200,300)");
    let mut input = InputReader::open(&["/dev/input/event0", "/dev/input/event1"])?;
    println!("Back (158) held: {}", input.key_held(158)?);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for ev in input.poll(200)? {
            println!("{:?} {:?} t={}ms", ev.key, ev.action, ev.time_ms);
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let secs = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
        if let Err(e) = selftest(secs) {
            eprintln!("selftest failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = run() {
        eprintln!("home: {e}");
        std::process::exit(1);
    }
}
