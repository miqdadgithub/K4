//! Sleep, wake and shutdown: the screens, the wallpaper and the power state machine.
use ink_ui::{Canvas, Fonts, SCREEN_H, SCREEN_W};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, UpdateMode, WifiState};
use revive_core::{AppAction, Gesture, LocalTime, Paths, Settings};
use revive_home::agenda::Agenda;
use revive_home::shell::{Presenter, Shell};
use revive_home::sleep::{load_wallpaper, strip_text, wallpaper_for, PowerSignal, PowerState, Sleeper, STRIP_H};
use revive_home::weather_task::WeatherTask;
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-sleep-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths { Paths::from_root(Some(&self.0)) }
}
impl Drop for TempRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

/// 21:14, Sunday 20 December 2026.
const EVENING: LocalTime = LocalTime { year: 2026, month: 12, day: 20, weekday: 0, hour: 21, minute: 14 };
const FULL: Rect = Rect { x: 0, y: 0, w: 600, h: 800 };

fn status(wifi: WifiState) -> DeviceStatus { DeviceStatus { battery_pct: 89, charging: false, wifi } }

fn grey_png(w: u32, h: u32, color: png::ColorType, fill: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let channels = match color { png::ColorType::Rgb => 3, _ => 1 };
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend(std::iter::repeat_n(fill(x, y), channels));
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(color);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    out
}

#[test]
fn power_signals_come_from_usr1_usr2_and_hup() {
    assert_eq!(PowerSignal::from_signal(libc::SIGUSR1), Some(PowerSignal::Sleep));
    assert_eq!(PowerSignal::from_signal(libc::SIGUSR2), Some(PowerSignal::Wake));
    assert_eq!(PowerSignal::from_signal(libc::SIGHUP), Some(PowerSignal::Shutdown));
    assert_eq!(PowerSignal::from_signal(0), None);
    assert_eq!(PowerSignal::from_signal(libc::SIGTERM), None);
}

#[test]
fn the_strip_says_sleeping_with_the_time_and_battery() {
    assert_eq!(strip_text(&EVENING, true, 89), "Sleeping \u{b7} 21:14 \u{b7} 89 %");
    assert_eq!(strip_text(&EVENING, false, 5), "Sleeping \u{b7} 9:14 PM \u{b7} 5 %");
    assert!(Fonts::embedded().has_glyph('\u{b7}'), "the fonts draw the middle dot");
}

#[test]
fn the_wallpaper_changes_each_day_and_stays_all_day() {
    let root = TempRoot::new("choice");
    let dir = root.paths().wallpapers_dir();
    assert_eq!(dir, root.0.join("us/wallpapers"));
    assert_eq!(wallpaper_for(&dir, &EVENING), None, "no folder");
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(wallpaper_for(&dir, &EVENING), None, "an empty folder");
    for name in ["b.png", "a.png", "C.PNG", "notes.txt", "d.jpg"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let at = |day: u32, hour: u32| wallpaper_for(&dir, &LocalTime { day, hour, ..EVENING }).unwrap();
    assert_eq!(at(20, 0), at(20, 23), "the same all day");
    let week: Vec<PathBuf> = (14..20).map(|d| at(d, 12)).collect();
    // Three PNGs (any case), in turn: each once in three days, then again.
    assert_eq!(week[0], week[3]);
    assert_eq!(week[1], week[4]);
    let mut three: Vec<&PathBuf> = week[..3].iter().collect();
    three.sort();
    assert_eq!(three, [&dir.join("C.PNG"), &dir.join("a.png"), &dir.join("b.png")]);
}

#[test]
fn wallpapers_are_decoded_centred_or_refused() {
    let root = TempRoot::new("decode");
    let p = root.0.join("w.png");
    // A full-size grey wallpaper comes back as it is.
    fs::write(&p, grey_png(600, 800, png::ColorType::Grayscale, |x, y| ((x + y) % 256) as u8)).unwrap();
    let f = load_wallpaper(&p).unwrap();
    assert_eq!((f.width, f.height), (600, 800));
    assert_eq!((f.get(10, 20), f.get(599, 799)), (30, ((599 + 799) % 256) as u8));
    // A smaller one (RGB too) is centred on white.
    fs::write(&p, grey_png(300, 400, png::ColorType::Rgb, |_, _| 0)).unwrap();
    let f = load_wallpaper(&p).unwrap();
    assert_eq!((f.width, f.height), (600, 800));
    assert_eq!((f.get(149, 199), f.get(150, 200), f.get(449, 599), f.get(450, 600)), (255, 0, 0, 255));
    // Too wide, too tall, too big a file, not a PNG, missing: errors, never a panic.
    for (w, h) in [(601, 800), (600, 801), (800, 600)] {
        fs::write(&p, grey_png(w, h, png::ColorType::Grayscale, |_, _| 0)).unwrap();
        assert!(load_wallpaper(&p).is_err(), "{w}x{h}");
    }
    let mut big = grey_png(10, 10, png::ColorType::Grayscale, |_, _| 0);
    big.resize(2 * 1024 * 1024 + 1, 0);
    fs::write(&p, &big).unwrap();
    assert!(load_wallpaper(&p).is_err(), "over 2 MB");
    fs::write(&p, b"\x89PNG\r\n\x1a\nbroken").unwrap();
    assert!(load_wallpaper(&p).is_err());
    fs::write(&p, include_bytes!("../../../crates/revive-core/tests/fixtures/cover.jpg")).unwrap();
    assert!(load_wallpaper(&p).is_err(), "a JPEG");
    assert!(load_wallpaper(&root.0.join("missing.png")).is_err());
}

// ---------------------------------------------------------------- the state machine

#[derive(Debug, PartialEq, Clone)]
enum Ev { Mode(UpdateMode), Show(Rect, Refresh), Wait, Cmd(String) }
type Log = Rc<RefCell<Vec<Ev>>>;
struct RecDisplay(Log);
impl Display for RecDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> {
        self.0.borrow_mut().push(Ev::Show(rect, mode));
        Ok(())
    }
}

const WIFI_GET: &str = "/usr/bin/lipc-get-prop -i com.lab126.cmd wirelessEnable";

/// A clean full refresh: GC flash of the whole screen (the mode goes back later).
fn clean_full() -> Vec<Ev> {
    vec![Ev::Mode(UpdateMode::GrayClear), Ev::Show(FULL, Refresh::Full)]
}

/// A system whose Wi-Fi reads `wifi` ("1"/"0"), its commands logged.
fn system(log: &Log, wifi: &'static str) -> System {
    let l = log.clone();
    System::new(Rc::new(move |p: &str, a: &[&str]| {
        l.borrow_mut().push(Ev::Cmd(format!("{p} {}", a.join(" "))));
        Ok(if p.ends_with("lipc-get-prop") { wifi.to_string() } else { String::new() })
    }))
}

struct Rig {
    root: TempRoot,
    log: Log,
    shell: Shell,
    presenter: Presenter,
    display: RecDisplay,
    sleeper: Sleeper,
    weather: WeatherTask,
    fetches: Arc<AtomicUsize>,
}

impl Rig {
    /// Home on the Calendar tab, on screen; Wi-Fi reads `wifi`; the weather fetcher counts
    /// its calls and fails.
    fn new(name: &str, settings: Settings, wifi: &'static str) -> Rig {
        let root = TempRoot::new(name);
        let log: Log = Default::default();
        let sys = system(&log, wifi);
        let paths = root.paths();
        let mut shell = Shell::new(Fonts::embedded(), settings, &[], EVENING, status(WifiState::Connected), Agenda::load(&paths).shared(), &paths, sys.clone());
        let fetches = Arc::new(AtomicUsize::new(0));
        let n = fetches.clone();
        let weather = WeatherTask::start(paths.weather_cache(), &mut shell, move |_: &str| {
            n.fetch_add(1, Ordering::SeqCst);
            Err(std::io::Error::other("offline"))
        });
        let (modes, waits) = (log.clone(), log.clone());
        let presenter = Presenter::with_modes(8, Box::new(move |m| modes.borrow_mut().push(Ev::Mode(m))), Box::new(move |_| waits.borrow_mut().push(Ev::Wait)));
        let mut rig = Rig { sleeper: Sleeper::new(paths.wallpapers_dir(), sys), root, display: RecDisplay(log.clone()), log, shell, presenter, weather, fetches };
        for k in [Key::Right, Key::Right] {
            rig.shell.on_gesture(Gesture::Tap(k));
        }
        rig.shell.render();
        rig.presenter.present(&mut rig.display, &rig.shell.canvas.frame, true).unwrap();
        rig.take_log();
        rig
    }

    fn signal(&mut self, s: PowerSignal) {
        self.sleeper.handle(s, &mut self.shell, &mut self.presenter, &mut self.display, &mut self.weather, EVENING, status(WifiState::Connected)).unwrap();
    }

    /// What was sent and run so far; then the panel settles, as in the main loop.
    fn take_log(&mut self) -> Vec<Ev> {
        let log = self.log.take();
        self.presenter.settle();
        self.log.take();
        log
    }

    /// What the current tab looks like, rendered afresh.
    fn tab_frame(&mut self) -> GrayFrame {
        let shown = self.shell.canvas.frame.clone();
        self.shell.render();
        std::mem::replace(&mut self.shell.canvas.frame, shown)
    }

    /// Ticks the weather until its worker is idle (at most 5 s).
    fn drain_weather(&mut self) {
        for _ in 0..500 {
            self.weather.tick(&mut self.shell);
            if !self.weather.busy() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the weather worker is still busy after 5 s");
    }
}

fn strip_has_ink(f: &GrayFrame) -> bool {
    (SCREEN_H - STRIP_H + 4..SCREEN_H).any(|y| (0..SCREEN_W).any(|x| f.get(x as u32, y as u32) < 128))
}

#[test]
fn sleep_is_one_clean_full_refresh_and_keys_wait_for_the_wake() {
    let mut rig = Rig::new("sleep", Settings::default(), "1");
    let tab = rig.tab_frame();
    assert!(rig.sleeper.awake());
    rig.signal(PowerSignal::Sleep);
    assert_eq!(rig.take_log(), clean_full(), "one clean full refresh");
    assert_eq!(rig.sleeper.state(), PowerState::Sleeping);
    assert!(!rig.sleeper.awake());
    let f = rig.shell.canvas.frame.clone();
    assert_ne!(f, tab);
    // The strip's 2 px rule and its text.
    let rule = SCREEN_H - STRIP_H;
    assert!((0..SCREEN_W).all(|x| f.get(x as u32, rule as u32) == 0 && f.get(x as u32, rule as u32 + 1) == 0));
    assert!(strip_has_ink(&f));
    // Asleep already (goingToScreenSaver again): no second flash.
    rig.signal(PowerSignal::Sleep);
    assert!(rig.take_log().is_empty());
    // Keys while asleep do nothing.
    for k in [Key::Left, Key::Select, Key::Home, Key::Menu] {
        assert_eq!(rig.sleeper.on_gesture(&mut rig.shell, Gesture::Tap(k)), AppAction::None);
    }
    assert_eq!(rig.sleeper.on_gesture(&mut rig.shell, Gesture::Hold(Key::Select)), AppAction::None);
    assert_eq!(rig.shell.selected(), 2, "still on Calendar");
    assert!(rig.take_log().is_empty(), "nothing drawn, no commands");
}

#[test]
fn wake_redraws_the_tab_cleanly_and_lets_the_weather_fetch_at_once() {
    let mut rig = Rig::new("wake", Settings::default(), "1");
    // A fetch now leaves the weather fresh: nothing more until 30 min later or a wake.
    rig.weather.tick(&mut rig.shell);
    rig.drain_weather();
    let fetched = rig.fetches.load(Ordering::SeqCst);
    assert!(fetched > 0);
    rig.weather.tick(&mut rig.shell);
    assert!(!rig.weather.busy());
    rig.signal(PowerSignal::Sleep);
    rig.take_log();
    rig.signal(PowerSignal::Wake);
    assert!(rig.sleeper.awake());
    // The clean redraw first; then Wi-Fi is read (it was on: never switched).
    assert_eq!(rig.take_log(), [clean_full(), vec![Ev::Cmd(WIFI_GET.into())]].concat());
    let tab = rig.tab_frame();
    assert_eq!(rig.shell.canvas.frame, tab, "the current tab, drawn afresh");
    assert_eq!(rig.shell.selected(), 2);
    rig.weather.tick(&mut rig.shell);
    assert!(rig.weather.busy(), "woke(): a fetch starts at once");
    rig.drain_weather();
    assert!(rig.fetches.load(Ordering::SeqCst) > fetched);
    // Keys work again.
    assert_ne!(rig.sleeper.on_gesture(&mut rig.shell, Gesture::Tap(Key::Left)), AppAction::None);
    // A second wake (resuming, then outOfScreenSaver) changes nothing.
    rig.signal(PowerSignal::Wake);
    assert!(rig.take_log().is_empty());
}

#[test]
fn wake_turns_wifi_on_when_asked() {
    let set_on = Ev::Cmd("/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 1".into());
    let mut rig = Rig::new("wifi-off", Settings::default(), "0");
    rig.signal(PowerSignal::Sleep);
    rig.take_log();
    rig.signal(PowerSignal::Wake);
    assert_eq!(rig.take_log(), [clean_full(), vec![Ev::Cmd(WIFI_GET.into()), set_on]].concat(), "the screen first, then Wi-Fi");
    let mut rig = Rig::new("wifi-stays-off", Settings { wifi_on_wake: false, ..Settings::default() }, "0");
    rig.signal(PowerSignal::Sleep);
    rig.signal(PowerSignal::Wake);
    assert!(rig.take_log().iter().all(|e| !matches!(e, Ev::Cmd(_))), "not even read");
}

#[test]
fn shutdown_screen_is_clean_and_keys_wait() {
    let mut rig = Rig::new("hup", Settings::default(), "0");
    rig.weather.tick(&mut rig.shell);
    rig.drain_weather();
    rig.signal(PowerSignal::Shutdown);
    assert_eq!(rig.take_log(), clean_full());
    assert_eq!(rig.sleeper.state(), PowerState::ShuttingDown { was_sleeping: false });
    let f = rig.shell.canvas.frame.clone();
    assert!((370..420).any(|y| (0..600).any(|x| f.get(x, y) < 128)), "the message in the middle");
    assert!((430..480).any(|y| (0..600).any(|x| f.get(x, y) < 128)), "REVIVE under it");
    assert!((0..300).all(|y| (0..600).all(|x| f.get(x, y) == 255)), "no top bar");
    assert!((720..800).all(|y| (0..600).all(|x| f.get(x, y) == 255)), "no tab bar");
    assert_eq!(rig.sleeper.on_gesture(&mut rig.shell, Gesture::Tap(Key::Right)), AppAction::None);
    // powerd gave up the shutdown: back to the tab. The Kindle never slept, so Wi-Fi and
    // the weather are left alone.
    rig.signal(PowerSignal::Wake);
    assert!(rig.sleeper.awake());
    assert_eq!(rig.take_log(), clean_full());
    let tab = rig.tab_frame();
    assert_eq!(rig.shell.canvas.frame, tab);
    rig.weather.tick(&mut rig.shell);
    assert!(!rig.weather.busy(), "no woke()");
}

#[test]
fn a_shutdown_given_up_while_asleep_goes_back_to_the_sleep_screen() {
    // Measured: goingToScreenSaver, userShutdown, outOfShutdown, goingToScreenSaver.
    let mut rig = Rig::new("hup-asleep", Settings::default(), "0");
    rig.signal(PowerSignal::Sleep);
    let sleep = rig.shell.canvas.frame.clone();
    rig.signal(PowerSignal::Shutdown);
    assert_eq!(rig.sleeper.state(), PowerState::ShuttingDown { was_sleeping: true });
    rig.take_log();
    rig.signal(PowerSignal::Wake);
    assert_eq!(rig.take_log(), clean_full());
    assert_eq!(rig.sleeper.state(), PowerState::Sleeping);
    assert_eq!(rig.shell.canvas.frame, sleep);
    rig.signal(PowerSignal::Sleep);
    assert_eq!(rig.sleeper.state(), PowerState::Sleeping);
    assert!(rig.take_log().is_empty(), "no second flash; Wi-Fi untouched until a real wake");
}

#[test]
fn the_sleep_screen_shows_the_day_wallpaper_or_the_text_screen() {
    let mut rig = Rig::new("screens", Settings::default(), "1");
    rig.signal(PowerSignal::Sleep);
    let text = rig.shell.canvas.frame.clone();
    // The text screen: a big wordmark above the middle, white elsewhere at the top.
    assert!((250..400).any(|y| (0..600).any(|x| text.get(x, y) < 64)));
    assert!((0..100).all(|y| (0..600).all(|x| text.get(x, y) == 255)));
    // A black wallpaper fills all but the strip.
    let dir = rig.root.paths().wallpapers_dir();
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("night.png"), grey_png(600, 800, png::ColorType::Grayscale, |_, _| 0)).unwrap();
    rig.signal(PowerSignal::Wake);
    rig.signal(PowerSignal::Sleep);
    let wall = rig.shell.canvas.frame.clone();
    assert!((0..SCREEN_H - STRIP_H).all(|y| wall.get(300, y as u32) == 0 && wall.get(5, y as u32) == 0));
    assert!(strip_has_ink(&wall) && wall.get(300, (SCREEN_H - 3) as u32) == 255, "the white strip");
    // A broken wallpaper: the text screen again.
    fs::write(dir.join("night.png"), b"not a png").unwrap();
    rig.signal(PowerSignal::Wake);
    rig.signal(PowerSignal::Sleep);
    assert_eq!(rig.shell.canvas.frame, text);
}

#[test]
fn home_starts_asleep_when_powerd_is_in_its_screensaver() {
    let root = TempRoot::new("start");
    let paths = root.paths();
    // powerd's state reads `state` ("" : lipc fails); Wi-Fi reads on.
    let start = |state: &'static str| {
        let sys = System::new(Rc::new(move |p: &str, a: &[&str]| match (p.ends_with("lipc-get-prop"), a.contains(&"state")) {
            (true, true) if state.is_empty() => Err(std::io::Error::other("no lipc")),
            (true, true) => Ok(format!("{state}\n")),
            (true, false) => Ok("1".into()),
            _ => Ok(String::new()),
        }));
        let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], EVENING, status(WifiState::Connected), Agenda::load(&paths).shared(), &paths, sys.clone());
        let mut sleeper = Sleeper::new(paths.wallpapers_dir(), sys);
        sleeper.first_frame(&mut shell);
        let tab = { let mut s = Shell::new(Fonts::embedded(), Settings::default(), &[], EVENING, status(WifiState::Connected), Agenda::load(&paths).shared(), &paths, System::unavailable()); s.render(); s.canvas.frame };
        (sleeper.state(), shell.canvas.frame == tab)
    };
    assert_eq!(start("screenSaver"), (PowerState::Sleeping, false), "the sleep screen");
    assert_eq!(start("active"), (PowerState::Awake, true), "the tab");
    assert_eq!(start(""), (PowerState::Awake, true), "unknown counts as awake");
}

/// The drawing functions alone (the preview uses them).
#[test]
fn sleep_and_shutdown_screens_draw_without_a_shell() {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    revive_home::sleep::draw_sleep_screen(&mut c, &f, None, &EVENING, true, 89, None, 9);
    assert!(strip_has_ink(&c.frame));
    let mut n = Canvas::new(600, 800);
    revive_home::sleep::draw_sleep_screen(&mut n, &f, None, &EVENING, true, 89, Some("Wed 9 Dec · 09:00   Dentist"), 9);
    let rows = |c: &Canvas, ys: std::ops::Range<u32>| ys.flat_map(|y| (0..600u32).map(move |x| (x, y))).map(|(x, y)| c.frame.get(x, y)).collect::<Vec<_>>();
    assert!(rows(&c, 0..690) == rows(&n, 0..690), "the picture stays");
    assert!(rows(&c, 690..732) != rows(&n, 690..732), "the next event above the strip");
    assert!(rows(&c, 742..800) == rows(&n, 742..800), "the strip's own line does not move");
    let mut d = Canvas::new(600, 800);
    revive_home::sleep::draw_shutdown_screen(&mut d, &f, 9);
    assert_ne!(c.frame, d.frame);
}
