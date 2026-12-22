use ink_ui::{Canvas, Fonts};
use k4_platform::{DeviceStatus, Display, GrayFrame, Key, Rect, Refresh, System, UpdateMode, WifiState};
use revive_core::{App, AppAction, AppManifest, Gesture, Handoff, LocalTime, Paths, Placement, RenderCx, Settings};
use revive_home::agenda::{Agenda, SharedAgenda};
use revive_home::books::Library;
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
    Agenda::load(&paths()).shared()
}
/// Paths under the same temporary directory; the shell tests never change settings.
fn paths() -> Paths {
    Paths::from_root(Some(&std::env::temp_dir().join(format!("revive-home-apps-{}", std::process::id()))))
}
fn status() -> DeviceStatus { DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected } }

#[test]
fn today_renders_with_unset_clock() {
    let mut t = TodayApp::new(agenda(), Library::new(PathBuf::from("/nonexistent/revive-documents"), None, std::rc::Rc::new(Fonts::embedded())).shared(), PathBuf::from("/nonexistent/revive-covers"));
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let s = Settings::default();
    let st = DeviceStatus { battery_pct: 0, charging: false, wifi: WifiState::Off };
    t.render(&mut RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: EPOCH, status: &st, weather: None }, Rect { x: 0, y: 44, w: 600, h: 670 });
    assert!(c.frame.pixels.iter().any(|&p| p < 128));
}

#[test]
fn shell_has_five_tabs_in_order() {
    let mans = vec![manifest("koreader", Placement::More), manifest("notes", Placement::More)];
    let shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda(), &paths(), System::unavailable());
    assert_eq!(shell.tab_titles(), vec!["Home", "Books", "Calendar", "Tasks", "Settings"]);
}

#[test]
fn shell_renders_today_and_clock_change_is_small() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda(), &paths(), System::unavailable());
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
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda(), &paths(), System::unavailable());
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
fn tab_switches_are_partial_with_every_eighth_full() {
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda(), &paths(), System::unavailable());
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
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda(), &paths(), System::unavailable());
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
        // The tab at once; the slow flash of the strip waits until the keys rest.
        assert_eq!(d.0, vec![if i < 8 { (diff, Refresh::Partial) } else { (full, Refresh::Full) }], "switch {i}");
        assert_eq!(p.has_ghost(), i < 8, "a full refresh leaves no ghost");
        if i == 2 || i == 8 {
            d.0.clear();
            p.wipe_ghost(&mut d).unwrap();
            p.wipe_ghost(&mut d).unwrap();
            assert_eq!(d.0, if i < 8 { vec![(TAB_BAR_STRIP, Refresh::Full)] } else { vec![] }, "one flash, however many switches");
            assert!(!p.has_ghost());
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
enum Ev { Mode(UpdateMode), Show(Rect, Refresh), Wait }
struct RecDisplay(std::rc::Rc<std::cell::RefCell<Vec<Ev>>>);
impl Display for RecDisplay {
    fn size(&self) -> (u32, u32) { (600, 800) }
    fn present(&mut self, _f: &GrayFrame, rect: Rect, mode: Refresh) -> std::io::Result<()> { self.0.borrow_mut().push(Ev::Show(rect, mode)); Ok(()) }
}

/// A GC flash of `rect`; and what comes before the next update: wait for the driver, back to GU.
fn clear(rect: Rect) -> Vec<Ev> {
    vec![Ev::Mode(UpdateMode::GrayClear), Ev::Show(rect, Refresh::Full)]
}
fn settled() -> Vec<Ev> {
    vec![Ev::Wait, Ev::Mode(UpdateMode::GrayNoFlash)]
}
/// A presenter whose mode writes and waits go to `log`.
fn logged(log: &std::rc::Rc<std::cell::RefCell<Vec<Ev>>>) -> Presenter {
    let (modes, waits) = (log.clone(), log.clone());
    Presenter::with_modes(
        8,
        Box::new(move |m| modes.borrow_mut().push(Ev::Mode(m))),
        Box::new(move |t| {
            assert!(t <= CLEAR_SETTLE);
            waits.borrow_mut().push(Ev::Wait)
        }),
    )
}

#[test]
fn a_clearing_refresh_returns_at_once_and_settles_later() {
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut d = RecDisplay(log.clone());
    let mut p = logged(&log);
    assert_eq!(p.settling(), None);
    let mut frame = GrayFrame::new(600, 800, 255);
    let full = Rect { x: 0, y: 0, w: 600, h: 800 };
    p.present(&mut d, &frame, true).unwrap();
    assert_eq!(log.take(), clear(full), "no wait: the main loop goes on reading keys");
    assert!(p.settling().is_some_and(|left| left <= CLEAR_SETTLE));
    p.settle();
    assert_eq!(log.take(), settled());
    assert_eq!(p.settling(), None);
    p.settle();
    assert!(log.take().is_empty(), "once");
    // An update sent too early waits first, so it does not flash.
    p.present(&mut d, &frame, true).unwrap();
    log.take();
    frame.set(3, 4, 0);
    p.present_quiet(&mut d, &frame).unwrap();
    assert_eq!(log.take(), [settled(), vec![Ev::Show(Rect { x: 3, y: 4, w: 1, h: 1 }, Refresh::Partial)]].concat());
    // Leaving right after a flash still puts the mode back.
    p.present(&mut d, &frame, true).unwrap();
    log.take();
    drop(p);
    assert_eq!(log.take(), settled());
}

#[test]
fn a_failed_clearing_refresh_puts_the_mode_back_at_once() {
    struct Broken;
    impl Display for Broken {
        fn size(&self) -> (u32, u32) { (600, 800) }
        fn present(&mut self, _f: &GrayFrame, _r: Rect, _m: Refresh) -> std::io::Result<()> { Err(std::io::Error::other("no panel")) }
    }
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut p = logged(&log);
    assert!(p.present(&mut Broken, &GrayFrame::new(600, 800, 255), true).is_err());
    assert_eq!(log.take(), [Ev::Mode(UpdateMode::GrayClear), Ev::Mode(UpdateMode::GrayNoFlash)]);
    assert_eq!(p.settling(), None);
}

#[test]
fn clearing_refreshes_flash_gc_then_return_to_gray_no_flash() {
    use std::{cell::RefCell, rc::Rc};
    assert_eq!(CLEAR_SETTLE, std::time::Duration::from_millis(400));
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut d = RecDisplay(log.clone());
    let mut p = logged(&log);
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], SUNDAY, status(), agenda(), &paths(), System::unavailable());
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
        p.wipe_ghost(&mut d).unwrap();
        let want = if i < 8 {
            // Partial in the session's mode, then a GC flash of only the tab-bar strip.
            [settled(), vec![Ev::Show(diff, Refresh::Partial)], clear(TAB_BAR_STRIP)].concat()
        } else {
            [settled(), clear(full)].concat()
        };
        assert_eq!(log.borrow().clone(), want, "update {i}");
    }
    // Counted partials and quiet (clock) updates never write the mode.
    p.settle();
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
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &mans, SUNDAY, status(), agenda(), &paths(), System::unavailable());
    let mut d = FakeDisplay(Vec::new());
    let mut p = Presenter::new(8);
    shell.render();
    p.present(&mut d, &shell.canvas.frame, true).unwrap();
    let launch = Handoff::LaunchExternal { program: "/mnt/us/koreader/run.sh".into(), args: vec![], handles_power: true };
    assert_eq!(shell.handoff_message(&launch), "Opening koreader app\u{2026}");
    assert_eq!(shell.handoff_message(&Handoff::ReturnToStock), "Starting the Amazon interface…");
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
