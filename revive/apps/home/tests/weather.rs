//! The weather worker, driven with a fake `wget` script that serves the captured answers.
use ink_ui::Fonts;
use k4_platform::{http_get_with, DeviceStatus, Key, System, WifiState};
use revive_core::layout::CONTENT;
use revive_core::weather::{forecast_url, geocode_url, load_weather, save_weather, Weather, IP_API_URL};
use revive_core::{load_settings, Gesture, LocalTime, LocationMode, Paths, Settings};
use revive_home::agenda::Agenda;
use revive_home::shell::Shell;
use revive_home::weather_task::WeatherTask;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const IPAPI: &str = include_str!("../../../crates/revive-core/tests/fixtures/ipapi.json");
const OPENMETEO: &str = include_str!("../../../crates/revive-core/tests/fixtures/openmeteo.json");
const GEOCODE: &str = include_str!("../../../crates/revive-core/tests/fixtures/geocode.json");
const NOT_FOUND_BODY: &str = r#"{"generationtime_ms":0.1}"#;

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-weather-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths { Paths::from_root(Some(&self.0)) }
    fn log(&self) -> PathBuf { self.0.join("wget.log") }
    /// The URLs the fake wget was asked for, in order.
    fn calls(&self) -> Vec<String> { fs::read_to_string(self.log()).unwrap_or_default().lines().map(str::to_string).collect() }

    /// A fake wget that logs each URL, waits `delay` seconds, then answers like the real
    /// services (`geocode` is the geocoder's body) or, with `fail`, exits 1.
    fn wget(&self, geocode: &str, delay: &str, fail: bool) -> PathBuf {
        for (name, body) in [("ipapi.json", IPAPI), ("openmeteo.json", OPENMETEO), ("geocode.json", geocode)] {
            fs::write(self.0.join(name), body).unwrap();
        }
        let d = self.0.display();
        let answer = if fail {
            "exit 1".to_string()
        } else {
            format!(
                "case \"$url\" in *ip-api.com*) cat '{d}/ipapi.json';; *geocoding-api*) cat '{d}/geocode.json';; *api.open-meteo.com*) cat '{d}/openmeteo.json';; *) exit 1;; esac"
            )
        };
        let p = self.0.join("wget");
        fs::write(&p, format!("#!/bin/sh\nfor a; do url=\"$a\"; done\necho \"$url\" >> '{}'\nsleep {delay}\n{answer}\n", self.log().display())).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}
impl Drop for TempRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

const NOW: LocalTime = LocalTime { year: 2026, month: 12, day: 19, weekday: 5, hour: 19, minute: 15 };
fn unix_now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 }

fn shell(root: &TempRoot, settings: Settings, wifi: WifiState) -> Shell {
    let status = DeviceStatus { battery_pct: 72, charging: false, wifi };
    Shell::new(Fonts::embedded(), settings, &[], NOW, status, Agenda::load(&root.paths()).shared(), &root.paths(), System::unavailable())
}

fn start(root: &TempRoot, shell: &mut Shell, wget: PathBuf) -> WeatherTask {
    WeatherTask::start(root.paths().weather_cache(), shell, move |url: &str| http_get_with(&wget, url, 15))
}

/// Ticks until the worker is idle (at most 5 s); true if anything asked for a redraw.
fn drain(task: &mut WeatherTask, shell: &mut Shell) -> bool {
    let mut redraw = false;
    for _ in 0..500 {
        redraw |= task.tick(shell);
        if !task.busy() {
            return redraw;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the worker is still busy after 5 s");
}

fn here() -> Settings {
    Settings { location_name: "Torino".into(), weather_lat: Some(45.0705), weather_lon: Some(7.68682), ..Settings::default() }
}

fn cached(fetched_unix: i64, located_unix: i64) -> Weather {
    Weather { temp_c: 3.0, code: 61, high_c: 5.0, low_c: 1.0, fetched_unix, place: "Torino".into(), located_unix }
}

#[test]
fn automatic_place_and_weather_arrive_in_the_background() {
    let root = TempRoot::new("auto");
    let mut shell = shell(&root, Settings::default(), WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", false));
    assert!(shell.weather.is_none());
    assert!(drain(&mut task, &mut shell));
    assert_eq!(root.calls(), [IP_API_URL.to_string(), forecast_url(45.0705, 7.68682)]);
    let s = shell.settings().clone();
    assert_eq!((s.location_mode, s.location_name.as_str(), s.weather_lat, s.weather_lon), (LocationMode::Auto, "Torino", Some(45.0705), Some(7.68682)));
    assert_eq!(load_settings(&root.paths().settings()), s, "saved through the shell");
    let w = shell.weather.clone().unwrap();
    assert_eq!((w.temp_c, w.code, w.high_c, w.low_c, w.place.as_str()), (10.6, 3, 12.4, 7.4, "Torino"));
    assert!((w.fetched_unix - unix_now()).abs() < 10 && (w.located_unix - unix_now()).abs() < 10, "{w:?}");
    assert_eq!(load_weather(&root.paths().weather_cache()), Some(w), "cached");
    // Fresh now: nothing more is fetched.
    for _ in 0..20 {
        assert!(!task.tick(&mut shell));
    }
    assert_eq!(root.calls().len(), 2);
}

#[test]
fn nothing_is_fetched_until_wifi_connects() {
    let root = TempRoot::new("wifi");
    let mut shell = shell(&root, Settings::default(), WifiState::On);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", false));
    for _ in 0..20 {
        assert!(!drain(&mut task, &mut shell));
    }
    shell.status.wifi = WifiState::Off;
    drain(&mut task, &mut shell);
    assert!(root.calls().is_empty() && shell.weather.is_none());
    shell.status.wifi = WifiState::Connected;
    assert!(drain(&mut task, &mut shell));
    assert_eq!(root.calls().len(), 2);
    assert!(shell.weather.is_some());
}

#[test]
fn a_fresh_cache_shows_at_once_and_is_not_fetched_again() {
    let root = TempRoot::new("fresh");
    let w = cached(unix_now() - 60, unix_now() - 60);
    save_weather(&root.paths().weather_cache(), &w).unwrap();
    let mut shell = shell(&root, here(), WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", false));
    assert_eq!(shell.weather, Some(w), "shown before any tick");
    assert!(!drain(&mut task, &mut shell));
    assert!(root.calls().is_empty());
}

#[test]
fn a_stale_cache_fetches_only_the_forecast_when_the_place_is_recent() {
    let root = TempRoot::new("stale");
    save_weather(&root.paths().weather_cache(), &cached(unix_now() - 3600, unix_now() - 3600)).unwrap();
    let mut shell = shell(&root, here(), WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", false));
    assert!(drain(&mut task, &mut shell));
    assert_eq!(root.calls(), [forecast_url(45.0705, 7.68682)]);
    assert_eq!(shell.weather.as_ref().map(|w| (w.temp_c, w.located_unix)), Some((10.6, unix_now() - 3600)));
    // A place found more than a day ago is looked up again.
    let root = TempRoot::new("stale-place");
    save_weather(&root.paths().weather_cache(), &cached(unix_now() - 3600, unix_now() - 25 * 3600)).unwrap();
    let mut shell2 = self::shell(&root, here(), WifiState::Connected);
    let mut task = start(&root, &mut shell2, root.wget(GEOCODE, "0", false));
    drain(&mut task, &mut shell2);
    assert_eq!(root.calls(), [IP_API_URL.to_string(), forecast_url(45.0705, 7.68682)]);
}

#[test]
fn failures_keep_the_cache_and_wait_before_trying_again() {
    let root = TempRoot::new("fail");
    let old = cached(unix_now() - 5 * 3600, unix_now() - 3600);
    save_weather(&root.paths().weather_cache(), &old).unwrap();
    let mut shell = shell(&root, here(), WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", true));
    assert!(!drain(&mut task, &mut shell));
    for _ in 0..20 {
        drain(&mut task, &mut shell);
    }
    assert_eq!(root.calls().len(), 1, "no retry before 30 min");
    assert_eq!(shell.weather, Some(old.clone()));
    assert_eq!(load_weather(&root.paths().weather_cache()), Some(old));
    // Wi-Fi coming back tries again at once.
    shell.status.wifi = WifiState::On;
    drain(&mut task, &mut shell);
    shell.status.wifi = WifiState::Connected;
    drain(&mut task, &mut shell);
    assert_eq!(root.calls().len(), 2);
}

#[test]
fn a_typed_city_is_looked_up_once() {
    let root = TempRoot::new("manual");
    let s = Settings { location_mode: LocationMode::Manual, location_name: "Torino".into(), ..Settings::default() };
    let mut shell = shell(&root, s, WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0", false));
    assert!(drain(&mut task, &mut shell));
    assert_eq!(root.calls(), [geocode_url("Torino"), forecast_url(45.07049, 7.68682)]);
    let s = shell.settings();
    assert_eq!((s.location_mode, s.location_name.as_str(), s.weather_lat, s.weather_lon), (LocationMode::Manual, "Torino", Some(45.07049), Some(7.68682)));
    assert_eq!(shell.weather.as_ref().map(|w| w.place.as_str()), Some("Torino"));
}

#[test]
fn an_unknown_city_is_said_in_settings_and_not_tried_again() {
    let root = TempRoot::new("unknown");
    let s = Settings { location_mode: LocationMode::Manual, location_name: "Atlantis".into(), ..Settings::default() };
    let mut shell = shell(&root, s.clone(), WifiState::Connected);
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.tab_titles()[shell.selected()], "Settings");
    // Dark pixels in the message strip under the Settings header.
    let strip = |shell: &mut Shell| {
        shell.render();
        let (y0, f) = ((CONTENT.y + 52) as u32, &shell.canvas.frame);
        (y0 + 4..y0 + 32).flat_map(|y| (22..400u32).map(move |x| (x, y))).filter(|&(x, y)| f.get(x, y) < 128).count()
    };
    let before = strip(&mut shell);
    let mut task = start(&root, &mut shell, root.wget(NOT_FOUND_BODY, "0", false));
    assert!(drain(&mut task, &mut shell));
    assert_eq!(root.calls(), [geocode_url("Atlantis")]);
    assert_eq!(shell.settings(), &s, "nothing changes");
    assert!(strip(&mut shell) > before + 50, "Location not found is shown");
    shell.status.wifi = WifiState::On;
    drain(&mut task, &mut shell);
    shell.status.wifi = WifiState::Connected;
    drain(&mut task, &mut shell);
    assert_eq!(root.calls().len(), 1, "not tried again");
}

#[test]
fn a_change_while_busy_waits_for_the_request_in_flight() {
    let root = TempRoot::new("busy");
    let mut shell = shell(&root, Settings::default(), WifiState::Connected);
    let mut task = start(&root, &mut shell, root.wget(GEOCODE, "0.2", false));
    task.tick(&mut shell);
    assert!(task.busy());
    // The owner types a city while ip-api is being asked: its answer must not undo it.
    let typed = Settings { location_mode: LocationMode::Manual, location_name: "Torino".into(), ..Settings::default() };
    shell.set_settings(typed).unwrap();
    for _ in 0..5 {
        task.tick(&mut shell);
    }
    assert!(task.busy(), "the change waits");
    // Exactly one more request follows (two would look up the city twice).
    drain(&mut task, &mut shell);
    assert_eq!(
        root.calls(),
        [IP_API_URL.to_string(), forecast_url(45.0705, 7.68682), geocode_url("Torino"), forecast_url(45.07049, 7.68682)]
    );
    let s = shell.settings();
    assert_eq!((s.location_mode, s.location_name.as_str(), s.weather_lat), (LocationMode::Manual, "Torino", Some(45.07049)));
}

#[test]
fn the_weather_is_drawn_in_the_top_bar_and_on_today() {
    let root = TempRoot::new("draw");
    let mut shell = shell(&root, Settings { user_name: "Alex".into(), ..Settings::default() }, WifiState::Connected);
    // Dark pixels in rows `ys` from x = `x0` on.
    let ink = |shell: &mut Shell, ys: std::ops::Range<u32>, x0: u32| {
        shell.render();
        let f = &shell.canvas.frame;
        ys.flat_map(|y| (x0..600u32).map(move |x| (x, y))).filter(|&(x, y)| f.get(x, y) < 128).count()
    };
    // The weather slot is right of the title; the greeting line is under the date.
    let (bar, line) = (|s: &mut Shell| ink(s, 2..40, 200), |s: &mut Shell| ink(s, 168..198, 0));
    let (bar0, line0) = (bar(&mut shell), line(&mut shell));
    shell.weather = Some(Weather { temp_c: 12.0, code: 3, high_c: 14.0, low_c: 6.0, fetched_unix: unix_now(), place: "Torino".into(), located_unix: 0 });
    let (bar1, line1) = (bar(&mut shell), line(&mut shell));
    assert!(bar1 > bar0 + 20, "12° instead of the dash: {bar0} -> {bar1}");
    assert!(line1 > line0 + 300, "Cloudy 12° · H 14° L 6°: {line0} -> {line1}");
    let f = Settings { temp_unit: revive_core::TempUnit::F, ..shell.settings().clone() };
    shell.set_settings(f).unwrap();
    assert_ne!(line(&mut shell), line1, "°F numbers");
    // A very long name is cut; the weather still ends the line inside the margin.
    let long = Settings { user_name: "Alex ".repeat(30), ..shell.settings().clone() };
    shell.set_settings(long).unwrap();
    shell.render();
    for y in 160..200 {
        for x in 600 - 22..600 {
            assert_eq!(shell.canvas.frame.get(x, y), 255, "pixel {x},{y} past the margin");
        }
    }
}
