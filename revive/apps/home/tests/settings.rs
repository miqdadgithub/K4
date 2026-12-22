use ink_ui::{set_language, Canvas, Family, Fonts, Language};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, WifiState};
use revive_core::layout::CONTENT;
use revive_core::{load_settings, App, AppAction, AppManifest, Gesture, Handoff, LocalTime, LocationMode, Paths, Placement, Power, RenderCx, Settings, TempUnit};
use revive_home::agenda::Agenda;
use revive_home::settings_app::{SettingsApp, DISABLED, ENABLED, SAMPLE};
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
    for _ in 0..200 {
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
    a.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: s, now: SUNDAY, status: &st, weather: None }, CONTENT);
    c
}
fn detail(a: &mut SettingsApp, label: &str) -> Option<String> {
    a.rows(&status()).into_iter().find(|r| r.text == label).and_then(|r| r.detail)
}
/// Marks Revive as enabled (as on the Kindle while it runs).
fn enable(root: &TempRoot) -> PathBuf {
    let flag = root.paths().enabled_flag();
    fs::create_dir_all(flag.parent().unwrap()).unwrap();
    fs::write(&flag, "").unwrap();
    flag
}
/// The home shell on the Settings tab, focused (cursor on Your name).
fn settings_shell(root: &TempRoot, sys: System) -> Shell {
    let agenda = Agenda::load(&root.paths()).shared();
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda, &root.paths(), sys);
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.tab_titles()[shell.selected()], "Settings");
    shell.on_gesture(Gesture::Tap(Key::Down));
    assert!(shell.focused());
    shell
}
const TO_TEMPERATURE: [Key; 6] = [Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Right];
fn shell_tap(shell: &mut Shell, keys: &[Key]) -> AppAction {
    keys.iter().map(|&k| shell.on_gesture(Gesture::Tap(k))).last().unwrap()
}
/// Whether a message strip is under the Settings header: white at the left edge (where the
/// focused first row would be black) and text after the margin.
fn strip_has_ink(shell: &mut Shell) -> bool {
    shell.render();
    let (y0, f) = ((CONTENT.y + 52) as u32, &shell.canvas.frame);
    f.get(5, y0 + 18) == 255 && (y0 + 4..y0 + 32).any(|y| (22..400).any(|x| f.get(x, y) < 128))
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
            "Your name", "Language", "Font", "Text darkness", SAMPLE, "Location", "Not found yet", "Temperature", "Wi-Fi", "Clock", "Time zone",
            "Full refresh every", "Apps", "Restart Kindle", "Turn off", "Advanced", "About",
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
    // The choice is remembered: a wake must not turn Wi-Fi back on.
    assert!(!changed(tap(&mut a, Key::Left)).wifi_on_wake);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 0");
    assert_eq!(detail(&mut a, "Wi-Fi").as_deref(), Some("‹ Off ›"));
    // Left and Right switch too; the state is read once, then cached.
    assert!(changed(tap(&mut a, Key::Right)).wifi_on_wake);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 1");
    tap(&mut a, Key::Left);
    assert_eq!(log.borrow().last().unwrap(), "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 0");
    assert_eq!(log.borrow().iter().filter(|l| l.contains("lipc-get-prop")).count(), 1);
}

/// Wi-Fi off at first; two networks around, connected to whatever `cmConnect` named last.
fn wifi_system() -> (System, Log) {
    let log: Log = Default::default();
    let l = log.clone();
    let sys = System::new(Rc::new(move |_: &str, a: &[&str]| {
        l.borrow_mut().push(a.join(" "));
        let log = l.borrow();
        let last = |start: &str| log.iter().rev().find_map(|c| c.split_once(start).map(|(_, v)| v.to_string()));
        let net = |name: &str, secured: &str, signal: u8| format!("Hash Index: 0\n\tessid = \"{name}\"\n\tsecured = \"{secured}\"\n\tknown = \"no\"\n\tsignal = ({signal})\n");
        Ok(match *a.last().unwrap() {
            "wirelessEnable" => last("wirelessEnable ").unwrap_or("0".into()),
            "scanState" if log.iter().filter(|c| c.ends_with("scanState")).count() == 1 => "scanning".into(),
            "scanList" => net("Library", "no", 2) + &net("Home", "yes", 5),
            "currentEssid" => format!("Hash Index: 0\n\tessid = \"{}\"\n\tconnected = \"yes\"\n", last("cmConnect ").unwrap_or_default()),
            _ => String::new(),
        })
    }));
    (sys, log)
}

#[test]
fn choosing_a_network_and_typing_its_password() {
    let root = TempRoot::new("networks");
    let (sys, log) = wifi_system();
    let mut a = focused(&root, Settings { wifi_on_wake: false, ..Default::default() }, vec![], sys);
    go(&mut a, "Wi-Fi");
    assert!(changed(tap(&mut a, Key::Select)).wifi_on_wake, "it goes on first");
    assert_eq!(a.labels(), ["Looking for networks…"]);
    render(&mut a, &Settings::default());
    assert_eq!(tap(&mut a, Key::Select), AppAction::None);
    assert!(!a.tick(true));
    assert!(a.tick(true), "found: drawn again");
    assert_eq!(a.labels(), ["Home", "Library"]);
    assert_eq!(detail(&mut a, "Home").as_deref(), Some("Needs a password"));
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert!(a.editing());
    render(&mut a, &Settings::default());
    tap(&mut a, Key::Select);
    let typed = { tap(&mut a, Key::Menu); log.borrow().iter().find(|c| c.contains("psk")).cloned().unwrap() };
    assert!(typed.contains("essid = \"Home\"") && typed.contains("psk = \"q\""), "one small letter, as typed: {typed}");
    assert!(!a.editing());
    assert!(a.tick(true));
    assert_eq!(a.message(), Some("Connected to Home"));
    assert_eq!(detail(&mut a, "Home").as_deref(), Some("Connected"));
    // Back leaves the page; nothing asks the service any more.
    tap(&mut a, Key::Back);
    assert_eq!(a.selected_label(), "Wi-Fi");
    let asked = log.borrow().len();
    assert!(!a.tick(true));
    assert_eq!(log.borrow().len(), asked);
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
    // Coming back, the cursor starts on the top row: an immediate hold cannot restart.
    a.set_focused(true);
    assert_eq!(a.selected_label(), "Your name");
    assert_eq!(hold(&mut a), AppAction::None);
    // Also from an open sub-page.
    go(&mut a, "Advanced");
    tap(&mut a, Key::Select);
    a.set_focused(false);
    a.set_focused(true);
    assert_eq!(a.selected_label(), "Your name");
}

#[test]
fn each_change_is_handed_to_the_shell() {
    let root = TempRoot::new("change");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Text darkness");
    assert_eq!(changed(tap(&mut a, Key::Left)).text_darkness, 9);
    assert_eq!(detail(&mut a, "Text darkness").as_deref(), Some("‹ 9 ›"));
    go(&mut a, "Temperature");
    assert_eq!(changed(tap(&mut a, Key::Right)).temp_unit, TempUnit::F);
    go(&mut a, "Clock");
    assert!(!changed(tap(&mut a, Key::Left)).clock_24h);
    go(&mut a, "Full refresh every");
    assert_eq!(changed(tap(&mut a, Key::Right)).full_refresh_every, 12);
    assert_eq!(detail(&mut a, "Full refresh every").as_deref(), Some("‹ 12 updates ›"));
    // The shell is the only writer of settings.toml.
    assert!(!root.paths().settings().exists());
}

#[test]
fn shell_saves_changes_without_losing_newer_values() {
    let root = TempRoot::new("newer");
    let path = root.paths().settings();
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    // Found later (a background job): the Settings tab must build on it.
    let found = Settings { location_name: "Torino".into(), weather_lat: Some(45.1), weather_lon: Some(7.8), ..shell.settings().clone() };
    shell.set_settings(found).unwrap();
    assert_eq!(load_settings(&path).location_name, "Torino");
    // Temperature is five rows down (the sample and the place line are skipped).
    assert_eq!(shell_tap(&mut shell, &TO_TEMPERATURE), AppAction::Redraw);
    let s = shell.settings().clone();
    assert_eq!((s.temp_unit, s.location_name.as_str(), s.weather_lat, s.weather_lon), (TempUnit::F, "Torino", Some(45.1), Some(7.8)));
    assert_eq!(load_settings(&path), s);
    // Clock, two rows further: saved too, the place still there.
    shell_tap(&mut shell, &[Key::Down, Key::Down, Key::Left]);
    let saved = load_settings(&path);
    assert_eq!((saved.clock_24h, saved.temp_unit, saved.weather_lat), (false, TempUnit::F, Some(45.1)));
}

#[test]
fn failed_save_keeps_the_change_and_says_so() {
    let root = TempRoot::new("save-fails");
    // `var` is a file, so settings.toml cannot be written.
    fs::write(root.0.join("var"), "").unwrap();
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    assert!(!strip_has_ink(&mut shell));
    assert_eq!(shell_tap(&mut shell, &TO_TEMPERATURE), AppAction::Redraw);
    assert_eq!(shell.settings().temp_unit, TempUnit::F);
    assert!(strip_has_ink(&mut shell), "Could not save is shown");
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
    // Rows without choices keep Left/Right too (no tab switch from inside Settings).
    go(&mut a, "Restart Kindle");
    assert_eq!(tap(&mut a, Key::Right), AppAction::RedrawQuiet);
    assert_eq!(tap(&mut a, Key::Left), AppAction::RedrawQuiet);
    go(&mut a, "Advanced");
    tap(&mut a, Key::Select);
    assert_eq!(tap(&mut a, Key::Right), AppAction::RedrawQuiet);
    // Back and Up still leave.
    assert_eq!(tap(&mut a, Key::Back), AppAction::Redraw);
    for _ in 0..20 {
        tap(&mut a, Key::Up);
    }
    assert_eq!(tap(&mut a, Key::Up), AppAction::None);
    assert_eq!(tap(&mut a, Key::Back), AppAction::None);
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
    // Back asks, then cancels: no change.
    assert_eq!(tap(&mut a, Key::Back), AppAction::RedrawQuiet);
    render(&mut a, &Settings::default());
    assert_eq!(tap(&mut a, Key::Back), AppAction::Redraw);
    assert!(!a.editing());
    assert_eq!(a.settings().user_name, "");
    tap(&mut a, Key::Select);
    tap(&mut a, Key::Select);
    let s = changed(tap(&mut a, Key::Menu));
    assert_eq!(s.user_name, "Q");
    assert_eq!(detail(&mut a, "Your name").as_deref(), Some("Q"));
}

#[test]
fn location_mode_and_typed_city() {
    let root = TempRoot::new("location");
    let (sys, _) = fake_system(Some("1"));
    let s = Settings { location_name: "Torino".into(), weather_lat: Some(45.0705), weather_lon: Some(7.68682), ..Settings::default() };
    let mut a = focused(&root, s, vec![], sys);
    assert_eq!(detail(&mut a, "Location").as_deref(), Some("‹ Automatic ›"));
    assert!(a.labels().contains(&"Torino".to_string()), "{:?}", a.labels());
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
}

#[test]
fn a_time_zone_is_chosen_from_the_list() {
    let root = TempRoot::new("zone");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    assert_eq!(detail(&mut a, "Time zone").as_deref(), Some("Not set ›"));
    go(&mut a, "Time zone");
    tap(&mut a, Key::Select);
    go(&mut a, "Rome");
    assert_eq!(changed(tap(&mut a, Key::Select)).time_zone, "Europe/Rome");
    assert_eq!(a.selected_label(), "Time zone", "back on the main page");
    assert_eq!(detail(&mut a, "Time zone").as_deref(), Some("Rome ›"));
    // The list opens at the zone in use; Back keeps it.
    tap(&mut a, Key::Select);
    assert_eq!(a.selected_label(), "Rome");
    assert_eq!(detail(&mut a, "Rome").as_deref(), Some("Chosen"));
    tap(&mut a, Key::Down);
    tap(&mut a, Key::Back);
    assert_eq!(a.settings().time_zone, "Europe/Rome");
}

#[test]
fn darkness_change_redraws_the_sample_and_everything_else() {
    let root = TempRoot::new("dark");
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    for _ in 0..3 {
        shell.on_gesture(Gesture::Tap(Key::Down));
    }
    shell.render();
    let before = shell.canvas.frame.clone();
    assert_eq!(shell.on_gesture(Gesture::Tap(Key::Left)), AppAction::Redraw);
    assert_eq!(shell.settings().text_darkness, 9, "the shell draws with the new darkness");
    shell.render();
    let differs = |y0: i32, y1: i32| (y0..y1).any(|y| (0..600).any(|x| before.get(x, y as u32) != shell.canvas.frame.get(x, y as u32)));
    // The sample row sits under the Text darkness row: header 52, rows of 56.
    let sample_y = CONTENT.y + 52 + 4 * 56;
    assert!(differs(sample_y, sample_y + 56), "sample redrawn");
    assert!(differs(0, 44), "top bar redrawn too");
    assert_eq!(load_settings(&root.paths().settings()).text_darkness, 9);
}

// ---------------------------------------------------------------- sub-pages

#[test]
fn amazon_interface_needs_a_hold_in_advanced() {
    let root = TempRoot::new("amazon");
    enable(&root);
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Advanced");
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert_eq!(
        a.labels(),
        ["Start the Amazon interface (until restart)", "Revive comes back at the next restart", "Disable Revive", "Every restart then starts the Amazon interface", "Remote access", "Lets a computer with your key log in (SSH)"]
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
    let flag = enable(&root);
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
    // Undo from the Kindle: the row is now Enable Revive, also hold-only.
    assert_eq!(a.selected_label(), "Enable Revive");
    assert_eq!(a.labels()[3], "Every restart then starts Revive");
    tap(&mut a, Key::Select);
    assert!(!flag.exists(), "a tap does not enable");
    assert_eq!(hold(&mut a), AppAction::Redraw);
    assert!(flag.exists());
    assert_eq!(a.message(), Some(ENABLED));
    assert_eq!(a.selected_label(), "Disable Revive");
}

#[test]
fn remote_access_is_off_until_it_really_works() {
    let root = TempRoot::new("remote");
    let (sys, log) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Advanced");
    tap(&mut a, Key::Select);
    go(&mut a, "Remote access");
    assert_eq!(detail(&mut a, "Remote access").as_deref(), Some("Off"));
    assert_eq!(tap(&mut a, Key::Right), AppAction::RedrawQuiet, "only Select changes it");
    assert!(changed(tap(&mut a, Key::Select)).remote_access);
    assert!(log.borrow().last().unwrap().ends_with("bin/system.sh remote on"), "{:?}", log.borrow());
    assert!(!changed(tap(&mut a, Key::Select)).remote_access);
    assert!(log.borrow().last().unwrap().ends_with("bin/system.sh remote off"));

    // No key on the Kindle: the reason is shown and the setting stays off.
    let sys = System::new(Rc::new(|p: &str, _: &[&str]| Ok(if p == "/bin/sh" { "No key yet\n" } else { "1" }.into())));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Advanced");
    tap(&mut a, Key::Select);
    go(&mut a, "Remote access");
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert_eq!(a.message(), Some("No key yet"));
    assert!(!a.settings().remote_access);
}

#[test]
fn apps_page_lists_plugins_and_launches_them() {
    let root = TempRoot::new("apps");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![plugin("notes"), plugin("dice")], sys);
    assert_eq!(detail(&mut a, "Apps").as_deref(), Some("3 ›"));
    go(&mut a, "Apps");
    tap(&mut a, Key::Select);
    assert_eq!(a.labels(), ["Chess", "notes app", "dice app"]);
    tap(&mut a, Key::Down);
    tap(&mut a, Key::Down);
    assert_eq!(
        tap(&mut a, Key::Select),
        AppAction::Handoff(Handoff::LaunchExternal { program: "/mnt/us/dice/run.sh".into(), args: vec!["-x".into()], handles_power: false })
    );
    assert_eq!(hold(&mut a), AppAction::None);
    render(&mut a, &Settings::default());
    // No plugins: what Revive has itself.
    let mut a = focused(&root, Settings::default(), vec![], fake_system(Some("1")).0);
    go(&mut a, "Apps");
    tap(&mut a, Key::Select);
    assert_eq!(a.labels(), ["Chess"]);
    assert_eq!(tap(&mut a, Key::Select), AppAction::Chess);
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

/// A display that writes each update into the same log as the fake system's commands.
struct LogDisplay(Log);
impl Display for LogDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> {
        self.0.borrow_mut().push(format!("present {rect:?} {mode:?}"));
        Ok(())
    }
}

#[test]
fn shell_power_shows_a_clean_message_before_the_command() {
    let root = TempRoot::new("shell-power");
    let (sys, log) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    let mut d = LogDisplay(log.clone());
    let mut p = Presenter::new(8);
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    log.borrow_mut().clear();
    shell.power(&mut p, &mut d, Power::Restart).unwrap();
    let full = format!("present {:?} {:?}", Rect { x: 0, y: 0, w: 600, h: 800 }, Refresh::Full);
    assert_eq!(*log.borrow(), [full.clone(), "/sbin/shutdown -r now".to_string()], "message on screen first, then the command");
    // A full-screen message: no tab bar, text in the middle.
    assert_eq!(shell.canvas.frame.get(5, 795), 255);
    assert!((380..420).any(|y| (0..600).any(|x| shell.canvas.frame.get(x, y) < 128)));
    log.borrow_mut().clear();
    shell.power(&mut p, &mut d, Power::Off).unwrap();
    assert_eq!(*log.borrow(), [full, "/sbin/shutdown -h now".to_string()]);
}

#[test]
fn failed_power_command_is_shown_in_settings() {
    let root = TempRoot::new("shell-power-fails");
    let mut shell = settings_shell(&root, System::unavailable());
    let mut d = LogDisplay(Log::default());
    let mut p = Presenter::new(8);
    assert!(!strip_has_ink(&mut shell));
    assert!(shell.power(&mut p, &mut d, Power::Off).is_err());
    assert!(strip_has_ink(&mut shell), "Could not turn off is shown");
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

#[test]
fn a_city_that_was_not_found_says_so_on_the_place_row() {
    let root = TempRoot::new("not-found");
    let (sys, _) = fake_system(Some("1"));
    let s = Settings { location_mode: LocationMode::Manual, location_name: "Atlantis".into(), ..Settings::default() };
    let mut a = focused(&root, s.clone(), vec![], sys);
    assert!(a.labels().contains(&"Atlantis".to_string()), "{:?}", a.labels());
    a.location_not_found(Some("Atlantis"));
    assert!(a.labels().contains(&"Atlantis · not found".to_string()), "{:?}", a.labels());
    // Another city (or automatic location) is not marked.
    a.settings_changed(&Settings { location_name: "Torino".into(), ..s.clone() });
    assert!(a.labels().contains(&"Torino".to_string()), "{:?}", a.labels());
    a.settings_changed(&Settings { location_mode: LocationMode::Auto, ..s.clone() });
    assert!(a.labels().contains(&"Atlantis".to_string()), "{:?}", a.labels());
    a.settings_changed(&s);
    a.location_not_found(None);
    assert!(a.labels().contains(&"Atlantis".to_string()), "{:?}", a.labels());
}

#[test]
fn holding_left_or_right_repeats_only_where_it_moves() {
    let root = TempRoot::new("repeat");
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    assert!(shell.repeats(Key::Down) && shell.repeats(Key::Up) && shell.repeats(Key::RightNext));
    assert!(!shell.repeats(Key::Back) && !shell.repeats(Key::Menu));
    // On a settings row they change (and save) a value; on the tab bar they switch tabs.
    assert!(!shell.repeats(Key::Right));
    shell_tap(&mut shell, &[Key::Select]);
    assert!(shell.repeats(Key::Right), "along the keyboard's keys");
    shell_tap(&mut shell, &[Key::Back, Key::Back]);
    assert!(!shell.focused() && !shell.repeats(Key::Left));
    // The calendar's days.
    shell_tap(&mut shell, &[Key::Left, Key::Left, Key::Down]);
    assert_eq!(shell.tab_titles()[shell.selected()], "Calendar");
    assert!(shell.focused() && shell.repeats(Key::Left));
}

#[test]
fn language_and_font_change_every_screen_at_once() {
    let root = TempRoot::new("language");
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    let look = |shell: &mut Shell| {
        shell.render();
        shell.canvas.frame.pixels.clone()
    };
    let english = look(&mut shell);
    // Language: a list with each language in its own words. Italian is the second.
    shell_tap(&mut shell, &[Key::Down, Key::Select, Key::Down, Key::Select]);
    assert_eq!(shell.settings().language, Language::Italian);
    assert_eq!(shell.tab_titles(), ["Home", "Libri", "Calendario", "Attività", "Opzioni"]);
    let italian = look(&mut shell);
    assert!(italian != english);
    // The next row is the font; it goes around.
    shell_tap(&mut shell, &[Key::Down, Key::Left]);
    assert_eq!(shell.settings().font, Family::Terminal);
    assert!(look(&mut shell) != italian);
    let saved = load_settings(&root.paths().settings());
    assert_eq!((saved.language, saved.font), (Language::Italian, Family::Terminal));
    set_language(Language::English);
}

#[test]
fn arabic_starts_at_the_right_and_keys_point_where_they_go() {
    let root = TempRoot::new("arabic");
    let (sys, _) = fake_system(Some("1"));
    let mut shell = settings_shell(&root, sys);
    shell.set_settings(Settings { language: Language::Arabic, ..Settings::default() }).unwrap();
    shell.render();
    // The cursor row is black; its text starts at the right.
    let y0 = CONTENT.y + 52;
    let ink = |x0: u32, x1: u32| (y0 + 10..y0 + 50).any(|y| (x0..x1).any(|x| shell.canvas.frame.get(x, y as u32) > 128));
    assert!(ink(540, 580) && !ink(580, 600));
    // Home is the rightmost tab: Left goes to the next one.
    shell_tap(&mut shell, &[Key::Home, Key::Left]);
    assert_eq!(shell.selected(), 1);
    shell_tap(&mut shell, &[Key::Right, Key::Right]);
    assert_eq!(shell.selected(), 4);
    set_language(Language::English);
}

#[test]
fn japanese_needs_koreaders_letters() {
    let root = TempRoot::new("japanese");
    let (sys, _) = fake_system(Some("1"));
    let mut a = focused(&root, Settings::default(), vec![], sys);
    go(&mut a, "Language");
    tap(&mut a, Key::Select);
    go(&mut a, "日本語");
    render(&mut a, &Settings::default());
    assert_eq!(tap(&mut a, Key::Select), AppAction::Redraw);
    assert!(a.message().unwrap().starts_with("KOReader has the letters"));
    assert_eq!(a.settings().language, Language::English);
}
