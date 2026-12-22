use std::fs;
use std::io;
use std::path::Path;

use ink_ui::{Family, Language};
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

/// Where the weather comes from: the internet's guess (`auto`) or a typed city (`manual`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationMode {
    Auto,
    Manual,
}

/// Temperature unit: `c` or `f`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempUnit {
    C,
    F,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub full_refresh_every: u32,
    pub long_press_ms: u32,
    pub text_darkness: u8,
    pub weather_lat: Option<f64>,
    pub weather_lon: Option<f64>,
    pub home_layout: HomeLayoutKind,
    pub clock_24h: bool,
    /// The tz database name of the clock's zone (see `zones`); empty: the system's own, until
    /// the weather's place says which one it is.
    pub time_zone: String,
    /// Shown in the greeting; empty means no name.
    pub user_name: String,
    pub location_mode: LocationMode,
    /// The typed city (manual) or the last one found (auto); empty if none.
    pub location_name: String,
    pub temp_unit: TempUnit,
    /// Wi-Fi is switched back on after a sleep; false once it was turned off in Settings.
    pub wifi_on_wake: bool,
    /// Books sorted by title (`books_sort = "title"`), else most recently read first
    /// (`"recent"`).
    pub books_by_title: bool,
    /// Books shown as a grid of covers (`books_view = "covers"`), else as a list (`"list"`).
    pub books_covers: bool,
    /// A computer with the owner's key can log in over Wi-Fi (SSH).
    pub remote_access: bool,
    pub language: Language,
    /// Revive's own screens; books have their font in KOReader.
    pub font: Family,
    /// Letters of blueprints (Markdown files), in dots.
    pub blueprint_text: u8,
    /// White lines on black (`blueprint_style = "blueprint"`), else black on white (`"paper"`).
    pub blueprint_night: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            full_refresh_every: 8,
            long_press_ms: 800,
            text_darkness: 10,
            weather_lat: None,
            weather_lon: None,
            home_layout: HomeLayoutKind::Today,
            clock_24h: true,
            time_zone: String::new(),
            user_name: String::new(),
            location_mode: LocationMode::Auto,
            location_name: String::new(),
            temp_unit: TempUnit::C,
            wifi_on_wake: true,
            books_by_title: false,
            books_covers: false,
            remote_access: false,
            language: Language::English,
            font: Family::Sans,
            blueprint_text: 22,
            blueprint_night: false,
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

/// The string at `key`; `None` if missing or not a string.
fn get_str(doc: &DocumentMut, key: &str) -> Option<String> {
    let item = doc.get(key)?;
    let s = item.as_str().map(str::to_string);
    if s.is_none() {
        warn(&format!("{key} has wrong type, using default"));
    }
    s
}

fn get_bool(doc: &DocumentMut, key: &str, default: bool) -> bool {
    match doc.get(key) {
        None => default,
        Some(item) => item.as_bool().unwrap_or_else(|| {
            warn(&format!("{key} has wrong type, using default"));
            default
        }),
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
    Settings {
        full_refresh_every: get_int(&doc, "full_refresh_every", u32::MAX as i64, d.full_refresh_every as i64) as u32,
        long_press_ms: get_int(&doc, "long_press_ms", u32::MAX as i64, d.long_press_ms as i64) as u32,
        text_darkness: get_int(&doc, "text_darkness", 10, d.text_darkness as i64) as u8,
        weather_lat: get_float(&doc, "weather_lat"),
        weather_lon: get_float(&doc, "weather_lon"),
        home_layout,
        clock_24h: get_bool(&doc, "clock_24h", d.clock_24h),
        time_zone: get_str(&doc, "time_zone").unwrap_or_default(),
        user_name: get_str(&doc, "user_name").unwrap_or_default(),
        // Unknown words mean the default.
        location_mode: match get_str(&doc, "location_mode").as_deref() {
            Some("manual") => LocationMode::Manual,
            _ => LocationMode::Auto,
        },
        location_name: get_str(&doc, "location_name").unwrap_or_default(),
        temp_unit: match get_str(&doc, "temp_unit").as_deref() {
            Some("f") => TempUnit::F,
            _ => TempUnit::C,
        },
        wifi_on_wake: get_bool(&doc, "wifi_on_wake", d.wifi_on_wake),
        books_by_title: get_str(&doc, "books_sort").as_deref() == Some("title"),
        blueprint_text: get_int(&doc, "blueprint_text", 40, d.blueprint_text as i64) as u8,
        blueprint_night: get_str(&doc, "blueprint_style").as_deref() == Some("blueprint"),
        books_covers: get_str(&doc, "books_view").as_deref() == Some("covers"),
        remote_access: get_bool(&doc, "remote_access", d.remote_access),
        language: get_str(&doc, "language").map_or(d.language, |code| Language::parse(&code)),
        font: get_str(&doc, "font").map_or(d.font, |name| Family::parse(&name)),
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
    doc["full_refresh_every"] = value(s.full_refresh_every as i64);
    doc["long_press_ms"] = value(s.long_press_ms as i64);
    doc["text_darkness"] = value(s.text_darkness as i64);
    set_opt_float(&mut doc, "weather_lat", s.weather_lat);
    set_opt_float(&mut doc, "weather_lon", s.weather_lon);
    doc["home_layout"] = value(s.home_layout.as_str());
    doc["clock_24h"] = value(s.clock_24h);
    doc["time_zone"] = value(s.time_zone.as_str());
    doc["user_name"] = value(s.user_name.as_str());
    doc["location_mode"] = value(if s.location_mode == LocationMode::Manual { "manual" } else { "auto" });
    doc["location_name"] = value(s.location_name.as_str());
    doc["temp_unit"] = value(if s.temp_unit == TempUnit::F { "f" } else { "c" });
    doc["wifi_on_wake"] = value(s.wifi_on_wake);
    doc["books_sort"] = value(if s.books_by_title { "title" } else { "recent" });
    doc["blueprint_text"] = value(s.blueprint_text as i64);
    doc["blueprint_style"] = value(if s.blueprint_night { "blueprint" } else { "paper" });
    doc["books_view"] = value(if s.books_covers { "covers" } else { "list" });
    doc["remote_access"] = value(s.remote_access);
    doc["language"] = value(s.language.code());
    doc["font"] = value(s.font.name());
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
        assert_eq!(s.text_darkness, 10);
        assert!(!s.remote_access, "nobody can log in until the owner switches it on");
    }

    #[test]
    fn reads_v1_keys() {
        let s = load_from_str("full_refresh_every = 5\nweather_lat = 45.07\n");
        assert_eq!(s.full_refresh_every, 5);
        assert_eq!(s.weather_lat, Some(45.07));
    }

    #[test]
    fn language_and_font_come_back() {
        let d = tmpdir();
        let f = d.join("settings.toml");
        save_settings(&f, &Settings { language: Language::Arabic, font: Family::Pixel, ..Settings::default() }).unwrap();
        let s = load_settings(&f);
        fs::remove_dir_all(&d).ok();
        assert_eq!((s.language, s.font), (Language::Arabic, Family::Pixel));
        assert_eq!(load_from_str("language = \"tlh\"\nfont = \"Papyrus\"\n"), Settings::default());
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
        let s = load_from_str("text_darkness = 11\nfull_refresh_every = -1\nlong_press_ms = 4\n");
        assert_eq!((s.text_darkness, s.full_refresh_every, s.long_press_ms), (10, 8, 4));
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
        let mut s = Settings { weather_lat: Some(45.07), weather_lon: Some(7.68), clock_24h: false, ..Settings::default() };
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
    fn new_keys_default() {
        let s = load_settings(Path::new("/nonexistent/settings.toml"));
        assert_eq!(s.user_name, "");
        assert_eq!(s.location_mode, LocationMode::Auto);
        assert_eq!(s.location_name, "");
        assert_eq!(s.temp_unit, TempUnit::C);
        assert!(s.wifi_on_wake);
        assert!(!s.books_by_title);
        assert!(!s.books_covers);
    }

    #[test]
    fn blueprint_look_is_kept() {
        let s = load_from_str("blueprint_text = 27\nblueprint_style = \"blueprint\"\n");
        assert_eq!((s.blueprint_text, s.blueprint_night), (27, true));
        assert_eq!(load_from_str("blueprint_text = 400\n").blueprint_text, 22);
        let d = std::env::temp_dir().join(format!("revive-blueprint-{}", std::process::id()));
        save_settings(&d.join("s.toml"), &s).unwrap();
        assert_eq!(load_settings(&d.join("s.toml")), s);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn books_view_reads_saves_and_falls_back() {
        assert!(load_from_str("books_view = \"covers\"\n").books_covers);
        assert!(!load_from_str("books_view = \"list\"\n").books_covers);
        assert!(!load_from_str("books_view = 1\n").books_covers);
        let d = tmpdir();
        let f = d.join("settings.toml");
        let s = Settings { books_covers: true, ..Settings::default() };
        save_settings(&f, &s).unwrap();
        assert!(fs::read_to_string(&f).unwrap().contains("books_view = \"covers\""));
        assert_eq!(load_settings(&f), s);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn books_sort_reads_saves_and_falls_back() {
        assert!(load_from_str("books_sort = \"title\"\n").books_by_title);
        assert!(!load_from_str("books_sort = \"recent\"\n").books_by_title);
        assert!(!load_from_str("books_sort = \"weird\"\n").books_by_title);
        assert!(!load_from_str("books_sort = 3\n").books_by_title);
        let d = tmpdir();
        let f = d.join("settings.toml");
        let s = Settings { books_by_title: true, ..Settings::default() };
        save_settings(&f, &s).unwrap();
        assert!(fs::read_to_string(&f).unwrap().contains("books_sort = \"title\""));
        assert_eq!(load_settings(&f), s);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn new_keys_read() {
        let s = load_from_str(
            "user_name = \"Alex\"\nlocation_mode = \"manual\"\nlocation_name = \"Torino\"\ntemp_unit = \"f\"\nwifi_on_wake = false\n",
        );
        assert_eq!((s.user_name.as_str(), s.location_name.as_str()), ("Alex", "Torino"));
        assert_eq!((s.location_mode, s.temp_unit, s.wifi_on_wake), (LocationMode::Manual, TempUnit::F, false));
    }

    #[test]
    fn new_keys_wrong_types_fall_back() {
        let s = load_from_str(
            "user_name = 5\nlocation_mode = \"weird\"\nlocation_name = [1]\ntemp_unit = true\nwifi_on_wake = \"yes\"\ntext_darkness = 4\n",
        );
        assert_eq!((s.user_name.as_str(), s.location_name.as_str()), ("", ""));
        assert_eq!((s.location_mode, s.temp_unit, s.wifi_on_wake), (LocationMode::Auto, TempUnit::C, true));
        assert_eq!(s.text_darkness, 4);
    }

    #[test]
    fn new_keys_roundtrip() {
        let d = tmpdir();
        let f = d.join("settings.toml");
        let s = Settings {
            user_name: "Alex \"M\" ß".into(),
            location_mode: LocationMode::Manual,
            location_name: "Torino".into(),
            temp_unit: TempUnit::F,
            wifi_on_wake: false,
            ..Settings::default()
        };
        save_settings(&f, &s).unwrap();
        let text = fs::read_to_string(&f).unwrap();
        assert!(text.contains("location_mode = \"manual\"") && text.contains("temp_unit = \"f\""), "{text}");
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
