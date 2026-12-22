//! The weather in the background.
//!
//! One worker thread does the network work (`get`: BusyBox wget on the Kindle) and answers
//! over a channel. `WeatherTask::tick`, on the main thread every poll tick, applies the
//! answers (a place through `Shell::set_settings`, the only settings writer; the weather
//! into the shell and its cache file) and asks for the next refresh, never more than one
//! at a time. The worker never touches the settings or the screen.
//!
//! A refresh is asked for only while Wi-Fi is connected: when the weather is 30 min old (or
//! missing) and the last try was 30 min ago, at once when Wi-Fi connects, after a wake
//! (`woke`) or when the location settings change. Times are wall-clock seconds: the
//! monotonic clock stops while the Kindle sleeps. Automatic location asks ip-api at most
//! once a day; a typed city whose coordinates are unknown (Settings clears them when it
//! changes) is looked up once, and a city that is not found is marked in Settings and not
//! tried again until it changes or home restarts. Answers for location settings the owner
//! has changed since are dropped.
use ink_ui::tr;
use k4_platform::WifiState;
use revive_core::weather::{forecast_url, geocode_url, load_weather, parse_forecast, parse_geocode, parse_ip_api, save_weather, Place, Weather, IP_API_URL};
use revive_core::zones::tz_string;
use revive_core::{LocationMode, Settings};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use crate::shell::Shell;
use revive_cal::now_unix;

/// Weather this old (in seconds) is fetched again; a failed try waits this long too.
pub const REFRESH_S: i64 = 30 * 60;
/// Told in Settings when a typed city is not found.
pub const NOT_FOUND: &str = "Location not found";
const LOCATE_EVERY: i64 = 24 * 3600;

struct Request {
    mode: LocationMode,
    name: String,
    coords: Option<(f64, f64)>,
    /// Find the place first: ip-api (`Auto`) or the geocoder for `name` (`Manual`).
    locate: bool,
}

enum Reply {
    /// The place found for a request with this mode and name.
    Located { mode: LocationMode, name: String, place: Place },
    NotFound(String),
    /// The forecast for a request with this mode and name.
    Weather { mode: LocationMode, name: String, weather: Weather },
    Done,
}

pub struct WeatherTask {
    to_worker: Sender<Request>,
    from_worker: Receiver<Reply>,
    busy: bool,
    /// Wall-clock time of the last request.
    last_try_unix: Option<i64>,
    cache: PathBuf,
    located_unix: i64,
    not_found: Option<String>,
    /// The location settings last seen, to notice the owner changing them.
    seen: (LocationMode, String),
    wifi: WifiState,
}

impl WeatherTask {
    /// Shows the cached weather at once and starts the worker; `get` fetches a URL.
    pub fn start(cache: PathBuf, shell: &mut Shell, get: impl Fn(&str) -> io::Result<String> + Send + 'static) -> Self {
        shell.weather = load_weather(&cache);
        let (to_worker, requests) = channel::<Request>();
        let (replies, from_worker) = channel();
        let worker = std::thread::Builder::new().name("weather".into()).spawn(move || {
            for req in requests {
                work(&req, &get, &replies);
                if replies.send(Reply::Done).is_err() {
                    break;
                }
            }
        });
        // Without a worker every request fails to send and nothing is ever fetched.
        if let Err(e) = worker {
            eprintln!("home: weather: cannot start the worker: {e}");
        }
        let s = shell.settings();
        WeatherTask {
            to_worker,
            from_worker,
            busy: false,
            last_try_unix: None,
            cache,
            located_unix: shell.weather.as_ref().map_or(0, |w| w.located_unix),
            not_found: None,
            seen: (s.location_mode, s.location_name.clone()),
            wifi: shell.status.wifi,
        }
    }

    /// A request is in flight.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// The Kindle woke up: the next tick may fetch at once.
    pub fn woke(&mut self) {
        self.last_try_unix = None;
    }

    /// Applies the worker's answers and asks for a refresh when one is due. True if the
    /// screen changed.
    pub fn tick(&mut self, shell: &mut Shell) -> bool {
        self.tick_at(shell, now_unix())
    }

    /// `tick` with the wall clock reading `now` (unix seconds).
    pub fn tick_at(&mut self, shell: &mut Shell, now: i64) -> bool {
        let mut redraw = false;
        while let Ok(reply) = self.from_worker.try_recv() {
            redraw |= self.apply(reply, shell);
        }
        let s = shell.settings();
        if (s.location_mode, &s.location_name) != (self.seen.0, &self.seen.1) {
            if s.location_mode == LocationMode::Auto && self.seen.0 != LocationMode::Auto {
                self.located_unix = 0;
            }
            self.seen = (s.location_mode, s.location_name.clone());
            self.last_try_unix = None;
            if self.not_found.take().is_some() {
                shell.set_location_not_found(None);
            }
        }
        let wifi = shell.status.wifi;
        if wifi == WifiState::Connected && self.wifi != WifiState::Connected {
            self.last_try_unix = None;
        }
        self.wifi = wifi;
        // A clock that went back counts as due.
        let fresh = |then: i64| (0..REFRESH_S).contains(&now.saturating_sub(then));
        if self.busy || wifi != WifiState::Connected || self.last_try_unix.is_some_and(fresh) {
            return redraw;
        }
        let s = shell.settings();
        let coords = s.weather_lat.zip(s.weather_lon);
        let locate = self.needs_place(s, coords, now);
        let due = shell.weather.as_ref().is_none_or(|w| !fresh(w.fetched_unix));
        if locate || (due && coords.is_some()) {
            let req = Request { mode: s.location_mode, name: s.location_name.trim().to_string(), coords, locate };
            self.busy = self.to_worker.send(req).is_ok();
            self.last_try_unix = Some(now);
        }
        redraw
    }

    fn needs_place(&self, s: &Settings, coords: Option<(f64, f64)>, now: i64) -> bool {
        match s.location_mode {
            LocationMode::Auto => coords.is_none() || !(0..LOCATE_EVERY).contains(&now.saturating_sub(self.located_unix)),
            LocationMode::Manual => {
                let name = s.location_name.trim();
                coords.is_none() && !name.is_empty() && self.not_found.as_deref() != Some(name)
            }
        }
    }

    fn apply(&mut self, reply: Reply, shell: &mut Shell) -> bool {
        // Answers for location settings the owner has changed since are dropped.
        let current = |shell: &Shell, mode: LocationMode, name: &str| {
            let s = shell.settings();
            s.location_mode == mode && (mode == LocationMode::Auto || s.location_name.trim() == name)
        };
        match reply {
            Reply::Located { mode, name, place } if current(shell, mode, &name) => {
                let mut s = shell.settings().clone();
                if mode == LocationMode::Auto {
                    s.location_name = place.name;
                    self.located_unix = now_unix();
                }
                s.weather_lat = Some(place.lat);
                s.weather_lon = Some(place.lon);
                self.seen = (s.location_mode, s.location_name.clone());
                if let Err(e) = shell.set_settings(s) {
                    eprintln!("home: weather: cannot save the place: {e}");
                }
                true
            }
            Reply::NotFound(name) if current(shell, LocationMode::Manual, &name) => {
                eprintln!("home: weather: {NOT_FOUND}: {name}");
                shell.set_location_not_found(Some(&name));
                self.not_found = Some(name);
                shell.tell_shown("settings", tr(NOT_FOUND));
                true
            }
            Reply::Weather { mode, name, weather: mut w } if current(shell, mode, &name) => {
                w.located_unix = self.located_unix;
                if let Err(e) = save_weather(&self.cache, &w) {
                    eprintln!("home: weather: cannot write {}: {e}", self.cache.display());
                }
                // Nobody chose a time zone yet: the one of the place.
                if shell.settings().time_zone.is_empty() && tz_string(&w.zone).is_some() {
                    let s = Settings { time_zone: w.zone.clone(), ..shell.settings().clone() };
                    if let Err(e) = shell.set_settings(s) {
                        eprintln!("home: weather: cannot save the time zone: {e}");
                    }
                }
                shell.weather = Some(w);
                true
            }
            Reply::Done => {
                self.busy = false;
                false
            }
            Reply::Located { .. } | Reply::NotFound(_) | Reply::Weather { .. } => false,
        }
    }
}

/// One request on the worker thread: the place if asked, then the forecast. Failures are
/// logged; whatever was found is sent.
fn work(req: &Request, get: &dyn Fn(&str) -> io::Result<String>, tx: &Sender<Reply>) {
    let (mut coords, mut place_name) = (req.coords, req.name.clone());
    if req.locate {
        let found = match req.mode {
            LocationMode::Auto => get(IP_API_URL).and_then(|b| parse_ip_api(&b)).map(Some),
            LocationMode::Manual => get(&geocode_url(&req.name)).and_then(|b| parse_geocode(&b)),
        };
        match found {
            Ok(Some(place)) => {
                coords = Some((place.lat, place.lon));
                if req.mode == LocationMode::Auto {
                    place_name = place.name.clone();
                }
                let _ = tx.send(Reply::Located { mode: req.mode, name: req.name.clone(), place });
            }
            Ok(None) => {
                let _ = tx.send(Reply::NotFound(req.name.clone()));
            }
            Err(e) => eprintln!("home: weather: cannot find the place: {e}"),
        }
    }
    let Some((lat, lon)) = coords else { return };
    match get(&forecast_url(lat, lon)).and_then(|b| parse_forecast(&b, now_unix(), &place_name)) {
        Ok(weather) => {
            let _ = tx.send(Reply::Weather { mode: req.mode, name: req.name.clone(), weather });
        }
        Err(e) => eprintln!("home: weather: cannot fetch the forecast: {e}"),
    }
}
