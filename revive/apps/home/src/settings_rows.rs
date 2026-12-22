//! The Settings tab's rows: what each one is called, shows and hints at.
use ink_ui::{fill, tr, Language};
use k4_platform::DeviceStatus;
use revive_core::zones::{city, ZONES};
use revive_core::{AppManifest, LocationMode, Paths, Settings, TempUnit};
use std::path::Path;

/// The line under "Text darkness", drawn like all text at the chosen darkness.
pub const SAMPLE: &str = "The quick brown fox · 14:32";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Name,
    Language,
    Font,
    Location,
    /// The place found or typed, under Location.
    Place,
    Temperature,
    Wifi,
    Clock,
    Zone,
    Darkness,
    Sample,
    Refresh,
    Apps,
    Restart,
    TurnOff,
    Advanced,
    About,
    App(usize),
    /// A city of `ZONES`.
    City(usize),
    /// One of `Language::ALL`.
    Speak(usize),
    NoApps,
    /// A network of the Wi-Fi page.
    Net(usize),
    /// Shown while there is no network to list.
    NetNote,
    Remote,
    RemoteNote,
    Amazon,
    AmazonNote,
    Disable,
    DisableNote,
    Enable,
    EnableNote,
}

impl Row {
    pub(crate) fn selectable(self) -> bool {
        !matches!(self, Row::Place | Row::Sample | Row::NoApps | Row::NetNote | Row::RemoteNote | Row::AmazonNote | Row::DisableNote | Row::EnableNote)
    }

    /// The text at the left; the place line and plugin names come from `s` and `plugins`.
    pub(crate) fn label(self, s: &Settings, plugins: &[AppManifest]) -> String {
        let text = match self {
            Row::Name => "Your name",
            Row::Language => "Language",
            Row::Font => "Font",
            Row::Speak(i) => return Language::ALL[i].name().into(),
            Row::Location => "Location",
            Row::Place => return place(s),
            Row::Temperature => "Temperature",
            Row::Wifi => "Wi-Fi",
            Row::Clock => "Clock",
            Row::Zone => "Time zone",
            Row::Darkness => "Text darkness",
            Row::Sample => SAMPLE,
            Row::Refresh => "Full refresh every",
            Row::Apps => "Apps",
            Row::Restart => "Restart Kindle",
            Row::TurnOff => "Turn off",
            Row::Advanced => "Advanced",
            Row::About => "About",
            Row::App(i) => return plugins.get(i).map(|p| p.name.clone()).unwrap_or_default(),
            Row::City(i) => return city(ZONES[i].0),
            Row::NoApps => "No apps installed",
            // Named by the page itself.
            Row::Net(_) | Row::NetNote => return String::new(),
            Row::Remote => "Remote access",
            Row::RemoteNote => "Lets a computer with your key log in (SSH)",
            Row::Amazon => "Start the Amazon interface (until restart)",
            Row::AmazonNote => "Revive comes back at the next restart",
            Row::Disable => "Disable Revive",
            Row::DisableNote => "Every restart then starts the Amazon interface",
            Row::Enable => "Enable Revive",
            Row::EnableNote => "Every restart then starts Revive",
        };
        tr(text).to_string()
    }

    /// The value at the right (`‹ … ›` for choices); `wifi` is `None` when not known.
    pub(crate) fn value(self, s: &Settings, plugins: &[AppManifest], wifi: Option<bool>, status: &DeviceStatus, paths: &Paths) -> Option<String> {
        let choice = |v: &str| Some(format!("‹ {v} ›"));
        match self {
            Row::Name if s.user_name.trim().is_empty() => Some(tr("Not set").into()),
            Row::Name => Some(s.user_name.trim().to_string()),
            Row::Language => Some(format!("{} ›", s.language.name())),
            Row::Font => choice(s.font.name()),
            Row::Speak(i) if Language::ALL[i] == s.language => Some(tr("Chosen").into()),
            Row::Location => choice(if s.location_mode == LocationMode::Manual { tr("Manual") } else { tr("Automatic") }),
            Row::Temperature => choice(if s.temp_unit == TempUnit::F { "°F" } else { "°C" }),
            Row::Wifi => match wifi {
                Some(on) => choice(if on { tr("On") } else { tr("Off") }),
                None => Some(tr("Unknown").into()),
            },
            Row::Clock => choice(if s.clock_24h { tr("24-hour") } else { tr("12-hour") }),
            Row::Zone if s.time_zone.is_empty() => Some(format!("{} ›", tr("Not set"))),
            Row::Zone => Some(format!("{} ›", city(&s.time_zone))),
            Row::City(i) if ZONES[i].0 == s.time_zone => Some(tr("Chosen").into()),
            Row::Darkness => choice(&s.text_darkness.to_string()),
            Row::Refresh => choice(&fill("{1} updates", &[&s.full_refresh_every])),
            Row::Apps => Some(format!("{} ›", plugins.len())),
            Row::Advanced => Some("›".into()),
            Row::Remote => Some(if s.remote_access { tr("On") } else { tr("Off") }.into()),
            Row::About => Some(format!("Revive {VERSION} · {} % · {}", status.battery_pct, free_space(paths))),
            _ => None,
        }
    }

    /// The header hint while the cursor is on the row.
    pub(crate) fn hint(self) -> &'static str {
        let hint = match self {
            Row::Name => "Select: edit",
            Row::Location => "Left/Right: mode · Select: city",
            Row::Wifi => "Left/Right: on, off · Select: networks",
            Row::Net(_) => "Select: connect",
            Row::Font | Row::Temperature | Row::Clock | Row::Darkness | Row::Refresh => "Left/Right: change",
            Row::Language | Row::Zone | Row::Apps | Row::Advanced | Row::App(_) => "Select: open",
            Row::City(_) | Row::Speak(_) => "Select: choose",
            Row::Remote => "Select: change",
            Row::Restart | Row::TurnOff | Row::Amazon | Row::Disable | Row::Enable => "Hold Select",
            _ => return "",
        };
        tr(hint)
    }

    /// What a tap says (in English) on rows that act only on a held Select.
    pub(crate) fn hold_hint(self) -> Option<&'static str> {
        match self {
            Row::Restart => Some("Hold Select to restart the Kindle"),
            Row::TurnOff => Some("Hold Select to turn the Kindle off"),
            Row::Amazon => Some("Hold Select to start the Amazon interface"),
            Row::Disable => Some("Hold Select to switch Revive off"),
            Row::Enable => Some("Hold Select to switch Revive on"),
            _ => None,
        }
    }
}

/// `Torino`, or what to do when no place is known.
fn place(s: &Settings) -> String {
    match (s.location_name.trim(), s.location_mode) {
        ("", LocationMode::Auto) => tr("Not found yet").into(),
        ("", LocationMode::Manual) => tr("Select to type a city").into(),
        (name, _) => name.to_string(),
    }
}

/// Free space on the user storage (`/mnt/us`, the parent of `paths.us`): `1.2 GB free`,
/// or `—` if it cannot be measured.
fn free_space(paths: &Paths) -> String {
    let dir = paths.us.parent().unwrap_or(Path::new("/mnt/us"));
    match free_bytes(dir) {
        Some(b) => fill("{1} free", &[&format_size(b)]),
        None => "—".into(),
    }
}

fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a NUL-terminated path and `st` a writable statvfs.
    let ok = unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0;
    ok.then(|| (st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
}

/// `1.2 GB` from 1 GiB up, else whole `MB`.
fn format_size(bytes: u64) -> String {
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{} MB", bytes / MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(format_size(0), "0 MB");
        assert_eq!(format_size(850 << 20), "850 MB");
        assert_eq!(format_size(3 << 29), "1.5 GB");
        assert!(free_bytes(Path::new("/nonexistent/dir")).is_none());
        assert!(free_bytes(&std::env::temp_dir()).is_some());
    }
}
