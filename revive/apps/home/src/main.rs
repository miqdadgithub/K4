use k4_platform::{read_status, set_update_override, Display, EinkFb, GrayFrame, InputReader, Rect, Refresh, UPDATE_OVERRIDE_PATH};
use revive_core::{load_settings, local_now, scan_apps, write_handoff, AppAction, GestureTracker, Paths};
use revive_home::shell::{Presenter, Shell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Turns the driver's partial-update override on for as long as it lives, and back off
/// when dropped: on every return from `run` (normal exit, hand-off, SIGTERM/SIGINT, I/O
/// error). Failures are logged only (host runs have no sysfs).
struct UpdateOverride;
impl UpdateOverride {
    fn on() -> Self {
        if let Err(e) = set_update_override(true) {
            eprintln!("home: cannot enable {UPDATE_OVERRIDE_PATH}: {e}");
        }
        UpdateOverride
    }
}
impl Drop for UpdateOverride {
    fn drop(&mut self) {
        if let Err(e) = set_update_override(false) {
            eprintln!("home: cannot reset {UPDATE_OVERRIDE_PATH}: {e}");
        }
    }
}

const STATUS_EVERY: Duration = Duration::from_secs(60);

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
    let timing = Timing(std::env::var("REVIVE_TIMING").is_ok_and(|v| v == "1"));
    let start = Instant::now();
    let paths = Paths::from_env();
    let settings = load_settings(&paths.settings());
    let t = Instant::now();
    let fonts = ink_ui::Fonts::embedded();
    timing.mark("Fonts::embedded", t);
    let manifests = scan_apps(&paths.apps_dir());
    let t = Instant::now();
    let status = read_status();
    timing.mark("read_status", t);
    let full_every = settings.full_refresh_every;
    let mut tracker = GestureTracker::new(settings.long_press_ms);
    let mut shell = Shell::new(fonts, settings, &manifests, local_now(), status);

    let mut fb = EinkFb::open("/dev/fb0")?;
    let mut input = InputReader::open(&["/dev/input/event0", "/dev/input/event1"])?;
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }

    let _override = UpdateOverride::on();
    let mut presenter = Presenter::new(full_every);
    let t = Instant::now();
    shell.render();
    timing.mark("first render", t);
    let t = Instant::now();
    presenter.present(&mut fb, &shell.canvas.frame, true)?;
    timing.mark("first present (full)", t);
    timing.mark("start to first frame", start);

    let mut last_status = Instant::now();
    while !STOP.load(Ordering::SeqCst) {
        let events = input.poll(1000)?;
        // dirty: user-visible change (counts toward the periodic full refresh);
        // tick: clock/status only (always a quiet partial refresh of the changed area).
        let (mut dirty, mut tick, mut switched) = (false, false, false);
        for ev in &events {
            let Some(g) = tracker.feed(ev) else { continue };
            // Tab switches are ordinary redraws (partial, every Nth full) plus a tab-bar flash.
            let before = shell.selected();
            match shell.on_gesture(g) {
                AppAction::Handoff(h) => {
                    let _ = std::fs::create_dir_all(&paths.run);
                    match write_handoff(&paths.handoff(), &h) {
                        Ok(()) => return Ok(()),
                        Err(e) => eprintln!("home: cannot write {}: {e}", paths.handoff().display()),
                    }
                }
                AppAction::Redraw => dirty = true,
                AppAction::None => {}
            }
            switched |= shell.selected() != before;
        }
        let now = local_now();
        if now != shell.now {
            shell.now = now;
            tick = true;
        }
        if last_status.elapsed() >= STATUS_EVERY {
            last_status = Instant::now();
            let s = read_status();
            if s != shell.status {
                shell.status = s;
                tick = true;
            }
        }
        if dirty || tick {
            let t = Instant::now();
            shell.render();
            timing.mark("render", t);
            let t = Instant::now();
            let mode = if dirty && switched {
                presenter.present_tab_switch(&mut fb, &shell.canvas.frame)?
            } else if dirty {
                presenter.present(&mut fb, &shell.canvas.frame, false)?
            } else {
                presenter.present_quiet(&mut fb, &shell.canvas.frame)?
            };
            if timing.0 {
                eprintln!("timing: present {mode:?}: {} ms", t.elapsed().as_millis());
            }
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
