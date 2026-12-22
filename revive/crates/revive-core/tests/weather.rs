use ink_ui::Icon;
use revive_core::weather::{
    degrees, describe, forecast_url, geocode_url, load_weather, parse_forecast, parse_geocode, parse_ip_api, save_weather, Day, Place, Weather,
    IP_API_URL,
};
use revive_core::{LocalTime, TempUnit};
use std::fs;
use std::path::PathBuf;

/// Real answers captured on 2026-12-19 and 2026-12-22.
const IPAPI: &str = include_str!("fixtures/ipapi.json");
const OPENMETEO: &str = include_str!("fixtures/openmeteo.json");
const GEOCODE: &str = include_str!("fixtures/geocode.json");

const HOUR: i64 = 3600;

fn cloudy() -> Weather {
    let day = |date: &str, code, high_c, low_c| Day { date: date.into(), code, high_c, low_c };
    Weather {
        temp_c: 12.0,
        code: 3,
        days: vec![day("2026-12-22", 3, 14.0, 6.0), day("2026-12-23", 61, 13.0, 7.0)],
        daylight: Some((485, 1010)),
        fetched_unix: 1_000_000,
        place: "Torino".into(),
        ..Weather::default()
    }
}

/// `hour` o'clock on 22 December 2026, or `day`.
fn at(day: u32, hour: u32) -> LocalTime {
    LocalTime { year: 2026, month: 12, day, weekday: 0, hour, minute: 0 }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("revive-weather-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

#[test]
fn parses_the_real_answers() {
    assert_eq!(parse_ip_api(IPAPI).unwrap(), Place { name: "Torino".into(), lat: 45.0705, lon: 7.68682 });
    assert_eq!(parse_geocode(GEOCODE).unwrap(), Some(Place { name: "Torino".into(), lat: 45.07049, lon: 7.68682 }));
    let w = parse_forecast(OPENMETEO, 42, "Torino").unwrap();
    assert_eq!((w.temp_c, w.code, w.fetched_unix, w.place.as_str(), w.located_unix), (7.2, 3, 42, "Torino", 0));
    assert_eq!(w.days.len(), 3);
    assert_eq!(w.days[1], Day { date: "2026-12-23".into(), code: 45, high_c: 8.3, low_c: -0.1 });
    assert_eq!(w.daylight, Some((8 * 60 + 5, 16 * 60 + 50)));
}

#[test]
fn garbage_and_failures_are_errors() {
    for body in ["", "garbage", "{", "[]", "{}", "<html>502</html>"] {
        assert!(parse_ip_api(body).is_err(), "ip-api {body:?}");
        assert!(parse_forecast(body, 0, "").is_err(), "forecast {body:?}");
    }
    for body in ["", "garbage", "{", "{\"results\":[{\"name\":\"x\"}]}", "{\"results\":{}}"] {
        assert!(parse_geocode(body).is_err(), "geocode {body:?}");
    }
    assert!(parse_ip_api(r#"{"status":"fail","message":"private range","lat":0,"lon":0}"#).is_err());
    assert!(parse_forecast(r#"{"current":{"temperature_2m":1.0,"weather_code":3},"daily":{"time":[],"weather_code":[],"temperature_2m_max":[],"temperature_2m_min":[]}}"#, 0, "").is_err());
    assert!(parse_forecast(r#"{"current":{"temperature_2m":null,"weather_code":3},"daily":{"time":["2026-12-22"],"weather_code":[1],"temperature_2m_max":[1],"temperature_2m_min":[1]}}"#, 0, "").is_err());
}

#[test]
fn an_unknown_city_is_not_an_error() {
    assert_eq!(parse_geocode(r#"{"generationtime_ms":0.1}"#).unwrap(), None);
    assert_eq!(parse_geocode(r#"{"results":[]}"#).unwrap(), None);
}

#[test]
fn urls() {
    assert_eq!(IP_API_URL, "http://ip-api.com/json/?fields=status,city,lat,lon");
    assert_eq!(
        forecast_url(45.0705, 7.68682),
        "http://api.open-meteo.com/v1/forecast?latitude=45.1&longitude=7.7&current=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=3"
    );
    assert_eq!(geocode_url("Torino"), "http://geocoding-api.open-meteo.com/v1/search?name=Torino&count=1");
    // Typed cities are percent-encoded: spaces, accents, and nothing that ends the query.
    assert_eq!(geocode_url("São Paulo&x=1"), "http://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo%26x%3D1&count=1");
}

#[test]
fn weather_words_and_icons() {
    let cases = [
        (0, "Clear", Icon::Sun),
        (1, "Clear", Icon::Sun),
        (2, "Partly cloudy", Icon::Cloud),
        (3, "Cloudy", Icon::Cloud),
        (45, "Fog", Icon::Fog),
        (48, "Fog", Icon::Fog),
        (53, "Drizzle", Icon::Rain),
        (57, "Drizzle", Icon::Rain),
        (63, "Rain", Icon::Rain),
        (67, "Rain", Icon::Rain),
        (73, "Snow", Icon::Snow),
        (86, "Snow", Icon::Snow),
        (81, "Showers", Icon::Rain),
        (95, "Thunder", Icon::Thunder),
        (99, "Thunder", Icon::Thunder),
    ];
    for (code, word, icon) in cases {
        assert_eq!(describe(code), (word, icon), "code {code}");
    }
}

#[test]
fn unit_conversion_never_shows_decimals() {
    assert_eq!(degrees(12.4, TempUnit::C), "12°");
    assert_eq!(degrees(10.6, TempUnit::C), "11°");
    assert_eq!(degrees(-0.4, TempUnit::C), "0°");
    assert_eq!(degrees(-5.5, TempUnit::C), "-6°");
    assert_eq!(degrees(12.4, TempUnit::F), "54°");
    assert_eq!(degrees(0.0, TempUnit::F), "32°");
    assert_eq!(degrees(-40.0, TempUnit::F), "-40°");
}

#[test]
fn the_line_shows_the_age_of_a_stale_cache() {
    let w = cloudy();
    let line = |w: &Weather, unit, now| w.line(unit, now, &at(22, 12));
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix + 60), "Cloudy · H 14° L 6°");
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix + 3 * HOUR), "Cloudy · H 14° L 6°");
    // Stale: the age instead of today's range.
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix + 3 * HOUR + 1), "Cloudy · 3 h ago");
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix + 4 * HOUR + 59 * 60), "Cloudy · 4 h ago");
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix + 50 * HOUR), "Cloudy · 2 d ago");
    assert_eq!(line(&w, TempUnit::F, w.fetched_unix), "Cloudy · H 57° L 43°");
    // A clock that went back is not an age; extreme stamps do not overflow.
    assert_eq!(line(&w, TempUnit::C, w.fetched_unix - 10 * HOUR), "Cloudy · H 14° L 6°");
    assert_eq!(line(&Weather { fetched_unix: i64::MIN, ..cloudy() }, TempUnit::C, i64::MAX), "Cloudy · 106751991167300 d ago");
    assert_eq!(line(&Weather { fetched_unix: i64::MAX, ..cloudy() }, TempUnit::C, i64::MIN), "Cloudy · H 14° L 6°");
}

#[test]
fn today_and_tomorrow_follow_the_calendar_not_the_fetch() {
    let w = cloudy();
    assert_eq!(w.tomorrow(TempUnit::C, &at(22, 23)).as_deref(), Some("Tomorrow: Rain · H 13° L 7°"));
    // Past midnight, yesterday's tomorrow is today; nothing is known after it.
    assert_eq!(w.line(TempUnit::C, w.fetched_unix, &at(23, 1)), "Cloudy · H 13° L 7°");
    assert_eq!(w.tomorrow(TempUnit::C, &at(23, 1)), None);
    assert_eq!(w.line(TempUnit::C, w.fetched_unix, &at(25, 1)), "Cloudy");
}

#[test]
fn the_moon_is_out_at_night() {
    let clear = Weather { code: 0, ..cloudy() };
    assert_eq!([7, 9, 16, 17].map(|h| clear.icon(&at(22, h))), [Icon::Moon, Icon::Sun, Icon::Sun, Icon::Moon]);
    assert_eq!(cloudy().icon(&at(22, 23)), Icon::Cloud);
}

#[test]
fn cache_roundtrip_and_bad_files() {
    let d = tmp("cache");
    let f = d.join("data").join("weather.json");
    assert_eq!(load_weather(&f), None);
    let w = Weather { located_unix: 7, ..cloudy() };
    save_weather(&f, &w).unwrap();
    assert_eq!(load_weather(&f), Some(w));
    assert!(fs::read_dir(f.parent().unwrap()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    for bad in ["", "garbage", "{\"temp_c\":\"warm\"}"] {
        fs::write(&f, bad).unwrap();
        assert_eq!(load_weather(&f), None, "{bad:?}");
    }
    // Caches written by older versions still load.
    fs::write(&f, r#"{"temp_c":1.0,"code":0,"high_c":2.0,"low_c":0.0,"fetched_unix":5,"place":"X"}"#).unwrap();
    assert_eq!(load_weather(&f).map(|w| (w.fetched_unix, w.located_unix)), Some((5, 0)));
    fs::remove_dir_all(&d).ok();
}
