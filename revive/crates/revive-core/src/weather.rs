//! The weather: the place from ip-api (automatic) or the Open-Meteo geocoder (a typed city),
//! the forecast from Open-Meteo, all over plain HTTP (the Kindle's wget has no TLS); the
//! cache file; and how the weather is worded and drawn.
use crate::clock::LocalTime;
use crate::fsutil::write_atomic;
use crate::settings::TempUnit;
use ink_ui::{fill, tr, Icon};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

pub const IP_API_URL: &str = "http://ip-api.com/json/?fields=status,city,lat,lon";

const HOUR: i64 = 3600;

/// One day of the forecast (temperatures in °C).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// `2026-12-22`, at the place.
    pub date: String,
    pub code: u32,
    pub high_c: f64,
    pub low_c: f64,
}

/// The weather now and for the next days, as fetched (temperatures in °C).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub temp_c: f64,
    /// WMO weather code.
    pub code: u32,
    #[serde(default)]
    pub days: Vec<Day>,
    /// Sunrise and sunset in minutes after midnight.
    #[serde(default)]
    pub daylight: Option<(u32, u32)>,
    pub fetched_unix: i64,
    pub place: String,
    /// The place's time zone: `Europe/Rome`.
    #[serde(default)]
    pub zone: String,
    /// When ip-api last found the place (automatic location); 0 if never.
    #[serde(default)]
    pub located_unix: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// The place goes out with one decimal (about 10 km): enough for the weather, and it does
/// not say where the owner lives.
pub fn forecast_url(lat: f64, lon: f64) -> String {
    format!(
        "http://api.open-meteo.com/v1/forecast?latitude={lat:.1}&longitude={lon:.1}&current=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=3"
    )
}

/// The geocoder's URL for a typed city, percent-encoded.
pub fn geocode_url(city: &str) -> String {
    let name: String = city
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("http://geocoding-api.open-meteo.com/v1/search?name={name}&count=1")
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// ip-api's answer: `{"status":"success","city":…,"lat":…,"lon":…}`.
pub fn parse_ip_api(body: &str) -> io::Result<Place> {
    #[derive(Deserialize)]
    struct IpApi {
        status: String,
        #[serde(default)]
        city: String,
        lat: f64,
        lon: f64,
    }
    let a: IpApi = serde_json::from_str(body)?;
    if a.status != "success" {
        return Err(bad(&format!("ip-api: {}", a.status)));
    }
    Ok(Place { name: a.city, lat: a.lat, lon: a.lon })
}

/// The geocoder's first hit; `None` when it knows no such place.
pub fn parse_geocode(body: &str) -> io::Result<Option<Place>> {
    #[derive(Deserialize)]
    struct Hit {
        name: String,
        latitude: f64,
        longitude: f64,
    }
    #[derive(Deserialize)]
    struct Geo {
        #[serde(default)]
        results: Vec<Hit>,
    }
    let g: Geo = serde_json::from_str(body)?;
    Ok(g.results.into_iter().next().map(|h| Place { name: h.name, lat: h.latitude, lon: h.longitude }))
}

/// Open-Meteo's forecast (see `forecast_url`), stamped `fetched_unix` and named `place`.
pub fn parse_forecast(body: &str, fetched_unix: i64, place: &str) -> io::Result<Weather> {
    #[derive(Deserialize)]
    struct Current {
        temperature_2m: f64,
        weather_code: u32,
    }
    #[derive(Deserialize)]
    struct Daily {
        time: Vec<String>,
        weather_code: Vec<u32>,
        temperature_2m_max: Vec<f64>,
        temperature_2m_min: Vec<f64>,
        #[serde(default)]
        sunrise: Vec<String>,
        #[serde(default)]
        sunset: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Forecast {
        #[serde(default)]
        timezone: String,
        current: Current,
        daily: Daily,
    }
    let f: Forecast = serde_json::from_str(body)?;
    let d = f.daily;
    let ranges = d.temperature_2m_max.into_iter().zip(d.temperature_2m_min);
    let days: Vec<Day> =
        d.time.into_iter().zip(d.weather_code).zip(ranges).map(|((date, code), (high_c, low_c))| Day { date, code, high_c, low_c }).collect();
    if days.is_empty() {
        return Err(bad("forecast: no days"));
    }
    // None near the poles, where the sun does not rise or set.
    let daylight = d.sunrise.first().and_then(|t| minute_of(t)).zip(d.sunset.first().and_then(|t| minute_of(t)));
    Ok(Weather { temp_c: f.current.temperature_2m, code: f.current.weather_code, days, daylight, fetched_unix, place: place.into(), zone: f.timezone, located_unix: 0 })
}

/// The minute after midnight of `2026-12-22T08:05`.
fn minute_of(stamp: &str) -> Option<u32> {
    let (h, m) = stamp.split_once('T')?.1.split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
}

/// The English word and icon for a WMO weather code.
pub fn describe(code: u32) -> (&'static str, Icon) {
    match code {
        0 | 1 => ("Clear", Icon::Sun),
        2 => ("Partly cloudy", Icon::Cloud),
        45 | 48 => ("Fog", Icon::Fog),
        51..=57 => ("Drizzle", Icon::Rain),
        61..=67 => ("Rain", Icon::Rain),
        71..=77 | 85 | 86 => ("Snow", Icon::Snow),
        80..=82 => ("Showers", Icon::Rain),
        95..=99 => ("Thunder", Icon::Thunder),
        _ => ("Cloudy", Icon::Cloud),
    }
}

/// `12°`, in the chosen unit, never with decimals.
pub fn degrees(temp_c: f64, unit: TempUnit) -> String {
    let t = if unit == TempUnit::F { temp_c * 9.0 / 5.0 + 32.0 } else { temp_c };
    format!("{}°", t.round() as i64)
}

impl Weather {
    /// The icon for now: a moon instead of the sun once it has set.
    pub fn icon(&self, now: &LocalTime) -> Icon {
        let (_, icon) = describe(self.code);
        let (rise, set) = self.daylight.unwrap_or((6 * 60, 20 * 60));
        let night = !(rise..set).contains(&(now.hour * 60 + now.minute));
        if icon == Icon::Sun && night { Icon::Moon } else { icon }
    }

    /// `Cloudy · H 14° L 6°`; past 3 h old the age replaces the range:
    /// `Cloudy · 4 h ago` (`2 d ago` from 48 h).
    pub fn line(&self, unit: TempUnit, now_unix: i64, now: &LocalTime) -> String {
        let word = tr(describe(self.code).0);
        let age = now_unix.saturating_sub(self.fetched_unix);
        if age >= 48 * HOUR {
            format!("{word} · {}", fill("{1} d ago", &[&(age / (24 * HOUR))]))
        } else if age > 3 * HOUR {
            format!("{word} · {}", fill("{1} h ago", &[&(age / HOUR)]))
        } else {
            match self.day(now) {
                Some(i) => format!("{word} · {}", range(&self.days[i], unit)),
                None => word.into(),
            }
        }
    }

    /// `Tomorrow: Rain · H 13° L 7°`, while the forecast reaches that far.
    pub fn tomorrow(&self, unit: TempUnit, now: &LocalTime) -> Option<String> {
        let day = self.days.get(self.day(now)? + 1)?;
        Some(fill("Tomorrow: {1}", &[&format!("{} · {}", tr(describe(day.code).0), range(day, unit))]))
    }

    /// Today's place in `days`.
    fn day(&self, now: &LocalTime) -> Option<usize> {
        let today = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
        self.days.iter().position(|d| d.date == today)
    }
}

fn range(day: &Day, unit: TempUnit) -> String {
    fill("H {1} L {2}", &[&degrees(day.high_c, unit), &degrees(day.low_c, unit)])
}

/// The cached weather; `None` if there is none or it cannot be read (logged).
pub fn load_weather(path: &Path) -> Option<Weather> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).map_err(|e| eprintln!("revive: weather: ignoring {}: {e}", path.display())).ok()
}

/// Writes the cache atomically, creating its folder.
pub fn save_weather(path: &Path, w: &Weather) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomic(path, &serde_json::to_vec(w)?)
}
