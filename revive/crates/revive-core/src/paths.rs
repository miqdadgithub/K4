use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub us: PathBuf,
    pub var: PathBuf,
    pub run: PathBuf,
}

impl Paths {
    /// Device paths, or `$REVIVE_ROOT/{us,var,run}` when `REVIVE_ROOT` is set.
    pub fn from_env() -> Self {
        let root = std::env::var_os("REVIVE_ROOT").filter(|v| !v.is_empty()).map(PathBuf::from);
        Self::from_root(root.as_deref())
    }

    pub fn from_root(root: Option<&Path>) -> Self {
        match root {
            Some(r) => Paths { us: r.join("us"), var: r.join("var"), run: r.join("run") },
            None => Paths {
                us: PathBuf::from("/mnt/us/revive"),
                var: PathBuf::from("/var/local/revive"),
                run: PathBuf::from("/tmp/revive"),
            },
        }
    }

    pub fn settings(&self) -> PathBuf { self.var.join("settings.toml") }
    pub fn enabled_flag(&self) -> PathBuf { self.var.join("ENABLED") }
    pub fn pid_file(&self) -> PathBuf { self.run.join("session.pid") }
    pub fn handoff(&self) -> PathBuf { self.run.join("next.json") }
    /// Where home was (tab, Books folder) before its last hand-off.
    pub fn ui_state(&self) -> PathBuf { self.run.join("ui-state.json") }
    /// A line for home to show when it comes back ("Could not open this book").
    pub fn notice(&self) -> PathBuf { self.run.join("notice") }
    /// Made by the Kindle Companion plugin once KOReader has opened the book it was given.
    pub fn book_opened(&self) -> PathBuf { self.run.join("book-opened") }
    /// Where a waiting KOReader hears which book to open.
    pub fn next_book(&self) -> PathBuf { self.run.join("next-book") }
    pub fn apps_dir(&self) -> PathBuf { self.us.join("apps") }
    /// Switches the Kindle's own system for Revive (installer/system.sh).
    pub fn system_script(&self) -> PathBuf { self.us.join("bin").join("system.sh") }
    pub fn log_file(&self) -> PathBuf { self.us.join("logs").join("session.log") }
    pub fn tz_file(&self) -> PathBuf { self.us.join("TZ") }
    pub fn data_dir(&self) -> PathBuf { self.us.join("data") }
    pub fn calendar_file(&self) -> PathBuf { self.data_dir().join("calendar.ics") }
    /// Calendar files from other programs, read-only.
    pub fn calendars_dir(&self) -> PathBuf { self.data_dir().join("calendars") }
    pub fn tasks_file(&self) -> PathBuf { self.data_dir().join("tasks.ics") }
    /// The chess game being played.
    pub fn chess_file(&self) -> PathBuf { self.data_dir().join("chess.pgn") }
    pub fn weather_cache(&self) -> PathBuf { self.data_dir().join("weather.json") }
    /// Things home can build again (book covers).
    pub fn cache_dir(&self) -> PathBuf { self.us.join("cache") }
    pub fn covers_dir(&self) -> PathBuf { self.cache_dir().join("covers") }
    /// Sleep screen pictures: 600×800 grey PNGs.
    pub fn wallpapers_dir(&self) -> PathBuf { self.us.join("wallpapers") }

    /// `/mnt/us/DONT_START_FRAMEWORK`, or `$REVIVE_ROOT/DONT_START_FRAMEWORK` when overridden.
    pub fn dont_start_framework(&self) -> PathBuf {
        self.user_storage().join("DONT_START_FRAMEWORK")
    }

    /// The books: `/mnt/us/documents`, or `$REVIVE_ROOT/documents` when overridden.
    pub fn documents_dir(&self) -> PathBuf {
        self.user_storage().join("documents")
    }

    pub fn koreader_dir(&self) -> PathBuf {
        self.user_storage().join("koreader")
    }

    fn user_storage(&self) -> PathBuf {
        // On device `us` is /mnt/us/revive; its parent is /mnt/us. Under REVIVE_ROOT, `us` is
        // $REVIVE_ROOT/us, so its parent is $REVIVE_ROOT. Both are `us/..`.
        self.us.parent().map_or_else(|| PathBuf::from("/mnt/us"), Path::to_path_buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revive_root_override() {
        let p = Paths::from_root(Some(Path::new("/tmp/x")));
        assert_eq!(p.settings(), PathBuf::from("/tmp/x/var/settings.toml"));
        assert_eq!(p.handoff(), PathBuf::from("/tmp/x/run/next.json"));
        assert_eq!(p.ui_state(), PathBuf::from("/tmp/x/run/ui-state.json"));
        assert_eq!(p.dont_start_framework(), PathBuf::from("/tmp/x/DONT_START_FRAMEWORK"));
        assert_eq!(p.documents_dir(), PathBuf::from("/tmp/x/documents"));
        assert_eq!(Paths::from_root(None).documents_dir(), PathBuf::from("/mnt/us/documents"));
    }

    #[test]
    fn device_defaults() {
        let p = Paths::from_root(None);
        assert_eq!(p.settings(), PathBuf::from("/var/local/revive/settings.toml"));
        assert_eq!(p.enabled_flag(), PathBuf::from("/var/local/revive/ENABLED"));
        assert_eq!(p.pid_file(), PathBuf::from("/tmp/revive/session.pid"));
        assert_eq!(p.apps_dir(), PathBuf::from("/mnt/us/revive/apps"));
        assert_eq!(p.log_file(), PathBuf::from("/mnt/us/revive/logs/session.log"));
        assert_eq!(p.tz_file(), PathBuf::from("/mnt/us/revive/TZ"));
        assert_eq!(p.dont_start_framework(), PathBuf::from("/mnt/us/DONT_START_FRAMEWORK"));
    }

    #[test]
    fn data_paths() {
        let p = Paths::from_root(Some(Path::new("/tmp/x")));
        assert_eq!(p.data_dir(), PathBuf::from("/tmp/x/us/data"));
        assert_eq!(p.calendar_file(), PathBuf::from("/tmp/x/us/data/calendar.ics"));
        assert_eq!(p.tasks_file(), PathBuf::from("/tmp/x/us/data/tasks.ics"));
        assert_eq!(p.weather_cache(), PathBuf::from("/tmp/x/us/data/weather.json"));
        assert_eq!(p.covers_dir(), PathBuf::from("/tmp/x/us/cache/covers"));
        assert_eq!(Paths::from_root(None).covers_dir(), PathBuf::from("/mnt/us/revive/cache/covers"));
    }
}
