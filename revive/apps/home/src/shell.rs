//! The home screen as a whole: the five tabs, the layout, and getting frames onto the
//! e-ink panel with as little refreshing as possible.
use ink_ui::{draw_card, Canvas, Fonts, TextStyle, Weight, RefreshPolicy, MARGIN, SCREEN_H, SCREEN_W, TAB_BAR_H, fill, lang::turned, set_language, tr, Language};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, UpdateMode};
use revive_core::layout::CONTENT;
use revive_core::weather::Weather;
use revive_core::ui_state::UiState;
use revive_core::{save_settings, App, AppAction, AppManifest, Gesture, Handoff, HomeLayout, LocalTime, Paths, Placement, Power, RenderCx, Settings, TodayTabsLayout};
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::agenda::SharedAgenda;
use crate::blueprint::Blueprint;
use crate::books::{BooksApp, Library, SharedLibrary, KOREADER_ID};
use crate::calendar::CalendarApp;
use crate::chess::{self, Chess};
use crate::settings_app::SettingsApp;
use crate::tasks::TasksApp;
use crate::today::TodayApp;

/// Home tabs in order: Home, Books, Calendar, Tasks, Settings. The `koreader` manifest
/// opens the books in the documents folder (Books tab, Home card); other plugins with `placement = more` are listed under Settings →
/// Apps. The Calendar and Tasks tabs and the Home card share `agenda`.
pub fn build_apps(manifests: &[AppManifest], agenda: SharedAgenda, settings: &Settings, paths: &Paths, system: System, library: &SharedLibrary) -> Vec<Box<dyn App>> {
    for m in manifests.iter().filter(|m| m.id != KOREADER_ID && m.placement == Placement::Tab) {
        eprintln!("home: plugin '{}' has placement = tab, which is not supported yet; not shown", m.id);
    }
    let plugins: Vec<AppManifest> =
        manifests.iter().filter(|m| m.id != KOREADER_ID && m.placement == Placement::More).cloned().collect();
    vec![
        Box::new(TodayApp::new(agenda.clone(), library.clone(), paths.covers_dir())),
        Box::new(BooksApp::new(library.clone(), settings, paths.covers_dir())),
        Box::new(CalendarApp::new(agenda.clone())),
        Box::new(TasksApp::new(agenda)),
        Box::new(SettingsApp::new(settings.clone(), plugins, paths.clone(), system)),
    ]
}

/// Puts on the chosen language and font.
fn dress(s: &Settings, fonts: &Fonts, canvas: &mut Canvas) {
    fonts.set_family(s.font);
    let language = if s.language.drawable(fonts) { s.language } else { Language::English };
    set_language(language);
    canvas.mirrored = language.from_right();
}

pub struct Shell {
    apps: Vec<Box<dyn App>>,
    library: SharedLibrary,
    /// Shown over everything while it is open.
    blueprint: Option<Blueprint>,
    chess: Option<Chess>,
    chess_file: PathBuf,
    layout: TodayTabsLayout,
    selected: usize,
    /// Shared with the books library, which shows titles these fonts can draw.
    pub fonts: Rc<Fonts>,
    /// Changed only through `set_settings`, which tells every app and saves them.
    settings: Settings,
    settings_path: PathBuf,
    pub agenda: SharedAgenda,
    pub now: LocalTime,
    pub status: DeviceStatus,
    /// Shown in the top bar and on Home; set by `WeatherTask`.
    pub weather: Option<Weather>,
    pub canvas: Canvas,
    /// Restart and turn off (the Settings tab shares it for Wi-Fi).
    system: System,
    /// (exec path, id, display name) of every app, to name a launch in the hand-off message.
    names: Vec<(String, String, String)>,
}

impl Shell {
    /// `paths` and `system` are what the Settings tab saves to and switches.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fonts: Fonts,
        settings: Settings,
        manifests: &[AppManifest],
        now: LocalTime,
        status: DeviceStatus,
        agenda: SharedAgenda,
        paths: &Paths,
        system: System,
    ) -> Self {
        let fonts = Rc::new(fonts);
        fonts.set_library(paths.koreader_dir().join("fonts"));
        let mut canvas = Canvas::new(SCREEN_W as u32, SCREEN_H as u32);
        dress(&settings, &fonts, &mut canvas);
        let koreader = manifests.iter().find(|m| m.id == KOREADER_ID).cloned();
        let library = Library::new(paths.documents_dir(), koreader, fonts.clone()).shared();
        let mut shell = Shell {
            apps: build_apps(manifests, agenda.clone(), &settings, paths, system.clone(), &library),
            library,
            blueprint: None,
            chess: None,
            chess_file: paths.chess_file(),
            layout: TodayTabsLayout::new(),
            selected: 0,
            fonts,
            settings,
            settings_path: paths.settings(),
            agenda,
            now,
            status,
            weather: None,
            canvas,
            system,
            names: manifests.iter().map(|m| (m.exec.to_string_lossy().into_owned(), m.id.clone(), m.name.clone())).collect(),
        };
        shell.set_now(now);
        shell.tell_chess();
        shell
    }

    /// Sets the time shown and tells every app (call before handing it gestures). Calendar
    /// and task files changed by another program are read again here, so once a minute.
    pub fn set_now(&mut self, now: LocalTime) {
        self.now = now;
        self.agenda.borrow_mut().refresh();
        for app in &mut self.apps {
            app.set_now(&now);
        }
        if let Some(b) = &mut self.blueprint {
            b.save();
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Replaces the settings, tells every app, and saves them: the shell is the only writer
    /// of `settings.toml`, so a change never overwrites newer values. The new values are
    /// used even if saving fails (the error comes back).
    pub fn set_settings(&mut self, settings: Settings) -> io::Result<()> {
        if settings == self.settings {
            return Ok(());
        }
        self.settings = settings;
        dress(&self.settings, &self.fonts, &mut self.canvas);
        for app in &mut self.apps {
            app.settings_changed(&self.settings);
        }
        if let Some(b) = &mut self.blueprint {
            b.settings_changed(&self.settings, &self.fonts);
        }
        save_settings(&self.settings_path, &self.settings)
    }

    /// Tells every app whether a chess game is waiting.
    fn tell_chess(&mut self) {
        let waits = chess::waits(&self.chess_file);
        for app in &mut self.apps {
            app.chess_waits(waits);
        }
    }

    /// Shows `text` in the current tab (the Settings tab shows it under its header).
    pub fn tell(&mut self, text: String) {
        if let Some(app) = self.apps.get_mut(self.selected) {
            app.show_message(text);
        }
    }

    /// Tells every app which typed city the weather could not find (`None`: none).
    pub fn set_location_not_found(&mut self, city: Option<&str>) {
        for app in &mut self.apps {
            app.location_not_found(city);
        }
    }

    /// Shows `text` in the app `id` if its tab is the one shown; true if it was.
    pub fn tell_shown(&mut self, id: &str, text: &str) -> bool {
        match self.apps.get_mut(self.selected) {
            Some(app) if app.id() == id => {
                app.show_message(text.into());
                true
            }
            _ => false,
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Background work of the tab shown (book covers); true if it changed something to
    /// show. `idle`: no key was pressed for a moment.
    pub fn tick(&mut self, idle: bool) -> bool {
        if let Some(c) = &mut self.chess {
            return c.tick();
        }
        self.apps.get_mut(self.selected).is_some_and(|a| a.tick(idle))
    }

    /// The tab shown has background work waiting: tick more often.
    pub fn busy(&self) -> bool {
        if let Some(c) = &self.chess {
            return c.busy();
        }
        self.apps.get(self.selected).is_some_and(|a| a.busy())
    }

    /// Where the owner is (tab, focus, Books place), saved before a hand-off.
    pub fn ui_state(&self, now_unix: i64) -> UiState {
        let books = self.apps.iter().find_map(|a| a.books_place()).unwrap_or_default();
        UiState { saved_unix: now_unix, tab: self.selected, focused: self.layout.focused(), books }
    }

    /// Goes back to a place saved by `ui_state` (a tab that does not exist: no change).
    pub fn restore(&mut self, s: &UiState) {
        for app in &mut self.apps {
            app.restore_books_place(&s.books);
        }
        if let Some(app) = self.apps.get_mut(s.tab) {
            self.selected = s.tab;
            if s.focused {
                self.layout.focus(app.as_mut());
            }
        }
    }

    /// Keyboard focus is inside the selected app (not on the tab bar).
    pub fn focused(&self) -> bool {
        self.layout.focused()
    }

    pub fn tab_titles(&self) -> Vec<&str> {
        self.apps.iter().map(|a| a.title()).collect()
    }

    /// Draws the whole screen into `canvas`.
    pub fn render(&mut self) {
        if let Some(b) = &mut self.blueprint {
            return b.render(&mut self.canvas, &self.fonts);
        }
        if let Some(chess) = &mut self.chess {
            return chess.render(&mut self.canvas, &self.fonts);
        }
        let mut cx = RenderCx {
            canvas: &mut self.canvas,
            fonts: &self.fonts,
            settings: &self.settings,
            now: self.now,
            status: &self.status,
            weather: self.weather.as_ref(),
        };
        self.layout.render(&mut cx, &mut self.apps, self.selected);
    }

    /// The text shown while home exits for a hand-off.
    pub fn handoff_message(&self, h: &Handoff) -> String {
        match h {
            Handoff::ReturnToStock => tr("Starting the Amazon interface…").into(),
            Handoff::LaunchExternal { program, .. } => {
                let name = self.names.iter().find(|(exec, _, _)| exec == program).map(|(_, _, n)| n.as_str()).unwrap_or(tr("the app"));
                fill("Opening {1}…", &[&name])
            }
            Handoff::Launch { app_id } => {
                let name = self.names.iter().find(|(_, id, _)| id == app_id).map(|(_, _, n)| n.as_str()).unwrap_or(tr("the app"));
                fill("Opening {1}…", &[&name])
            }
        }
    }

    /// Draws a centred card with `text` over the content area (the tab bar stays).
    pub fn draw_message(&mut self, text: &str) {
        let dark = self.settings.text_darkness;
        let card = Rect { x: CONTENT.x + 40, y: CONTENT.y + CONTENT.h / 2 - 50, w: CONTENT.w - 80, h: 100 };
        let inner = draw_card(&mut self.canvas, card);
        let style = TextStyle { weight: Weight::Bold, size: 24.0, grey: 0 };
        let w = self.fonts.measure(&style, text).min(inner.w);
        self.fonts.draw_fit(&mut self.canvas, &style, inner.x + (inner.w - w) / 2, inner.y + inner.h / 2 + 8, inner.w, text, dark);
    }

    /// Whether holding `key` repeats it. Left/Right only inside a tab's content: on the tab
    /// bar every repeat would switch (and flash) one more tab.
    pub fn repeats(&self, key: Key) -> bool {
        match key {
            Key::Left | Key::Right if self.blueprint.is_some() || self.chess.is_some() => true,
            Key::Up | Key::Down | Key::LeftNext | Key::LeftPrev | Key::RightNext | Key::RightPrev => true,
            Key::Left | Key::Right => self.focused() && self.apps[self.selected].slides(),
            _ => false,
        }
    }

    /// Before exiting for a hand-off: draw the message and show it as a partial update, so
    /// the screen does not look frozen while the next program starts.
    pub fn announce_handoff<D: Display>(&mut self, presenter: &mut Presenter, d: &mut D, h: &Handoff) -> io::Result<()> {
        let msg = self.handoff_message(h);
        self.draw_message(&msg);
        presenter.present_quiet(d, &self.canvas.frame)?;
        Ok(())
    }

    /// Clears the whole screen and draws `text` in the middle.
    pub fn draw_screen_message(&mut self, text: &str) {
        let screen = Rect { x: 0, y: 0, w: SCREEN_W, h: SCREEN_H };
        self.canvas.fill_rect(screen, 255);
        let style = TextStyle { weight: Weight::Bold, size: 32.0, grey: 0 };
        let max_w = SCREEN_W - 2 * MARGIN;
        let w = self.fonts.measure(&style, text).min(max_w);
        self.fonts.draw_fit(&mut self.canvas, &style, (SCREEN_W - w) / 2, SCREEN_H / 2 + 11, max_w, text, self.settings.text_darkness);
        self.canvas.mark_dirty(screen);
    }

    /// Shows `Restarting…` or `Turning off…` over the whole screen as a clean full refresh,
    /// then asks the system to restart or turn off. Errors (screen or command) come back;
    /// a failed command is also told to the current tab.
    pub fn power<D: Display>(&mut self, presenter: &mut Presenter, d: &mut D, p: Power) -> io::Result<()> {
        self.draw_screen_message(tr(match p {
            Power::Restart => "Restarting…",
            Power::Off => "Turning off…",
        }));
        presenter.present(d, &self.canvas.frame, true)?;
        let (r, failed) = match p {
            Power::Restart => (self.system.restart(), "Could not restart: {1}"),
            Power::Off => (self.system.power_off(), "Could not turn off: {1}"),
        };
        if let Err(e) = &r {
            self.tell(fill(failed, &[e]));
        }
        r
    }

    /// Back to the tab it was opened from, or Home for the Home button.
    fn close_blueprint(&mut self, key: Key) -> AppAction {
        if let Some(mut b) = self.blueprint.take() {
            b.save();
        }
        // Its progress has changed.
        let mut library = self.library.borrow_mut();
        library.expire();
        library.refresh();
        drop(library);
        if self.layout.focused() {
            self.apps[self.selected].set_focused(true);
        }
        if key == Key::Home {
            self.layout.on_gesture(Gesture::Tap(key), &mut self.apps, &mut self.selected);
        }
        AppAction::Redraw
    }

    /// Back to where it was opened, or Home for the Home button. The game is saved already.
    fn close_chess(&mut self, key: Key) -> AppAction {
        self.chess = None;
        self.tell_chess();
        if key == Key::Home {
            self.layout.on_gesture(Gesture::Tap(key), &mut self.apps, &mut self.selected);
        }
        // On Home its line may be gone, and with it the last thing to select.
        self.layout.leave_empty(self.apps[self.selected].as_mut());
        AppAction::Redraw
    }

    pub fn on_gesture(&mut self, g: Gesture) -> AppAction {
        let g = match g {
            Gesture::Tap(key) => Gesture::Tap(turned(key)),
            hold => hold,
        };
        let action = match (&mut self.blueprint, &mut self.chess, g) {
            (None, None, g) => self.layout.on_gesture(g, &mut self.apps, &mut self.selected),
            (_, _, Gesture::Hold(_)) => AppAction::None,
            (Some(b), _, Gesture::Tap(key)) => b.key(key, &self.fonts).unwrap_or_else(|| self.close_blueprint(key)),
            (None, Some(c), Gesture::Tap(key)) => c.key(key).unwrap_or_else(|| self.close_chess(key)),
        };
        match action {
            AppAction::Blueprint(path) => {
                match Blueprint::open(&path, &self.fonts, &self.settings) {
                    Ok(b) => self.blueprint = Some(b),
                    Err(e) => self.tell(fill("Could not open the file: {1}", &[&e])),
                }
                AppAction::Redraw
            }
            AppAction::Chess => {
                self.chess = Some(Chess::open(self.chess_file.clone(), &self.settings));
                AppAction::Redraw
            }
            // From the Settings tab; everything is drawn with them from now on.
            AppAction::SettingsChanged(s) => {
                if let Err(e) = self.set_settings(s) {
                    self.tell(fill("Could not save: {1}", &[&e]));
                }
                AppAction::Redraw
            }
            a => a,
        }
    }
}

/// How the next frame goes to the panel, strongest last: `max` of two updates wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Update {
    None,
    /// Clock ticks, status changes, `AppAction::RedrawQuiet`: `Presenter::present_quiet`.
    Quiet,
    /// `AppAction::Redraw`: `Presenter::present` (counts toward the periodic full refresh).
    Counted,
    /// A tab switch: `Presenter::present_tab_switch`.
    TabSwitch,
}

impl Update {
    /// The update an app's answer asks for.
    pub fn from_action(a: &AppAction) -> Update {
        match a {
            AppAction::Redraw | AppAction::SwitchTab(_) | AppAction::SettingsChanged(_) => Update::Counted,
            AppAction::RedrawQuiet => Update::Quiet,
            AppAction::None | AppAction::Blueprint(_) | AppAction::Chess | AppAction::Handoff(_) | AppAction::Power(_) => Update::None,
        }
    }
}

/// Bounding box of the pixels that differ between two frames of the same size.
pub fn diff_rect(a: &GrayFrame, b: &GrayFrame) -> Option<Rect> {
    if a.width != b.width || a.height != b.height {
        return Some(Rect { x: 0, y: 0, w: b.width as i32, h: b.height as i32 });
    }
    let w = a.width as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (y, (ra, rb)) in a.pixels.chunks_exact(w).zip(b.pixels.chunks_exact(w)).enumerate() {
        if ra == rb {
            continue;
        }
        let first = ra.iter().zip(rb).position(|(p, q)| p != q).unwrap_or(0);
        let last = w - 1 - ra.iter().rev().zip(rb.iter().rev()).position(|(p, q)| p != q).unwrap_or(0);
        x0 = x0.min(first);
        x1 = x1.max(last);
        y0 = y0.min(y);
        y1 = y;
    }
    (x0 != usize::MAX).then(|| Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0 + 1) as i32, h: (y1 - y0 + 1) as i32 })
}

/// The bottom tab bar strip, flashed after tab switches to clear the old highlight's ghost.
pub const TAB_BAR_STRIP: Rect = Rect { x: 0, y: SCREEN_H - TAB_BAR_H, w: SCREEN_W, h: TAB_BAR_H };

/// How long a clearing (GC) update is given to finish before the update mode goes back to
/// GrayNoFlash: the driver may still be processing it after the ioctl returns.
pub const CLEAR_SETTLE: Duration = Duration::from_millis(400);

/// Sends frames to the panel: the first frame and forced updates as a full-screen full
/// refresh; otherwise only the changed rectangle as a partial refresh, except that every
/// `full_every`-th update (via `RefreshPolicy`) becomes a full-screen full refresh.
///
/// The driver runs in `UpdateMode::GrayNoFlash` (GC16 partials, no flash). A clearing
/// refresh (full screen, or the tab-bar strip after a tab switch) is sent in `GrayClear`, so
/// it flashes and wipes the residue of earlier screens. The mode goes back `CLEAR_SETTLE`
/// later, in `settle`: the main loop goes on reading keys until then (`settling`), and
/// anything sent earlier waits first.
pub struct Presenter {
    last: Option<GrayFrame>,
    policy: RefreshPolicy,
    set_mode: Box<dyn FnMut(UpdateMode)>,
    wait: Box<dyn FnMut(Duration)>,
    /// After a clearing refresh: when the mode may go back.
    settled_at: Option<Instant>,
    /// The tab bar strip still shows a trace of an earlier highlight.
    ghost: bool,
}

impl Presenter {
    /// A presenter that does not touch the driver and never sleeps (host tools, tests).
    pub fn new(full_every: u32) -> Self {
        Self::with_modes(full_every, Box::new(|_| {}), Box::new(|_| {}))
    }

    /// `set_mode` writes the driver's update mode (it should log, not fail, when the sysfs
    /// file cannot be written); `wait` sleeps (injectable so tests do not).
    pub fn with_modes(full_every: u32, set_mode: Box<dyn FnMut(UpdateMode)>, wait: Box<dyn FnMut(Duration)>) -> Self {
        Presenter { last: None, policy: RefreshPolicy::new(full_every), set_mode, wait, settled_at: None, ghost: false }
    }

    /// A new "Full refresh every" from Settings; the count so far is kept.
    pub fn set_full_every(&mut self, full_every: u32) {
        self.policy.set_full_every(full_every);
    }

    /// A clearing GC flash of `rect`; `settle` ends it.
    fn clear<D: Display>(&mut self, d: &mut D, frame: &GrayFrame, rect: Rect) -> io::Result<()> {
        self.settle();
        (self.set_mode)(UpdateMode::GrayClear);
        let r = d.present(frame, rect, Refresh::Full);
        match r {
            Ok(()) => self.settled_at = Some(Instant::now() + CLEAR_SETTLE),
            Err(_) => (self.set_mode)(UpdateMode::GrayNoFlash),
        }
        r
    }

    /// Time left until `settle` need not wait; `None` when there is nothing to settle.
    pub fn settling(&self) -> Option<Duration> {
        self.settled_at.map(|at| at.saturating_duration_since(Instant::now()))
    }

    /// Ends a clearing refresh: waits for what is left, then back to GrayNoFlash.
    pub fn settle(&mut self) {
        if let Some(left) = self.settling() {
            self.settled_at = None;
            (self.wait)(left);
            (self.set_mode)(UpdateMode::GrayNoFlash);
        }
    }

    /// Returns the refresh used, or `None` if nothing changed.
    pub fn present<D: Display>(&mut self, d: &mut D, frame: &GrayFrame, force_full: bool) -> io::Result<Option<Refresh>> {
        let screen = Rect { x: 0, y: 0, w: frame.width as i32, h: frame.height as i32 };
        let changed = match &self.last {
            None => Some(screen),
            Some(prev) => diff_rect(prev, frame),
        };
        let force = force_full || self.last.is_none();
        let Some(rect) = (if force { Some(screen) } else { changed }) else { return Ok(None) };
        let mode = self.policy.decide(force);
        if mode == Refresh::Full {
            self.clear(d, frame, screen)?;
            self.ghost = false;
            self.remember(frame);
            Ok(Some(Refresh::Full))
        } else {
            self.send(d, frame, rect, mode)
        }
    }

    /// A tab switch: the normal `present`. If that was partial, the previous black highlight
    /// lingers in the tab bar until `wipe_ghost`.
    pub fn present_tab_switch<D: Display>(&mut self, d: &mut D, frame: &GrayFrame) -> io::Result<Option<Refresh>> {
        let mode = self.present(d, frame, false)?;
        self.ghost |= mode == Some(Refresh::Partial);
        Ok(mode)
    }

    pub fn has_ghost(&self) -> bool {
        self.ghost
    }

    /// A clearing GC flash of just the tab bar strip, if a tab switch left a ghost there. The
    /// driver blocks for about 0.6 s, so the main loop does this once the keys rest. It does
    /// not count toward, or reset, the periodic full refresh.
    pub fn wipe_ghost<D: Display>(&mut self, d: &mut D) -> io::Result<()> {
        if !std::mem::take(&mut self.ghost) {
            return Ok(());
        }
        let Some(shown) = self.last.take() else { return Ok(()) };
        let r = self.clear(d, &shown, TAB_BAR_STRIP);
        self.last = Some(shown);
        r
    }

    /// Presents `frame` the way `u` asks for.
    pub fn update<D: Display>(&mut self, d: &mut D, frame: &GrayFrame, u: Update) -> io::Result<Option<Refresh>> {
        match u {
            Update::None => Ok(None),
            Update::Quiet => self.present_quiet(d, frame),
            Update::Counted => self.present(d, frame, false),
            Update::TabSwitch => self.present_tab_switch(d, frame),
        }
    }

    /// Partial refresh of the changed rectangle that does not count toward the periodic
    /// full refresh (minute clock ticks, status changes), so an idle screen never flashes.
    pub fn present_quiet<D: Display>(&mut self, d: &mut D, frame: &GrayFrame) -> io::Result<Option<Refresh>> {
        match &self.last {
            None => self.present(d, frame, true),
            Some(prev) => match diff_rect(prev, frame) {
                None => Ok(None),
                Some(rect) => self.send(d, frame, rect, Refresh::Partial),
            },
        }
    }

    fn send<D: Display>(&mut self, d: &mut D, frame: &GrayFrame, rect: Rect, mode: Refresh) -> io::Result<Option<Refresh>> {
        self.settle();
        d.present(frame, rect, mode)?;
        self.remember(frame);
        Ok(Some(mode))
    }

    fn remember(&mut self, frame: &GrayFrame) {
        match &mut self.last {
            Some(prev) if prev.pixels.len() == frame.pixels.len() => prev.pixels.copy_from_slice(&frame.pixels),
            _ => self.last = Some(frame.clone()),
        }
    }
}

impl Drop for Presenter {
    /// The driver must not be left in the flashing mode.
    fn drop(&mut self) {
        self.settle();
    }
}
