use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, UpdateMode, WifiState};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::more::MoreApp;
use revive_home::read::ReadApp;
use revive_home::shell::{diff_rect, Presenter, Shell, CLEAR_SETTLE, TAB_BAR_STRIP};
use revive_home::today::TodayApp;
use std::path::PathBuf;

fn manifest(id: &str, placement: Placement) -> AppManifest {
    AppManifest {
        id: id.into(),
        name: format!("{id} app"),
        exec: PathBuf::from(format!("/mnt/us/{id}/run.sh")),
        args: vec!["-x".into()],
        icon: None,
        placement,
        handles_power: true,
    }
}
const SUNDAY: LocalTime = LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 };
const EPOCH: LocalTime = LocalTime { year: 1970, month: 1, day: 1, weekday: 4, hour: 0, minute: 0 };
/// An empty agenda: its files live in a temporary directory that these tests never write.
fn agenda() -> SharedAgenda {
    let root = std::env::temp_dir().join(format!("revive-home-apps-{}", std::process::id()));
    Agenda::load(&Paths::from_root(Some(&root))).shared()
}
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }

#[test]
fn hold_select_in_more_returns_to_stock() {
    let mut more = MoreApp::new(vec![]);
    more.set_focused(true);
    assert!(matches!(more.on_gesture(Gesture::Hold(Key::Select)), AppAction::Handoff(Handoff::ReturnToStock)));
}

#[test]
fn more_lists_plugins_then_return_item() {
    let mut more = MoreApp::new(vec![manifest("notes", Placement::More)]);
    assert_eq!(more.items(), vec!["notes app".to_string(), "Return to Amazon UI".to_string()]);
    more.set_focused(true);
    // On the plugin: tap launches it, hold does not return to stock.
    assert_eq!(more.on_gesture(Gesture::Hold(Key::Select)), AppAction::None);
    assert!(matches!(more.on_gesture(Gesture::Tap(Key::Select)), AppAction::Handoff(Handoff::LaunchExternal { .. })));
    assert_eq!(more.on_gesture(Gesture::Tap(Key::Up)), AppAction::None); // already at top
    assert_eq!(more.on_gesture(Gesture::Tap(Key::Down)), AppAction::Redraw);
    assert_eq!(more.on_gesture(Gesture::Tap(Key::Down)), AppAction::None); // already at bottom
    assert_eq!(more.on_gesture(Gesture::Tap(Key::Select)), AppAction::None); // tap only shows the hint
    assert_eq!(more.on_gesture(Gesture::Hold(Key::Select)), AppAction::Handoff(Handoff::ReturnToStock));
}

#[test]
fn read_tab_without_koreader_shows_message() {
    let mut read = ReadApp::new(None);
    assert_eq!(read.last_message(), None);
    assert!(matches!(read.on_gesture(Gesture::Tap(Key::Select)), AppAction::Redraw));
    assert_eq!(read.last_message(), Some("KOReader is not installed"));
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = status();
    read.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: SUNDAY, status: &st }, Rect { x: 0, y: 44, w: 600, h: 670 });
    assert!(c.frame.pixels.iter().any(|&p| p < 128), "message was drawn");
}

#[test]
fn read_tab_with_koreader_launches_it() {
    let mut read = ReadApp::new(Some(manifest("koreader", Placement::Tab)));
    assert_eq!(
        read.on_gesture(Gesture::Tap(Key::Select)),
        AppAction::Handoff(Handoff::LaunchExternal { program: "/mnt/us/koreader/run.sh".into(), args: vec!["-x".into()], handles_power: true })
    );
}

#[test]
fn today_renders_with_unset_clock() {
    let mut t = TodayApp::new(agenda());
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = DeviceStatus { battery_pct: 0, charging: false, wifi: WifiState::Off };
    t.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: EPOCH, status: &st }, Rect { x: 0, y: 44, w: 600, h: 670 });
    assert!(c.frame.pixels.iter().any(|&p| p < 128));
}

#[test]
fn shell_has_five_tabs_in_order_and_reads_koreader_manifest() {
    let mans = vec![manifest("koreader", Placement::More), manifest("notes", Placement::More)];
    let shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda());
    assert_eq!(shell.tab_titles(), vec!["Home", "Read", "Calendar", "Tasks", "More"]);
}

#[test]
fn shell_renders_today_and_clock_change_is_small() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    shell.render();
    let before = shell.canvas.frame.clone();
    assert_eq!(before.get(300, 43), 0);
    assert_eq!(before.get(5, 795), 0, "Home tab selected");
    shell.now = LocalTime { minute: 33, ..SUNDAY };
    shell.render();
    let r = diff_rect(&before, &shell.canvas.frame).expect("clock changed");
    assert!(r.y + r.h <= 200, "only the clock area changes: {r:?}");
}

#[test]
fn shell_tab_switch_reports_change() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    assert_eq!(shell.on_gesture(Gesture::Tap(Key::Right)), AppAction::Redraw);
    assert_eq!(shell.selected(), 1);
}

struct FakeDisplay(Vec<(Rect, Refresh)>);
impl Display for FakeDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> { self.0.push((rect, mode)); Ok(()) }
}

#[test]
fn presenter_partial_then_periodic_full() {
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(3);
    let mut f = GrayFrame::new(600, 800, 255);
    let full = Rect { x: 0, y: 0, w: 600, h: 800 };
    assert_eq!(p.present(&mut d, &f, false).unwrap(), Some(Refresh::Full)); // first frame
    assert_eq!(p.present(&mut d, &f, false).unwrap(), None); // nothing changed
    f.set(10, 20, 0);
    assert_eq!(p.present(&mut d, &f, false).unwrap(), Some(Refresh::Partial));
    f.set(11, 20, 0);
    assert_eq!(p.present(&mut d, &f, false).unwrap(), Some(Refresh::Partial));
    f.set(12, 20, 0);
    assert_eq!(p.present(&mut d, &f, false).unwrap(), Some(Refresh::Full));
    assert_eq!(p.present(&mut d, &f, true).unwrap(), Some(Refresh::Full)); // forced
    assert_eq!(d.0[0], (full, Refresh::Full));
    assert_eq!(d.0[1], (Rect { x: 10, y: 20, w: 1, h: 1 }, Refresh::Partial));
    assert_eq!(d.0[3], (full, Refresh::Full));
}

#[test]
fn quiet_updates_are_partial_and_do_not_count() {
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(2);
    let mut f = GrayFrame::new(600, 800, 255);
    p.present(&mut d, &f, false).unwrap();
    for i in 0..5 {
        f.set(i, 0, 0);
        assert_eq!(p.present_quiet(&mut d, &f).unwrap(), Some(Refresh::Partial));
    }
    assert_eq!(p.present_quiet(&mut d, &f).unwrap(), None);
    f.set(100, 100, 0);
    assert_eq!(p.present(&mut d, &f, false).unwrap(), Some(Refresh::Partial));
}

#[test]
fn hold_select_from_tab_bar_on_more_returns_to_stock() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.selected(), 4);
    assert_eq!(shell.on_gesture(Gesture::Hold(Key::Select)), AppAction::Handoff(Handoff::ReturnToStock));
}

#[test]
fn hold_select_from_tab_bar_with_plugins_does_not_launch_or_return() {
    let mans = vec![manifest("notes", Placement::More)];
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda());
    shell.on_gesture(Gesture::Tap(Key::Left));
    assert_eq!(shell.on_gesture(Gesture::Hold(Key::Select)), AppAction::None);
}

#[test]
fn tab_switches_are_partial_with_every_eighth_full() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(8);
    shell.render();
    assert_eq!(p.present(&mut d, &shell.canvas.frame, true).unwrap(), Some(Refresh::Full)); // first frame
    let mut modes = Vec::new();
    for _ in 0..8 {
        assert_eq!(shell.on_gesture(Gesture::Tap(Key::Right)), AppAction::Redraw);
        shell.render();
        modes.push(p.present(&mut d, &shell.canvas.frame, false).unwrap());
    }
    assert_eq!(&modes[..7], &[Some(Refresh::Partial); 7]);
    assert_eq!(modes[7], Some(Refresh::Full));
}

#[test]
fn tab_switch_flashes_only_the_tab_bar_and_eighth_is_full_screen() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(8);
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    let full = Rect { x: 0, y: 0, w: 600, h: 800 };
    assert_eq!(TAB_BAR_STRIP, Rect { x: 0, y: 714, w: 600, h: 86 });
    for i in 1..=8 {
        d.0.clear();
        let prev = shell.canvas.frame.clone();
        shell.on_gesture(Gesture::Tap(Key::Right));
        shell.render();
        let diff = diff_rect(&prev, &shell.canvas.frame).unwrap();
        p.present_tab_switch(&mut d, &shell.canvas.frame).unwrap();
        if i < 8 {
            assert_eq!(d.0, vec![(diff, Refresh::Partial), (TAB_BAR_STRIP, Refresh::Full)], "switch {i}");
        } else {
            assert_eq!(d.0, vec![(full, Refresh::Full)], "switch {i}");
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
enum Ev { Mode(UpdateMode), Show(Rect, Refresh), Wait(std::time::Duration) }
struct RecDisplay(std::rc::Rc<std::cell::RefCell<Vec<Ev>>>);
impl Display for RecDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> { self.0.borrow_mut().push(Ev::Show(rect, mode)); Ok(()) }
}

/// The clearing sequence: GC flash of `rect`, wait for the driver, back to GU.
fn clear(rect: Rect) -> Vec<Ev> {
    vec![Ev::Mode(UpdateMode::GrayClear), Ev::Show(rect, Refresh::Full), Ev::Wait(CLEAR_SETTLE), Ev::Mode(UpdateMode::GrayNoFlash)]
}

#[test]
fn clearing_refreshes_flash_gc_then_return_to_gray_no_flash() {
    use std::{cell::RefCell, rc::Rc};
    assert_eq!(CLEAR_SETTLE, std::time::Duration::from_millis(400));
    let log = Rc::new(RefCell::new(Vec::new()));
    let (modes, waits) = (log.clone(), log.clone());
    let mut d = RecDisplay(log.clone());
    let mut p = Presenter::with_modes(
        8,
        Box::new(move |m| modes.borrow_mut().push(Ev::Mode(m))),
        Box::new(move |t| waits.borrow_mut().push(Ev::Wait(t))),
    );
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda());
    let full = Rect { x: 0, y: 0, w: 600, h: 800 };
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    // Start-up: a real GC clear of the whole screen, then GU for the session.
    assert_eq!(log.borrow().clone(), clear(full));
    for i in 1..=8 {
        log.borrow_mut().clear();
        let prev = shell.canvas.frame.clone();
        shell.on_gesture(Gesture::Tap(Key::Right));
        shell.render();
        let diff = diff_rect(&prev, &shell.canvas.frame).unwrap();
        p.present_tab_switch(&mut d, &shell.canvas.frame).unwrap();
        let want = if i < 8 {
            // Partial without any mode write, then a GC flash of only the tab-bar strip.
            let mut v = vec![Ev::Show(diff, Refresh::Partial)];
            v.extend(clear(TAB_BAR_STRIP));
            v
        } else {
            clear(full)
        };
        assert_eq!(log.borrow().clone(), want, "update {i}");
    }
    // Counted partials and quiet (clock) updates never write the mode.
    log.borrow_mut().clear();
    shell.on_gesture(Gesture::Tap(Key::Down));
    shell.render();
    p.present(&mut d, &shell.canvas.frame, false).unwrap();
    shell.now = LocalTime { minute: 33, ..SUNDAY };
    shell.render();
    p.present_quiet(&mut d, &shell.canvas.frame).unwrap();
    assert!(log.borrow().iter().all(|e| matches!(e, Ev::Show(_, Refresh::Partial))), "{:?}", log.borrow());
    assert!(!log.borrow().is_empty());
    // An explicit full is a clear too.
    log.borrow_mut().clear();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    assert_eq!(log.borrow().clone(), clear(full));
}

#[test]
fn exit_restores_override_0_and_skip_1() {
    let dir = std::env::temp_dir().join(format!("revive-home-restore-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("override_upd_mode"), "2").unwrap();
    std::fs::write(dir.join("skip_buffers_equal"), "0").unwrap();
    k4_platform::restore_driver_defaults_at(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("override_upd_mode")).unwrap(), "0");
    assert_eq!(std::fs::read_to_string(dir.join("skip_buffers_equal")).unwrap(), "1");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn handoff_draws_a_message_as_partial_update() {
    let mans = vec![manifest("koreader", Placement::Tab)];
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda());
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(8);
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    let launch = Handoff::LaunchExternal { program: "/mnt/us/koreader/run.sh".into(), args: vec![], handles_power: true };
    assert_eq!(shell.handoff_message(&launch), "Opening koreader app\u{2026}");
    assert_eq!(shell.handoff_message(&Handoff::ReturnToStock), "Starting the Amazon UI\u{2026}");
    let before = shell.canvas.frame.clone();
    shell.announce_handoff(&mut p, &mut d, &launch).unwrap();
    assert_ne!(shell.canvas.frame.pixels, before.pixels);
    let (rect, mode) = *d.0.last().unwrap();
    assert_eq!(mode, Refresh::Partial);
    assert!(rect.y >= 44 && rect.y + rect.h <= 800 - 86, "message stays in the content area: {rect:?}");
    let n = d.0.len();
    shell.announce_handoff(&mut p, &mut d, &Handoff::ReturnToStock).unwrap();
    assert_eq!(d.0.len(), n + 1);
    assert_eq!(d.0[n].1, Refresh::Partial);
}
