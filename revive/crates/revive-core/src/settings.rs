use std::fs;
use std::io;
use std::path::Path;

use toml_edit::{value, DocumentMut};

use crate::fsutil::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeLayoutKind {
    Today,
}

impl HomeLayoutKind {
    pub fn as_str(self) -> &'static str {
        match self {
            HomeLayoutKind::Today => "today",
        }
    }

    /// Unknown strings map to `Today`.
    pub fn parse(s: &str) -> Self {
        match s {
            "today" => HomeLayoutKind::Today,
            _ => HomeLayoutKind::Today,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub idle_sleep_mins: u32,
    pub wake_interval_mins: u32,
    pub sync_every_n_wakes: u32,
    pub min_battery_for_wake: u8,
    pub full_refresh_every: u32,
    pub long_press_ms: u32,
    pub text_darkness: u8,
    pub weather_lat: Option<f64>,
    pub weather_lon: Option<f64>,
    pub home_layout: HomeLayoutKind,
    pub clock_24h: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            idle_sleep_mins: 10,
            wake_interval_mins: 60,
            sync_every_n_wakes: 1,
            min_battery_for_wake: 15,
            full_refresh_every: 8,
            long_press_ms: 800,
            text_darkness: 8,
            weather_lat: None,
            weather_lon: None,
            home_layout: HomeLayoutKind::Today,
            clock_24h: true,
        }
    }
}

fn warn(msg: &str) {
    eprintln!("revive: settings: {msg}");
}

fn get_int(doc: &DocumentMut, key: &str, max: i64, default: i64) -> i64 {
    match doc.get(key) {
        None => default,
        Some(item) => match item.as_integer() {
            Some(v) if (0..=max).contains(&v) => v,
            Some(v) => {
                warn(&format!("{key} = {v} out of range 0..={max}, using default {default}"));
                default
            }
            None => {
                warn(&format!("{key} has wrong type, using default {default}"));
                default
            }
        },
    }
}

fn get_float(doc: &DocumentMut, key: &str) -> Option<f64> {
    let item = doc.get(key)?;
    if let Some(f) = item.as_float() {
        Some(f)
    } else if let Some(i) = item.as_integer() {
        Some(i as f64)
    } else {
        warn(&format!("{key} has wrong type, ignoring"));
        None
    }
}

pub fn load_settings(path: &Path) -> Settings {
    let d = Settings::default();
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                warn(&format!("cannot read {}: {e}; using defaults", path.display()));
            }
            return d;
        }
    };
    let doc = match text.parse::<DocumentMut>() {
        Ok(doc) => doc,
        Err(e) => {
            warn(&format!("cannot parse {}: {e}; using defaults", path.display()));
            return d;
        }
    };
    let home_layout = match doc.get("home_layout") {
        None => d.home_layout,
        Some(item) => match item.as_str() {
            Some(s) => HomeLayoutKind::parse(s),
            None => {
                warn("home_layout has wrong type, using default");
                d.home_layout
            }
        },
    };
    let clock_24h = match doc.get("clock_24h") {
        None => d.clock_24h,
        Some(item) => item.as_bool().unwrap_or_else(|| {
            warn("clock_24h has wrong type, using default");
            d.clock_24h
        }),
    };
    Settings {
        idle_sleep_mins: get_int(&doc, "idle_sleep_mins", u32::MAX as i64, d.idle_sleep_mins as i64) as u32,
        wake_interval_mins: get_int(&doc, "wake_interval_mins", u32::MAX as i64, d.wake_interval_mins as i64) as u32,
        sync_every_n_wakes: get_int(&doc, "sync_every_n_wakes", u32::MAX as i64, d.sync_every_n_wakes as i64) as u32,
        min_battery_for_wake: get_int(&doc, "min_battery_for_wake", u8::MAX as i64, d.min_battery_for_wake as i64) as u8,
        full_refresh_every: get_int(&doc, "full_refresh_every", u32::MAX as i64, d.full_refresh_every as i64) as u32,
        long_press_ms: get_int(&doc, "long_press_ms", u32::MAX as i64, d.long_press_ms as i64) as u32,
        text_darkness: get_int(&doc, "text_darkness", 10, d.text_darkness as i64) as u8,
        weather_lat: get_float(&doc, "weather_lat"),
        weather_lon: get_float(&doc, "weather_lon"),
        home_layout,
        clock_24h,
    }
}

fn set_opt_float(doc: &mut DocumentMut, key: &str, v: Option<f64>) {
    match v {
        Some(f) => doc[key] = value(f),
        None => {
            doc.remove(key);
        }
    }
}

/// Write all settings, preserving unknown keys and comments of an existing file.
/// An existing file that fails to parse is replaced starting from an empty document.
pub fn save_settings(path: &Path, s: &Settings) -> io::Result<()> {
    let mut doc = match fs::read_to_string(path) {
        Ok(t) => t.parse::<DocumentMut>().unwrap_or_else(|e| {
            warn(&format!("existing {} unparsable ({e}); rewriting", path.display()));
            DocumentMut::new()
        }),
        Err(_) => DocumentMut::new(),
    };
    doc["idle_sleep_mins"] = value(s.idle_sleep_mins as i64);
    doc["wake_interval_mins"] = value(s.wake_interval_mins as i64);
    doc["sync_every_n_wakes"] = value(s.sync_every_n_wakes as i64);
    doc["min_battery_for_wake"] = value(s.min_battery_for_wake as i64);
    doc["full_refresh_every"] = value(s.full_refresh_every as i64);
    doc["long_press_ms"] = value(s.long_press_ms as i64);
    doc["text_darkness"] = value(s.text_darkness as i64);
    set_opt_float(&mut doc, "weather_lat", s.weather_lat);
    set_opt_float(&mut doc, "weather_lon", s.weather_lon);
    doc["home_layout"] = value(s.home_layout.as_str());
    doc["clock_24h"] = value(s.clock_24h);
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    write_atomic(path, doc.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);

    fn tmpdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "revive-set-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn load_from_str(text: &str) -> Settings {
        let d = tmpdir();
        let f = d.join("settings.toml");
        fs::write(&f, text).unwrap();
        let s = load_settings(&f);
        fs::remove_dir_all(&d).ok();
        s
    }

    #[test]
    fn defaults_when_missing() {
        let s = load_settings(Path::new("/nonexistent/settings.toml"));
        assert_eq!(s.full_refresh_every, 8);
        assert_eq!(s.long_press_ms, 800);
        assert!(s.clock_24h);
        assert_eq!(
            (s.idle_sleep_mins, s.wake_interval_mins, s.sync_every_n_wakes, s.min_battery_for_wake, s.text_darkness),
            (10, 60, 1, 15, 8)
        );
    }

    #[test]
    fn reads_v1_keys() {
        let s = load_from_str("full_refresh_every = 5\nweather_lat = 45.07\n");
        assert_eq!(s.full_refresh_every, 5);
        assert_eq!(s.weather_lat, Some(45.07));
    }

    #[test]
    fn integer_lat_accepted() {
        let s = load_from_str("weather_lat = 45\n");
        assert_eq!(s.weather_lat, Some(45.0));
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let s = load_from_str("full_refresh_every = \"abc\"\n[[[ garbage");
        assert_eq!(s.full_refresh_every, 8);
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn wrong_type_only_affects_that_key() {
        let s = load_from_str("long_press_ms = \"x\"\ntext_darkness = 3\n");
        assert_eq!((s.long_press_ms, s.text_darkness), (800, 3));
    }

    #[test]
    fn out_of_range_falls_back() {
        let s = load_from_str("text_darkness = 11\nfull_refresh_every = -1\nmin_battery_for_wake = 300\nidle_sleep_mins = 4\n");
        assert_eq!((s.text_darkness, s.full_refresh_every, s.min_battery_for_wake), (8, 8, 15));
        assert_eq!(s.idle_sleep_mins, 4);
    }

    #[test]
    fn unknown_layout_is_today() {
        let s = load_from_str("home_layout = \"weird\"\nclock_24h = false\n");
        assert_eq!(s.home_layout, HomeLayoutKind::Today);
        assert!(!s.clock_24h);
    }

    #[test]
    fn save_keeps_unknown_keys() {
        let d = tmpdir();
        let f = d.join("settings.toml");
        fs::write(&f, "# note\nfoo = 1\n").unwrap();
        save_settings(&f, &Settings::default()).unwrap();
        let text = fs::read_to_string(&f).unwrap();
        assert!(text.contains("foo = 1"));
        assert!(text.contains("# note"));
        assert_eq!(load_settings(&f), Settings::default());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn save_roundtrip_and_none_removes_keys() {
        let d = tmpdir();
        let f = d.join("sub").join("settings.toml");
        let mut s = Settings::default();
        s.weather_lat = Some(45.07);
        s.weather_lon = Some(7.68);
        s.clock_24h = false;
        save_settings(&f, &s).unwrap();
        assert_eq!(load_settings(&f), s);
        s.weather_lat = None;
        s.weather_lon = None;
        save_settings(&f, &s).unwrap();
        let text = fs::read_to_string(&f).unwrap();
        assert!(!text.contains("weather_lat"));
        assert_eq!(load_settings(&f), s);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn save_over_corrupt_file_succeeds() {
        let d = tmpdir();
        let f = d.join("settings.toml");
        fs::write(&f, "[[[ garbage").unwrap();
        save_settings(&f, &Settings::default()).unwrap();
        assert_eq!(load_settings(&f), Settings::default());
        fs::remove_dir_all(&d).ok();
    }
}
