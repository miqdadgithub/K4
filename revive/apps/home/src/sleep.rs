//! Sleep, wake and shutdown. revive-session turns powerd's events into signals: SIGUSR1
//! (the Kindle goes to sleep), SIGUSR2 (it wakes, or a shutdown was given up) and SIGHUP
//! (powerd is about to restart or turn it off). `Sleeper` draws what each one needs and
//! keeps the keys away from the tabs until the Kindle is awake again.
use ink_ui::{Canvas, Fonts, TextStyle, Weight, MARGIN, SCREEN_H, SCREEN_W};
use k4_platform::{DeviceStatus, Display, GrayFrame, Rect, System};
use revive_cal::Date;
use revive_core::covers::decode_png;
use revive_core::layout::PRODUCT_NAME;
use revive_core::{format_date, format_time, AppAction, Gesture, LocalTime};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::agenda::when;
use crate::shell::{Presenter, Shell};
use crate::weather_task::WeatherTask;

/// The white strip at the bottom of the sleep screen, its 2 px rule included.
pub const STRIP_H: i32 = 72;
/// What the next event adds to it.
pub const NEXT_H: i32 = 32;
/// Wallpaper files bigger than this are not read.
const MAX_WALLPAPER_BYTES: u64 = 2 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSignal {
    Sleep,
    Wake,
    Shutdown,
}

impl PowerSignal {
    /// SIGUSR1, SIGUSR2 and SIGHUP; anything else is `None`.
    pub fn from_signal(sig: i32) -> Option<PowerSignal> {
        match sig {
            libc::SIGUSR1 => Some(PowerSignal::Sleep),
            libc::SIGUSR2 => Some(PowerSignal::Wake),
            libc::SIGHUP => Some(PowerSignal::Shutdown),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerState {
    Awake,
    Sleeping,
    /// The shutdown screen is up; a wake goes back to where the Kindle was.
    ShuttingDown { was_sleeping: bool },
}

pub struct Sleeper {
    state: PowerState,
    wallpapers: PathBuf,
    /// Turns Wi-Fi on after a wake.
    system: System,
}

impl Sleeper {
    pub fn new(wallpapers: PathBuf, system: System) -> Sleeper {
        Sleeper { state: PowerState::Awake, wallpapers, system }
    }

    pub fn state(&self) -> PowerState {
        self.state
    }

    /// Only while awake do keys act, the clock and status redraw and background work runs.
    pub fn awake(&self) -> bool {
        self.state == PowerState::Awake
    }

    /// Draws home's first frame into `shell.canvas`: the current tab, or the sleep screen
    /// when powerd is already in its screensaver (home started while the Kindle sleeps). A
    /// state that cannot be read counts as awake.
    pub fn first_frame(&mut self, shell: &mut Shell) {
        match self.system.screen_saver() {
            Ok(true) => self.sleep(shell),
            Ok(false) => shell.render(),
            Err(e) => {
                eprintln!("home: cannot read powerd's state: {e}");
                shell.render();
            }
        }
    }

    /// `shell.on_gesture` while awake; otherwise the gesture is dropped.
    pub fn on_gesture(&self, shell: &mut Shell, g: Gesture) -> AppAction {
        if self.awake() {
            shell.on_gesture(g)
        } else {
            AppAction::None
        }
    }

    /// Draws what `sig` needs as one clean full refresh, with `now` and `status` read just
    /// now. Nothing is drawn for a sleep while asleep or a wake while awake. Only a wake from
    /// sleep, after its screen, lets the weather fetch at once and, with `wifi_on_wake`,
    /// turns Wi-Fi on; a shutdown given up goes back to where the Kindle was.
    #[allow(clippy::too_many_arguments)]
    pub fn handle<D: Display>(
        &mut self,
        sig: PowerSignal,
        shell: &mut Shell,
        presenter: &mut Presenter,
        d: &mut D,
        weather: &mut WeatherTask,
        now: LocalTime,
        status: DeviceStatus,
    ) -> io::Result<()> {
        let was = self.state;
        if matches!((sig, was), (PowerSignal::Sleep, PowerState::Sleeping) | (PowerSignal::Wake, PowerState::Awake)) {
            return Ok(());
        }
        shell.set_now(now);
        shell.status = status;
        match sig {
            PowerSignal::Sleep => self.sleep(shell),
            // powerd gave up a shutdown it began while the Kindle slept.
            PowerSignal::Wake if was == (PowerState::ShuttingDown { was_sleeping: true }) => self.sleep(shell),
            PowerSignal::Wake => {
                self.state = PowerState::Awake;
                shell.render();
            }
            PowerSignal::Shutdown => {
                self.state = PowerState::ShuttingDown { was_sleeping: matches!(was, PowerState::Sleeping | PowerState::ShuttingDown { was_sleeping: true }) };
                let dark = shell.settings().text_darkness;
                draw_shutdown_screen(&mut shell.canvas, &shell.fonts, dark);
            }
        }
        let shown = presenter.present(d, &shell.canvas.frame, true).map(drop);
        if sig == PowerSignal::Wake && was == PowerState::Sleeping {
            weather.woke();
            if shell.settings().wifi_on_wake {
                self.wifi_on();
            }
        }
        shown
    }

    fn sleep(&mut self, shell: &mut Shell) {
        self.state = PowerState::Sleeping;
        let wallpaper = wallpaper_for(&self.wallpapers, &shell.now).and_then(|p| match load_wallpaper(&p) {
            Ok(w) => Some(w),
            Err(e) => {
                eprintln!("home: wallpaper {}: {e}", p.display());
                None
            }
        });
        let (now, h24, dark, battery) = (shell.now, shell.settings().clock_24h, shell.settings().text_darkness, shell.status.battery_pct);
        let next = shell.agenda.borrow().next(&now).map(|o| format!("{}   {}", when(&o, h24), o.summary));
        draw_sleep_screen(&mut shell.canvas, &shell.fonts, wallpaper.as_ref(), &now, h24, battery, next.as_deref(), dark);
    }

    fn wifi_on(&self) {
        match self.system.wifi_enabled() {
            Ok(true) => {}
            Ok(false) => {
                if let Err(e) = self.system.set_wifi(true) {
                    eprintln!("home: cannot turn Wi-Fi on after waking: {e}");
                }
            }
            Err(e) => eprintln!("home: cannot read the Wi-Fi switch after waking: {e}"),
        }
    }
}

/// `Sleeping · 21:14 · 89 %`.
pub fn strip_text(now: &LocalTime, h24: bool, battery_pct: u8) -> String {
    format!("Sleeping \u{b7} {} \u{b7} {battery_pct} %", format_time(now, h24))
}

/// Today's PNG in `dir` (any case of `.png`): the next one in name order each day.
pub fn wallpaper_for(dir: &Path, now: &LocalTime) -> Option<PathBuf> {
    let mut all: Vec<PathBuf> =
        fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))).collect();
    if all.is_empty() {
        return None;
    }
    all.sort();
    let day = Date::new(now.year, now.month, now.day).map_or(0, |d| d.days_since_epoch());
    Some(all.swap_remove(day.rem_euclid(all.len() as i64) as usize))
}

/// A wallpaper as a 600×800 frame: a PNG of at most 2 MB and 600×800, made grey and
/// centred on white.
pub fn load_wallpaper(path: &Path) -> Result<GrayFrame, String> {
    let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_WALLPAPER_BYTES {
        return Err(format!("{len} bytes is over 2 MB"));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("not a PNG".into());
    }
    let (w, h, grey) = decode_png(&bytes, (SCREEN_W * SCREEN_H) as u64)?;
    if w > SCREEN_W as u32 || h > SCREEN_H as u32 || grey.len() != w as usize * h as usize {
        return Err(format!("{w}\u{d7}{h} does not fit 600\u{d7}800"));
    }
    let mut c = Canvas::new(SCREEN_W as u32, SCREEN_H as u32);
    c.blit(&GrayFrame { width: w, height: h, pixels: grey }, (SCREEN_W - w as i32) / 2, (SCREEN_H - h as i32) / 2);
    Ok(c.frame)
}

/// `text` centred across the screen.
fn centred(c: &mut Canvas, f: &Fonts, style: &TextStyle, baseline: i32, text: &str, dark: u8) {
    let max_w = SCREEN_W - 2 * MARGIN;
    let w = f.measure(style, text).min(max_w);
    f.draw_fit(c, style, (SCREEN_W - w) / 2, baseline, max_w, text, dark);
}

/// The sleep screen: the wallpaper (or the wordmark and the date) above a white strip with
/// the next event of the coming week, if any, and below it
/// `REVIVE` on the left and `Sleeping · 21:14 · 89 %` on the right.
#[allow(clippy::too_many_arguments)]
pub fn draw_sleep_screen(c: &mut Canvas, f: &Fonts, wallpaper: Option<&GrayFrame>, now: &LocalTime, h24: bool, battery_pct: u8, next: Option<&str>, dark: u8) {
    let screen = Rect { x: 0, y: 0, w: SCREEN_W, h: SCREEN_H };
    c.fill_rect(screen, 255);
    match wallpaper {
        Some(w) => c.blit(w, 0, 0),
        None => {
            centred(c, f, &TextStyle { weight: Weight::Bold, size: 84.0, grey: 0 }, 356, PRODUCT_NAME, dark);
            c.fill_rect(Rect { x: (SCREEN_W - 64) / 2, y: 388, w: 64, h: 3 }, 0);
            centred(c, f, &TextStyle { weight: Weight::Regular, size: 26.0, grey: 0 }, 442, &format_date(now), dark);
        }
    }
    let top = SCREEN_H - STRIP_H - if next.is_some() { NEXT_H } else { 0 };
    c.fill_rect(Rect { x: 0, y: top, w: SCREEN_W, h: SCREEN_H - top }, 255);
    c.hline(0, top, SCREEN_W, 2, 0);
    if let Some(next) = next {
        let style = TextStyle { weight: Weight::Bold, size: 22.0, grey: 0 };
        f.draw_fit(c, &style, MARGIN, top + 36, SCREEN_W - 2 * MARGIN, next, dark);
    }
    let baseline = SCREEN_H - STRIP_H + 2 + (STRIP_H - 2) / 2 + 8;
    let title = f.draw(c, &TextStyle { weight: Weight::Bold, size: 22.0, grey: 0 }, MARGIN, baseline, PRODUCT_NAME, dark);
    let style = TextStyle { weight: Weight::Bold, size: 18.0, grey: 0 };
    let text = strip_text(now, h24, battery_pct);
    let max_w = SCREEN_W - 2 * MARGIN - title - 24;
    let w = f.measure(&style, &text).min(max_w);
    f.draw_fit(c, &style, SCREEN_W - MARGIN - w, baseline, max_w, &text, dark);
    c.mark_dirty(screen);
}

/// powerd is about to restart or turn the Kindle off (it does not say which).
pub fn draw_shutdown_screen(c: &mut Canvas, f: &Fonts, dark: u8) {
    let screen = Rect { x: 0, y: 0, w: SCREEN_W, h: SCREEN_H };
    c.fill_rect(screen, 255);
    centred(c, f, &TextStyle { weight: Weight::Bold, size: 32.0, grey: 0 }, SCREEN_H / 2 + 11, "Shutting down\u{2026}", dark);
    centred(c, f, &TextStyle { weight: Weight::Bold, size: 20.0, grey: 0 }, SCREEN_H / 2 + 60, PRODUCT_NAME, dark);
    c.mark_dirty(screen);
}
