use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, WifiState};
use revive_core::layout::CONTENT;
use revive_core::{load_settings, App, AppAction, AppManifest, Gesture, Handoff, LocalTime, LocationMode, Paths, Placement, Power, RenderCx, Settings, TempUnit};
use revive_home::agenda::Agenda;
use revive_home::settings_app::{SettingsApp, DISABLED, SAMPLE};
use revive_home::shell::{Presenter, Shell};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// A fresh `REVIVE_ROOT`-style directory per test, removed on drop.
struct TempRoot(PathBuf);
impl TempRoot {
    fn new(name: &str) -> TempRoot {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-home-settings-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempRoot(p)
    }
    fn paths(&self) -> Paths { Paths::from_root(Some(&self.0)) }
}
impl Drop for TempRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

const SUNDAY: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }

type Log = Rc<RefCell<Vec<String>>>;

/// A system whose Wi-Fi reads `wifi` ("1"/"0"; `None`: lipc fails), recording every command.
fn fake_system(wifi: Option<&'static str>) -> (System, Log) {
    let log: Log = Default::default();
    let l = log.clone();
    let sys = System::new(Rc::new(move |p: &str, a: &[&str]| {
        l.borrow_mut().push(format!("{p} {}", a.join(" ")));
        match (p.ends_with("lipc-get-prop"), wifi) {
            (true, Some(v)) => Ok(v.to_string()),
            (true, None) => Err(std::io::Error::other("no lipc")),
            _ => Ok(String::new()),
        }
    }));
    (sys, log)
}

fn plugin(id: &str) -> AppManifest {
    AppManifest {
        id: id.into(),
        name: format!("{id} app"),
        exec: PathBuf::from(format!("/mnt/us/{id}/run.sh")),
        args: vec!["-x".into()],
        icon: None,
        placement: Placement::More,
        handles_power: false,
    }
}

fn focused(root: &TempRoot, settings: Settings, plugins: Vec<AppManifest>, sys: System) -> SettingsApp {
    let mut a = SettingsApp::new(settings, plugins, root.paths(), sys);
    a.set_focused(true);
    a
}
fn tap(a: &mut SettingsApp, k: Key) -> AppAction { a.on_gesture(Gesture::Tap(k)) }
fn hold(a: &mut SettingsApp) -> AppAction { a.on_gesture(Gesture::Hold(Key::Select)) }
/// Moves the cursor down to the row labelled `label`.
fn go(a: &mut SettingsApp, label: &str) {
    for _ in 0..30 {
        if a.selected_label() == label {
            return;
        }
        tap(a, Key::Down);
    }
    panic!("no row {label}; cursor on {}", a.selected_label());
}
fn render(a: &mut SettingsApp, s: &Settings) -> Canvas {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let st = status();
    a.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: s, now: SUNDAY, status: &st }, CONTENT);
    c
}
fn detail(a: &mut SettingsApp, label: &str) -> Option<String> {
    a.rows(&status()).into_iter().find(|r| r.text == label).and_then(|r| r.detail)
}
fn changed(action: AppAction) -> Settings {
    match action {
        AppAction::SettingsChanged(s) => s,
        a => panic!("expected SettingsChanged, got {a:?}"),
    }
}

// ---------------------------------------------------------------- brief tests

#[test]
fn rows_in_order() {
    let root = TempRoot::new("rows");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    assert_eq!(
        a.labels(),
        [
            "Your name", "Location", "Not found yet", "Temperature", "Wi-Fi", "Clock", "Text darkness", SAMPLE, "Full refresh every", "Apps",
            "Restart Kindle", "Turn off", "Advanced", "About",
        ]
    );
    assert_eq!(a.selected_label(), "Your name");
    render(&mut a, &Settings::default());
}

#[test]
fn wifi_toggle_calls_lipc() {
    let root = TempRoot::new("wifi");
    let (sys, log) = fake_system(Some("1\n"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    assert_eq!(detail(&mut a, "Wi-Fi").as_deref(), Some("‹ On ›"));
    go(&mut a, "Wi-Fi");
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 0");
    assert_eq!(detail(&mut a, "Wi-Fi").as_deref(), Some("‹ Off ›"));
    // Left and Right switch too; the state is read once, then cached.
    tap(&mut a, Key::Right);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 1");
    tap(&mut a, Key::Left);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 0");
    assert_eq!(log.borrow().iter().filter(|l| l.contains("lipc-get-prop")).count(), 1);
    // The Wi-Fi switch is not a settings-file change.
    assert!(!root.paths().settings().exists());
}

#[test]
fn wifi_unknown_when_lipc_fails() {
    let root = TempRoot::new("wifi-unknown");
    let (sys, _) = fake_system(None);
    let mut a = focused(&root, Settings::default(), vec![], sys);
    assert_eq!(detail(&mut a, "Wi-Fi").as_deref(), Some("Unknown"));
    render(&mut a, &Settings::default());
}

#[test]
fn restart_and_turn_off_need_a_hold() {
    let root = TempRoot::new("power");
    let (sys, log) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Restart Kindle");
    assert!(!matches!(tap(&mut a, Key::Select), AppAction::Power(_)));
    assert!(a.message().unwrap().contains("Hold Select"), "a tap only says how");
    assert_eq!(hold(&mut a), AppAction::Power(Power::Restart));
    go(&mut a, "Turn off");
    assert!(!matches!(tap(&mut a, Key::Select), AppAction::Power(_)));
    assert_eq!(hold(&mut a), AppAction::Power(Power::Off));
    // The app itself never runs shutdown; holds on other rows do nothing.
    assert!(log.borrow().iter().all(|l| !l.contains("shutdown")));
    tap(&mut a, Key::Up);
    tap(&mut a, Key::Up);
    assert_eq!(hold(&mut a), AppAction::None);
    // Unfocused (cursor not shown), a hold from the tab bar does nothing.
    go(&mut a, "Restart Kindle");
    a.set_focused(false);
    assert_eq!(hold(&mut a), AppAction::None);
}

#[test]
fn settings_file_updated_after_each_change() {
    let root = TempRoot::new("save");
    let path = root.paths().settings();
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Temperature");
    let s = changed(tap(&mut a, Key::Right));
    assert_eq!((s.temp_unit, load_settings(&path).temp_unit), (TempUnit::F, TempUnit::F));
    go(&mut a, "Clock");
    changed(tap(&mut a, Key::Left));
    assert!(!load_settings(&path).clock_24h);
    go(&mut a, "Text darkness");
    changed(tap(&mut a, Key::Left));
    assert_eq!(load_settings(&path).text_darkness, 8);
    assert_eq!(detail(&mut a, "Text darkness").as_deref(), Some("‹ 8 ›"));
    go(&mut a, "Full refresh every");
    changed(tap(&mut a, Key::Right));
    assert_eq!(load_settings(&path).full_refresh_every, 12);
    assert_eq!(detail(&mut a, "Full refresh every").as_deref(), Some("‹ 12 updates ›"));
    assert_eq!(load_settings(&path), *a.settings());
}

#[test]
fn choices_stop_at_their_ends_without_leaving_the_tab() {
    let root = TempRoot::new("ends");
    let (sys, _) = fake_system(Some("1"));
    let s = Settings { text_darkness: 10, full_refresh_every: 5, ..Settings::default() };
    let mut a = focused(&root, s, vec![], sys);
    go(&mut a, "Text darkness");
    // At 10, Right is still the row's (not a tab switch) and changes nothing.
    assert_eq!(tap(&mut a, Key::Right), AppAction::RedrawQuiet);
    assert_eq!(a.settings().text_darkness, 10);
    for _ in 0..12 {
        tap(&mut a, Key::Left);
    }
    assert_eq!(a.settings().text_darkness, 0);
    // An odd value from the file steps to the nearest choice.
    go(&mut a, "Full refresh every");
    assert_eq!(changed(tap(&mut a, Key::Left)).full_refresh_every, 4);
    assert_eq!(tap(&mut a, Key::Left), AppAction::RedrawQuiet);
    // Rows without choices leave Left/Right to the layout.
    go(&mut a, "Restart Kindle");
    assert_eq!(tap(&mut a, Key::Right), AppAction::None);
}

#[test]
fn name_is_typed_with_the_keyboard() {
    let root = TempRoot::new("name");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    assert_eq!(detail(&mut a, "Your name").as_deref(), Some("Not set"));
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert!(a.editing());
    render(&mut a, &Settings::default());
    assert_eq!(tap(&mut a, Key::Select), AppAction::RedrawQuiet); // types 'q'
    // Back cancels: nothing saved.
    assert_eq!(tap(&mut a, Key::Back), AppAction::Redraw);
    assert!(!a.editing());
    assert!(!root.paths().settings().exists());
    tap(&mut a, Key::Select);
    tap(&mut a, Key::Select);
    let s = changed(tap(&mut a, Key::Menu));
    assert_eq!(s.user_name, "q");
    assert_eq!(load_settings(&root.paths().settings()).user_name, "q");
    assert_eq!(detail(&mut a, "Your name").as_deref(), Some("q"));
}

#[test]
fn location_mode_and_typed_city() {
    let root = TempRoot::new("location");
    let (sys, _) = fake_system(Some("1"));
    let s = Settings { location_name: "Torino".into(), weather_lat: Some(45.0705), weather_lon: Some(7.68682), ..Settings::default() };
    let mut a = focused(&root, s, vec![], sys);
    assert_eq!(detail(&mut a, "Location").as_deref(), Some("‹ Automatic ›"));
    assert!(a.labels().contains(&"Torino · 45.07, 7.69".to_string()), "{:?}", a.labels());
    go(&mut a, "Location");
    assert_eq!(changed(tap(&mut a, Key::Right)).location_mode, LocationMode::Manual);
    assert_eq!(detail(&mut a, "Location").as_deref(), Some("‹ Manual ›"));
    assert_eq!(changed(tap(&mut a, Key::Left)).location_mode, LocationMode::Auto);
    // Select types a city: it becomes the manual place and its old coordinates go.
    tap(&mut a, Key::Select);
    assert!(a.editing());
    tap(&mut a, Key::Select); // 'q'
    let s = changed(tap(&mut a, Key::Menu));
    assert_eq!((s.location_mode, s.location_name.as_str(), s.weather_lat), (LocationMode::Manual, "Torinoq", None));
    assert_eq!(load_settings(&root.paths().settings()).location_name, "Torinoq");
}

#[test]
fn darkness_change_redraws_the_sample_and_everything_else() {
    let root = TempRoot::new("dark");
    let (sys, _) = fake_system(Some("1"));
    let agenda = Agenda::load(&root.paths()).shared();
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda, &root.paths(), sys);
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.tab_titles()[shell.selected()], "Settings");
    shell.on_gesture(Gesture::Tap(Key::Down));
    assert!(shell.focused());
    for _ in 0..5 {
        shell.on_gesture(Gesture::Tap(Key::Down));
    }
    shell.render();
    let before = shell.canvas.frame.clone();
    assert_eq!(shell.on_gesture(Gesture::Tap(Key::Left)), AppAction::Redraw);
    assert_eq!(shell.settings.text_darkness, 8, "the shell draws with the new darkness");
    shell.render();
    let differs = |y0: i32, y1: i32| (y0..y1).any(|y| (0..600).any(|x| before.get(x, y as u32) != shell.canvas.frame.get(x, y as u32)));
    // The sample row sits under the Text darkness row: header 52, rows of 56.
    let sample_y = CONTENT.y + 52 + 7 * 56;
    assert!(differs(sample_y, sample_y + 56), "sample redrawn");
    assert!(differs(0, 44), "top bar redrawn too");
    assert_eq!(load_settings(&root.paths().settings()).text_darkness, 8);
}

// ---------------------------------------------------------------- sub-pages

#[test]
fn amazon_interface_needs_a_hold_in_advanced() {
    let root = TempRoot::new("amazon");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Advanced");
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert_eq!(
        a.labels(),
        ["Start the Amazon interface (until restart)", "Revive comes back at the next restart", "Disable Revive", "Every restart then starts the Amazon interface"]
    );
    assert!(!matches!(tap(&mut a, Key::Select), AppAction::Handoff(_)));
    assert_eq!(hold(&mut a), AppAction::Handoff(Handoff::ReturnToStock));
    render(&mut a, &Settings::default());
    // Back returns to the main list on the Advanced row; Back again is the layout's.
    assert_eq!(tap(&mut a, Key::Back), AppAction::Redraw);
    assert_eq!(a.selected_label(), "Advanced");
    assert_eq!(tap(&mut a, Key::Back), AppAction::None);
    // Right opens it too, Left comes back.
    tap(&mut a, Key::Right);
    assert_eq!(a.labels()[2], "Disable Revive");
    assert_eq!(tap(&mut a, Key::Left), AppAction::Redraw);
    assert_eq!(a.selected_label(), "Advanced");
}

#[test]
fn disable_revive_removes_the_enabled_flag() {
    let root = TempRoot::new("disable");
    let flag = root.paths().enabled_flag();
    fs::create_dir_all(flag.parent().unwrap()).unwrap();
    fs::write(&flag, "").unwrap();
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Advanced");
    tap(&mut a, Key::Select);
    tap(&mut a, Key::Down);
    assert_eq!(a.selected_label(), "Disable Revive");
    tap(&mut a, Key::Select);
    assert!(flag.exists(), "a tap does not disable");
    assert_eq!(hold(&mut a), AppAction::Redraw);
    assert!(!flag.exists());
    assert_eq!(a.message(), Some(DISABLED));
    // Already off: still fine.
    assert_eq!(hold(&mut a), AppAction::Redraw);
    assert_eq!(a.message(), Some(DISABLED));
}

#[test]
fn apps_page_lists_plugins_and_launches_them() {
    let root = TempRoot::new("apps");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![plugin("notes"), plugin("chess")], sys);
    assert_eq!(detail(&mut a, "Apps").as_deref(), Some("2 ›"));
    go(&mut a, "Apps");
    tap(&mut a, Key::Select);
    assert_eq!(a.labels(), ["notes app", "chess app"]);
    tap(&mut a, Key::Down);
    assert_eq!(
        tap(&mut a, Key::Select),
        AppAction::Handoff(Handoff::LaunchExternal { program: "/mnt/us/chess/run.sh".into(), args: vec!["-x".into()], handles_power: false })
    );
    assert_eq!(hold(&mut a), AppAction::None);
    render(&mut a, &Settings::default());
    // No plugins: a note, nothing to launch.
    let mut a = focused(&root, Settings::default(), vec![], fake_system(Some("1")).0);
    go(&mut a, "Apps");
    tap(&mut a, Key::Select);
    assert_eq!(a.labels(), ["No apps installed"]);
    assert_eq!(tap(&mut a, Key::Select), AppAction::None);
    render(&mut a, &Settings::default());
}

#[test]
fn about_shows_version_battery_and_free_space() {
    let root = TempRoot::new("about");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    let about = detail(&mut a, "About").unwrap();
    assert!(about.starts_with(&format!("Revive {} · 72 % · ", env!("CARGO_PKG_VERSION"))), "{about}");
    assert!(about.ends_with(" free"), "{about}");
    // The last rows scroll into view.
    go(&mut a, "About");
    render(&mut a, &Settings::default());
}

#[test]
fn long_name_and_corrupt_values_render() {
    let root = TempRoot::new("long");
    let (sys, _) = fake_system(Some("garbage"));
    let s = Settings { user_name: "Alex ".repeat(30), location_mode: LocationMode::Manual, ..Settings::default() };
    let mut a = focused(&root, s.clone(), vec![], sys);
    let c = render(&mut a, &s);
    for y in CONTENT.y..CONTENT.y + CONTENT.h {
        for x in 600 - 14..600 {
            assert!(c.frame.get(x, y as u32) == 255 || y < CONTENT.y + 52 + 56, "ink at {x},{y}");
        }
    }
    assert_eq!(detail(&mut a, "Wi-Fi").as_deref(), Some("Unknown"));
}

// ---------------------------------------------------------------- shell

struct FakeDisplay(Vec<(Rect, Refresh)>);
impl Display for FakeDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> { self.0.push((rect, mode)); Ok(()) }
}

#[test]
fn shell_power_draws_a_clean_message_then_runs_the_command() {
    let root = TempRoot::new("shell-power");
    let (sys, log) = fake_system(Some("1"));
    let agenda = Agenda::load(&root.paths()).shared();
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda, &root.paths(), sys);
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(8);
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    shell.power(&mut p, &mut d, Power::Restart).unwrap();
    assert_eq!(d.0.last(), Some(&(Rect { x: 0, y: 0, w: 600, h: 800 }, Refresh::Full)));
    assert_eq!(log.borrow().last().unwrap(), "/sbin/shutdown -r now");
    // A full-screen message: no tab bar, text in the middle.
    assert_eq!(shell.canvas.frame.get(5, 795), 255);
    assert!((380..420).any(|y| (0..600).any(|x| shell.canvas.frame.get(x, y) < 128)));
    shell.power(&mut p, &mut d, Power::Off).unwrap();
    assert_eq!(log.borrow().last().unwrap(), "/sbin/shutdown -h now");
    // A failing command is reported.
    let mut shell =
        Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), Agenda::load(&root.paths()).shared(), &root.paths(), System::unavailable());
    assert!(shell.power(&mut p, &mut d, Power::Off).is_err());
}

#[test]
fn hold_select_from_the_tab_bar_on_settings_does_nothing() {
    let root = TempRoot::new("shell-hold");
    let (sys, log) = fake_system(Some("1"));
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[plugin("notes")], SUNDAY, status(), Agenda::load(&root.paths()).shared(), &root.paths(), sys);
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.on_gesture(Gesture::Hold(Key::Select)), AppAction::None);
    assert!(log.borrow().iter().all(|l| !l.contains("set-prop") && !l.contains("shutdown")));
}
