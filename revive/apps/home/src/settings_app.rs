//! The Settings tab: name, location, temperature unit, Wi-Fi, clock, text darkness, full
//! refresh cadence, the list of Wi-Fi networks, plugin apps, Restart and Turn off, and an Advanced page with remote
//! access, the Amazon interface and switching Revive off.
//!
//! Every change is answered with `AppAction::SettingsChanged`; the shell saves it (it is the
//! only writer) and hands its settings back through `settings_changed` whenever they
//! change, so each change starts from the latest values (a place found in the background
//! is never undone). Left/Right stay in Settings on every row (choices change, the rest do
//! nothing), so the tab never switches by accident; Back and Up leave. Select edits text
//! with the on-screen keyboard. Restart, Turn off, the Amazon interface and Disable/Enable
//! Revive act only on a held Select while the list is focused (a tap only says to hold),
//! and focus always enters on the top row. Cursor moves answer `RedrawQuiet`, changes
//! `Redraw`.
use ink_ui::{draw_header, ListRow, ListView, RowStyle, TextStyle, Weight, MARGIN, fill, tr};
use k4_platform::{DeviceStatus, Key, Rect, System};
use revive_core::zones::ZONES;
use revive_core::{write_atomic, App, AppAction, AppManifest, Gesture, Handoff, LocationMode, Paths, Power, RenderCx, Settings, TempUnit};

use crate::editor::{draw_message, page_rows, TextInput, KEYBOARD_HINT};
use ink_ui::{Caps, Family, Language};
use crate::settings_rows::Row;
pub use crate::settings_rows::SAMPLE;
use crate::today::MUTED;
use crate::wifi_page::{Choice, WifiPage};
use std::time::Instant;

const NEEDS_FONTS: &str = "KOReader has the letters for this language; install it first";
pub const DISABLED: &str = "Revive is off from the next restart";
pub const ENABLED: &str = "Revive is on again";
const REFRESH_CHOICES: [u32; 4] = [4, 8, 12, 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Zones,
    Languages,
    Apps,
    Wifi,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Typing {
    Name,
    City,
    /// For the network under the cursor.
    Password,
}

pub struct SettingsApp {
    settings: Settings,
    plugins: Vec<AppManifest>,
    paths: Paths,
    system: System,
    page: Page,
    list: ListView,
    /// The main list's position while a sub-page is open.
    main_list: ListView,
    /// Rows per page at the last render.
    shown: usize,
    focused: bool,
    input: TextInput,
    typing: Typing,
    /// `None` until read (again after focus changes); `Some(None)` if it could not be read.
    wifi: Option<Option<bool>>,
    /// While the Wi-Fi page is open.
    networks: Option<WifiPage>,
    message: Option<String>,
    /// The typed city the weather could not find.
    not_found: Option<String>,
    /// There is a font with Japanese and Chinese letters.
    draws_all: bool,
}

impl SettingsApp {
    /// `plugins` are listed under Apps; `paths` say which `ENABLED` flag Disable and
    /// Enable Revive switch and which storage About measures.
    pub fn new(settings: Settings, plugins: Vec<AppManifest>, paths: Paths, system: System) -> Self {
        SettingsApp {
            settings,
            plugins,
            paths,
            system,
            page: Page::Main,
            list: ListView::default(),
            main_list: ListView::default(),
            shown: 1,
            focused: false,
            input: TextInput::default(),
            typing: Typing::Name,
            wifi: None,
            networks: None,
            message: None,
            not_found: None,
            draws_all: true,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The keyboard is open.
    pub fn editing(&self) -> bool {
        self.input.is_open()
    }

    /// The labels of the page's rows, in order.
    pub fn labels(&self) -> Vec<String> {
        self.kinds().into_iter().map(|r| self.label(r)).collect()
    }

    /// The label of the row under the cursor.
    pub fn selected_label(&self) -> String {
        self.label(self.current())
    }

    /// The page's rows as drawn (reads the Wi-Fi state if it is not known yet).
    pub fn rows(&mut self, status: &DeviceStatus) -> Vec<ListRow> {
        let wifi = self.wifi();
        let kinds = self.kinds();
        kinds
            .iter()
            .map(|&row| {
                ListRow {
                    text: self.label(row),
                    detail: match (row, &self.networks) {
                        (Row::Net(i), Some(page)) => page.detail(i),
                        _ => row.value(&self.settings, &self.plugins, wifi, status, &self.paths),
                    },
                    muted: !row.selectable() && row != Row::Sample,
                    style: if row.selectable() { RowStyle::Item } else { RowStyle::Note },
                    ..Default::default()
                }
            })
            .collect()
    }

    fn kinds(&self) -> Vec<Row> {
        use Row::*;
        match self.page {
            Page::Main => {
                vec![Name, Language, Font, Darkness, Sample, Location, Place, Temperature, Wifi, Clock, Zone, Refresh, Apps, Restart, TurnOff, Advanced, About]
            }
            Page::Zones => (0..ZONES.len()).map(City).collect(),
            Page::Languages => (0..ink_ui::Language::ALL.len()).map(Speak).collect(),
            Page::Wifi => match self.networks.as_ref().map_or(0, |p| p.networks().len()) {
                0 => vec![NetNote],
                n => (0..n).map(Net).collect(),
            },
            Page::Apps => std::iter::once(Chess).chain((0..self.plugins.len()).map(App)).collect(),
            Page::Advanced if self.paths.enabled_flag().exists() => vec![Amazon, AmazonNote, Disable, DisableNote, Remote, RemoteNote],
            Page::Advanced => vec![Amazon, AmazonNote, Enable, EnableNote, Remote, RemoteNote],
        }
    }

    fn current(&self) -> Row {
        let rows = self.kinds();
        rows[self.list.selected.min(rows.len() - 1)]
    }

    fn label(&self, row: Row) -> String {
        if let Some(page) = &self.networks {
            match row {
                Row::Net(i) => return page.networks()[i].name.clone(),
                Row::NetNote => return page.note().into(),
                _ => {}
            }
        }
        let s = &self.settings;
        let name = s.location_name.trim();
        if row == Row::Place && s.location_mode == LocationMode::Manual && self.not_found.as_deref() == Some(name) {
            return fill("{1} · not found", &[&name]);
        }
        row.label(s, &self.plugins)
    }

    fn hint(&self) -> &'static str {
        if self.focused { self.current().hint() } else { "" }
    }

    fn wifi(&mut self) -> Option<bool> {
        *self.wifi.get_or_insert_with(|| self.system.wifi_enabled().ok())
    }

    /// Keeps the cursor on a selectable row: where it is, else below, else above.
    fn settle(&mut self, rows: &[Row]) {
        let i = self.list.selected.min(rows.len() - 1);
        self.list.selected = (i..rows.len()).chain((0..i).rev()).find(|&j| rows[j].selectable()).unwrap_or(i);
    }

    fn step(&mut self, down: bool, rows: &[Row]) -> AppAction {
        let i = self.list.selected;
        let next = if down { (i + 1..rows.len()).find(|&j| rows[j].selectable()) } else { (0..i).rev().find(|&j| rows[j].selectable()) };
        match next {
            Some(j) => {
                self.list.selected = j;
                AppAction::RedrawQuiet
            }
            None => AppAction::None,
        }
    }

    /// Applies `f` to the latest settings; a real change goes to the shell, which saves it.
    fn update(&mut self, f: impl FnOnce(&mut Settings)) -> AppAction {
        let mut s = self.settings.clone();
        f(&mut s);
        if s == self.settings {
            return AppAction::RedrawQuiet;
        }
        self.settings = s.clone();
        AppAction::SettingsChanged(s)
    }

    fn toggle_wifi(&mut self) -> AppAction {
        let on = !self.wifi().unwrap_or(false);
        match self.system.set_wifi(on) {
            Ok(()) => {
                self.wifi = Some(Some(on));
                // Remembered, so waking up does not turn Wi-Fi back on after it was turned off.
                return self.update(|s| s.wifi_on_wake = on);
            }
            Err(e) => {
                self.wifi = None;
                self.message = Some(fill("Could not switch Wi-Fi: {1}", &[&e]));
            }
        }
        AppAction::Redraw
    }

    /// Opens the list of networks; a switched-off Wi-Fi goes on first.
    fn open_networks(&mut self) -> AppAction {
        let switched = if self.wifi() == Some(true) { AppAction::Redraw } else { self.toggle_wifi() };
        if self.wifi() != Some(true) {
            return switched;
        }
        self.networks = Some(WifiPage::open(self.system.clone(), Instant::now()));
        self.open(Page::Wifi);
        switched
    }

    fn chosen(&mut self, choice: Choice) -> AppAction {
        match choice {
            Choice::Password => return self.start_typing(Typing::Password),
            Choice::Say(text) => self.message = Some(text),
            Choice::Connecting => {}
        }
        AppAction::Redraw
    }

    fn toggle_remote(&mut self) -> AppAction {
        let on = !self.settings.remote_access;
        match self.system.script(&self.paths.system_script(), &["remote", if on { "on" } else { "off" }]) {
            Ok(()) => self.update(|s| s.remote_access = on),
            Err(why) => {
                self.message = Some(why);
                AppAction::Redraw
            }
        }
    }

    /// Left (`up` false) or Right on a row.
    fn change(&mut self, row: Row, up: bool) -> AppAction {
        let cur = self.settings.full_refresh_every;
        match row {
            Row::Location => self.update(|s| {
                s.location_mode = if s.location_mode == LocationMode::Auto { LocationMode::Manual } else { LocationMode::Auto }
            }),
            Row::Temperature => self.update(|s| s.temp_unit = if s.temp_unit == TempUnit::C { TempUnit::F } else { TempUnit::C }),
            Row::Wifi => self.toggle_wifi(),
            Row::Clock => self.update(|s| s.clock_24h = !s.clock_24h),
            Row::Darkness => self.update(|s| s.text_darkness = if up { (s.text_darkness + 1).min(10) } else { s.text_darkness.saturating_sub(1) }),
            Row::Refresh => {
                let next = if up { REFRESH_CHOICES.iter().find(|&&c| c > cur) } else { REFRESH_CHOICES.iter().rev().find(|&&c| c < cur) };
                match next {
                    Some(&n) => self.update(|s| s.full_refresh_every = n),
                    None => AppAction::RedrawQuiet,
                }
            }
            Row::Font => self.update(|s| {
                let (n, at) = (Family::ALL.len(), Family::ALL.iter().position(|&f| f == s.font).unwrap_or(0));
                s.font = Family::ALL[(at + if up { 1 } else { n - 1 }) % n];
            }),
            Row::Language if up => {
                let a = self.open(Page::Languages);
                self.list.selected = Language::ALL.iter().position(|&l| l == self.settings.language).unwrap_or(0);
                a
            }
            Row::Zone if up => {
                let a = self.open(Page::Zones);
                self.list.selected = ZONES.iter().position(|(name, _)| *name == self.settings.time_zone).unwrap_or(0);
                a
            }
            Row::Apps if up => self.open(Page::Apps),
            Row::Advanced if up => self.open(Page::Advanced),
            _ => AppAction::None,
        }
    }

    fn open(&mut self, page: Page) -> AppAction {
        self.main_list = self.list;
        self.list = ListView::default();
        self.page = page;
        AppAction::Redraw
    }

    fn close_page(&mut self) -> AppAction {
        self.page = Page::Main;
        self.networks = None;
        self.list = self.main_list;
        AppAction::Redraw
    }

    fn start_typing(&mut self, typing: Typing) -> AppAction {
        self.typing = typing;
        let (text, caps) = match typing {
            Typing::Name => (self.settings.user_name.as_str(), Caps::Words),
            Typing::City => (self.settings.location_name.as_str(), Caps::Words),
            Typing::Password => ("", Caps::None),
        };
        self.input.open(text, caps);
        AppAction::Redraw
    }

    fn type_key(&mut self, key: Key) -> AppAction {
        let mut text = String::new();
        if !self.input.on_key(key, &mut text) {
            return AppAction::RedrawQuiet;
        }
        // Back threw the text away; Done (Menu, or the Done key) stored it.
        if key == Key::Back {
            return AppAction::Redraw;
        }
        let typed = text;
        let text = typed.trim().to_string();
        let action = match self.typing {
            Typing::Password => match &mut self.networks {
                Some(page) if !typed.is_empty() => {
                    let choice = page.join(self.list.selected, Some(&typed), Instant::now());
                    self.chosen(choice)
                }
                _ => AppAction::Redraw,
            },
            Typing::Name => self.update(|s| s.user_name = text),
            Typing::City => self.update(|s| {
                if text != s.location_name {
                    // A new place: its coordinates are looked up again (Task 4).
                    s.weather_lat = None;
                    s.weather_lon = None;
                }
                s.location_mode = if text.is_empty() { LocationMode::Auto } else { LocationMode::Manual };
                s.location_name = text;
            }),
        };
        // The keyboard closed: a big change even if the value did not.
        if action == AppAction::RedrawQuiet { AppAction::Redraw } else { action }
    }

    fn select(&mut self, row: Row) -> AppAction {
        let hold = match row {
            Row::Name => return self.start_typing(Typing::Name),
            Row::Location => return self.start_typing(Typing::City),
            Row::Wifi => return self.open_networks(),
            Row::Net(i) => {
                let Some(page) = &mut self.networks else { return AppAction::None };
                let choice = page.select(i, Instant::now());
                return self.chosen(choice);
            }
            Row::Language | Row::Font | Row::Temperature | Row::Clock | Row::Zone | Row::Apps | Row::Advanced => return self.change(row, true),
            // Select only: a second Right after opening the page must not let anybody in.
            Row::Remote => return self.toggle_remote(),
            Row::Speak(i) if !self.draws_all && matches!(Language::ALL[i], Language::Japanese | Language::Chinese) => NEEDS_FONTS,
            Row::Speak(i) => {
                let a = self.update(|s| s.language = Language::ALL[i]);
                self.close_page();
                return if a == AppAction::RedrawQuiet { AppAction::Redraw } else { a };
            }
            Row::City(i) => {
                let a = self.update(|s| s.time_zone = ZONES[i].0.into());
                self.close_page();
                // The page closed: a big change even if the zone did not.
                return if a == AppAction::RedrawQuiet { AppAction::Redraw } else { a };
            }
            Row::Chess => return AppAction::Chess,
            Row::App(i) => {
                return match self.plugins.get(i) {
                    Some(p) => AppAction::Handoff(Handoff::LaunchExternal {
                        program: p.exec.to_string_lossy().into_owned(),
                        args: p.args.clone(),
                        handles_power: p.handles_power,
                    }),
                    None => AppAction::None,
                }
            }
            _ => match row.hold_hint() {
                Some(h) => h,
                None => return AppAction::None,
            },
        };
        self.message = Some(tr(hold).into());
        AppAction::Redraw
    }

    fn hold(&mut self, row: Row) -> AppAction {
        match row {
            Row::Restart => AppAction::Power(Power::Restart),
            Row::TurnOff => AppAction::Power(Power::Off),
            Row::Amazon => AppAction::Handoff(Handoff::ReturnToStock),
            Row::Disable => {
                self.message = Some(match std::fs::remove_file(self.paths.enabled_flag()) {
                    Ok(()) => tr(DISABLED).into(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => tr(DISABLED).into(),
                    Err(e) => fill("Could not switch Revive off: {1}", &[&e]),
                });
                AppAction::Redraw
            }
            Row::Enable => {
                self.message = Some(match write_atomic(&self.paths.enabled_flag(), b"") {
                    Ok(()) => tr(ENABLED).into(),
                    Err(e) => fill("Could not switch Revive on: {1}", &[&e]),
                });
                AppAction::Redraw
            }
            _ => AppAction::None,
        }
    }

    fn key(&mut self, key: Key) -> AppAction {
        let rows = self.kinds();
        self.settle(&rows);
        let row = rows[self.list.selected];
        match key {
            Key::Up | Key::Down => self.step(key == Key::Down, &rows),
            Key::LeftNext | Key::RightNext | Key::LeftPrev | Key::RightPrev => {
                let before = self.list.selected;
                self.list.page(if matches!(key, Key::LeftNext | Key::RightNext) { 1 } else { -1 }, rows.len(), self.shown);
                self.settle(&rows);
                if self.list.selected == before { AppAction::None } else { AppAction::RedrawQuiet }
            }
            Key::Back | Key::Left if self.page != Page::Main => self.close_page(),
            // Kept on every row: Left/Right never switch tabs from inside Settings.
            Key::Left | Key::Right => match self.change(row, key == Key::Right) {
                AppAction::None => AppAction::RedrawQuiet,
                a => a,
            },
            Key::Select => self.select(row),
            _ => AppAction::None,
        }
    }
}

impl App for SettingsApp {
    fn id(&self) -> &str {
        "settings"
    }

    fn title(&self) -> &str {
        tr("Settings")
    }

    fn render(&mut self, cx: &mut RenderCx, area: Rect) {
        let dark = cx.settings.text_darkness;
        if self.input.is_open() {
            let (title, note) = match self.typing {
                Typing::Name => ("Your name", tr("Shown in the greeting on Home").into()),
                Typing::City => ("City", tr("The weather is shown for this place").into()),
                Typing::Password => ("Wi-Fi password", fill("For {1}", &[&self.selected_label()])),
            };
            let body = draw_header(cx.canvas, cx.fonts, area, tr(title), tr(KEYBOARD_HINT), dark);
            let style = TextStyle { weight: Weight::Regular, size: 19.0, grey: MUTED };
            cx.fonts.draw_fit(cx.canvas, &style, body.x + MARGIN, body.y + 36, body.w - 2 * MARGIN, &note, dark);
            self.input.draw(cx.canvas, cx.fonts, area, dark);
            return;
        }
        let title = match self.page {
            Page::Main => "Settings",
            Page::Zones => "Time zone",
            Page::Languages => "Language",
            Page::Apps => "Apps",
            Page::Wifi => "Wi-Fi networks",
            Page::Advanced => "Advanced",
        };
        self.draws_all = Language::Japanese.drawable(cx.fonts);
        let kinds = self.kinds();
        self.settle(&kinds);
        let hint = self.list.page_hint(kinds.len(), page_rows(area), self.hint());
        let body = draw_header(cx.canvas, cx.fonts, area, tr(title), &hint, dark);
        let body = draw_message(cx.canvas, cx.fonts, body, self.message.as_deref(), dark);
        self.shown = ListView::visible(body);
        let shown = self.rows(cx.status);
        // A page with nothing to choose ("No apps installed") shows no cursor.
        let cursor = self.focused && kinds[self.list.selected].selectable();
        self.list.draw(cx.canvas, cx.fonts, body, &shown, cursor, dark);
    }

    fn on_gesture(&mut self, g: Gesture) -> AppAction {
        // Nothing acts from the tab bar: a hold there must never restart or switch anything.
        if !self.focused {
            return AppAction::None;
        }
        let had_message = self.message.take().is_some();
        let action = match g {
            Gesture::Tap(key) if self.input.is_open() => self.type_key(key),
            Gesture::Tap(key) => self.key(key),
            Gesture::Hold(Key::Select) if !self.input.is_open() => self.hold(self.current()),
            _ => AppAction::None,
        };
        // Keys the layout acts on keep `None`; its own redraw clears the message.
        let layout_key = matches!(g, Gesture::Tap(Key::Back | Key::Up));
        match action {
            AppAction::None if had_message && !layout_key => AppAction::Redraw,
            a => a,
        }
    }

    fn takes_focus(&self) -> bool {
        true
    }

    /// Focus changes read the Wi-Fi state again (it may have been switched elsewhere).
    /// Entering starts on the main list's top row, so a hold right away can never restart
    /// (an open keyboard and its text stay); leaving drops a passing message.
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        self.wifi = None;
        if !focused {
            self.message = None;
        } else if !self.input.is_open() {
            self.page = Page::Main;
            self.networks = None;
            self.list = ListView::default();
            self.main_list = ListView::default();
        }
    }

    /// Asks the Wi-Fi service, once a second, for networks found or connected to.
    fn tick(&mut self, _idle: bool) -> bool {
        match self.networks.as_mut().and_then(|p| p.poll(Instant::now())) {
            Some(said) => {
                self.message = said.or(self.message.take());
                true
            }
            None => false,
        }
    }

    fn slides(&self) -> bool {
        self.input.is_open()
    }

    fn settings_changed(&mut self, settings: &Settings) {
        self.settings = settings.clone();
    }

    fn show_message(&mut self, text: String) {
        self.message = Some(text);
    }

    fn location_not_found(&mut self, city: Option<&str>) {
        self.not_found = city.map(str::to_string);
    }
}

