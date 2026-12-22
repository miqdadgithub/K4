//! Home layouts: how the shell arranges apps and routes gestures between them.
use crate::app::{App, AppAction, Gesture, RenderCx};
use crate::clock::format_time;
use crate::weather::degrees;
use ink_ui::{draw_tab_bar, draw_top_bar, Icon, TabItem, TopBarModel, SCREEN_H, SCREEN_W, TAB_BAR_H, TOP_BAR_H};
use k4_platform::{Key, Rect};

/// Area between the top bar and the tab bar, where the selected app draws.
pub const CONTENT: Rect = Rect { x: 0, y: TOP_BAR_H, w: SCREEN_W, h: SCREEN_H - TOP_BAR_H - TAB_BAR_H };

/// Product name shown at the left of the top bar.
pub const PRODUCT_NAME: &str = "REVIVE";

/// Shown for the weather until there is any.
pub const NO_WEATHER: &str = "—";

fn tab_icon(app_id: &str) -> Icon {
    match app_id {
        "home" => Icon::Home,
        "books" => Icon::Books,
        "calendar" => Icon::Calendar,
        "tasks" => Icon::Tasks,
        "settings" => Icon::Settings,
        _ => Icon::More,
    }
}

pub trait HomeLayout {
    fn render(&mut self, cx: &mut RenderCx, apps: &mut [Box<dyn App>], selected_tab: usize);
    fn on_gesture(&mut self, g: Gesture, apps: &mut [Box<dyn App>], selected_tab: &mut usize) -> AppAction;
}

/// Mockup A: top bar, the selected app's page, and a bottom tab bar.
///
/// Focus model: the tab bar has focus by default. Left/Right switch tabs (wrapping) and
/// always return focus to the tab bar; Home goes to tab 0. On a tab whose app
/// `takes_focus()`, Down or Select move focus into the app's content; after that every
/// gesture goes to the app first. Back and Up return focus to the tab bar when the app
/// answers them with `AppAction::None`; Left/Right belong to the page and never switch tabs
/// from inside it. On a tab whose app does not take focus, Select is passed to the app as
/// `Tap(Select)`.
/// `Hold(Select)` is always passed to the current app, focused or not; apps with
/// hold-to-confirm actions must ignore it while unfocused.
/// An app answering `AppAction::SwitchTab(n)` loses focus and tab `n` is shown, counted
/// as a tab switch (the layout answers `Redraw`). A focused app that no longer
/// `takes_focus()` after a gesture (nothing left to select) loses focus.
#[derive(Default)]
pub struct TodayTabsLayout {
    focused: bool,
}

impl TodayTabsLayout {
    pub fn new() -> Self { Self::default() }
    pub fn focused(&self) -> bool { self.focused }

    /// Moves focus into `app` if it takes focus (coming back to a saved place).
    pub fn focus(&mut self, app: &mut dyn App) {
        if app.takes_focus() {
            self.focused = true;
            app.set_focused(true);
        }
    }

    /// Leaves an app that has nothing left to select (Home after its last task was ticked);
    /// true if it did.
    pub fn leave_empty(&mut self, app: &mut dyn App) -> bool {
        let empty = self.focused && !app.takes_focus();
        if empty {
            self.unfocus(app);
        }
        empty
    }

    fn unfocus(&mut self, app: &mut dyn App) -> AppAction {
        self.focused = false;
        app.set_focused(false);
        AppAction::Redraw
    }

    fn switch(&mut self, apps: &mut [Box<dyn App>], selected_tab: &mut usize, to: usize) -> AppAction {
        if self.focused {
            self.unfocus(apps[*selected_tab].as_mut());
        }
        *selected_tab = to;
        AppAction::Redraw
    }
}

impl HomeLayout for TodayTabsLayout {
    fn render(&mut self, cx: &mut RenderCx, apps: &mut [Box<dyn App>], selected_tab: usize) {
        let dark = cx.settings.text_darkness;
        // Home shows the time and the weather itself, larger.
        let home = apps.get(selected_tab).is_some_and(|a| a.id() == "home");
        let bar = TopBarModel {
            title: PRODUCT_NAME.into(),
            time: if home { String::new() } else { format_time(&cx.now, cx.settings.clock_24h) },
            weather: (!home).then(|| match cx.weather {
                Some(w) => (w.icon(&cx.now), degrees(w.temp_c, cx.settings.temp_unit)),
                None => (Icon::Cloud, NO_WEATHER.into()),
            }),
            wifi: cx.status.wifi,
            battery_pct: cx.status.battery_pct,
            charging: cx.status.charging,
        };
        draw_top_bar(cx.canvas, cx.fonts, &bar, dark);
        cx.canvas.fill_rect(CONTENT, 255);
        if let Some(app) = apps.get_mut(selected_tab) {
            app.render(cx, CONTENT);
        }
        let tabs: Vec<TabItem> =
            apps.iter().map(|a| TabItem { label: a.title().to_string(), icon: tab_icon(a.id()) }).collect();
        if !tabs.is_empty() {
            draw_tab_bar(cx.canvas, cx.fonts, &tabs, selected_tab, !self.focused, dark);
        }
    }

    fn on_gesture(&mut self, g: Gesture, apps: &mut [Box<dyn App>], selected_tab: &mut usize) -> AppAction {
        let action = match self.route(g, apps, selected_tab) {
            // An app asked for another tab ("+N more" on Home); one that does not exist is ignored.
            AppAction::SwitchTab(to) if to < apps.len() => self.switch(apps, selected_tab, to),
            AppAction::SwitchTab(_) => AppAction::None,
            a => a,
        };
        let left = apps.get_mut(*selected_tab).is_some_and(|app| self.leave_empty(app.as_mut()));
        match action {
            AppAction::None | AppAction::RedrawQuiet if left => AppAction::Redraw,
            a => a,
        }
    }
}

impl TodayTabsLayout {
    fn route(&mut self, g: Gesture, apps: &mut [Box<dyn App>], selected_tab: &mut usize) -> AppAction {
        let n = apps.len();
        if n == 0 {
            return AppAction::None;
        }
        if *selected_tab >= n {
            *selected_tab = 0;
        }
        // While focused, Left/Right are the page's alone (a day grid, covers, a choice).
        if self.focused && matches!(g, Gesture::Tap(Key::Left | Key::Right)) {
            return apps[*selected_tab].on_gesture(g);
        }
        // Back and Up go to the app first; `AppAction::None` means "not mine".
        let offered = self.focused && matches!(g, Gesture::Tap(Key::Back | Key::Up));
        if offered {
            let a = apps[*selected_tab].on_gesture(g);
            if a != AppAction::None {
                return a;
            }
        }
        match g {
            Gesture::Tap(Key::Left) => self.switch(apps, selected_tab, (*selected_tab + n - 1) % n),
            Gesture::Tap(Key::Right) => self.switch(apps, selected_tab, (*selected_tab + 1) % n),
            Gesture::Tap(Key::Home) | Gesture::Hold(Key::Home) => {
                if *selected_tab == 0 && !self.focused {
                    AppAction::None
                } else {
                    self.switch(apps, selected_tab, 0)
                }
            }
            _ if self.focused => {
                let app = &mut apps[*selected_tab];
                match g {
                    // Already offered above and answered `None`.
                    Gesture::Tap(Key::Back) | Gesture::Tap(Key::Up) => self.unfocus(app.as_mut()),
                    _ => app.on_gesture(g),
                }
            }
            Gesture::Tap(Key::Down) | Gesture::Tap(Key::Select) if apps[*selected_tab].takes_focus() => {
                self.focused = true;
                apps[*selected_tab].set_focused(true);
                AppAction::Redraw
            }
            Gesture::Tap(Key::Select) | Gesture::Hold(Key::Select) => apps[*selected_tab].on_gesture(g),
            _ => AppAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::Handoff;
    use crate::{LocalTime, Settings};
    use ink_ui::{Canvas, Fonts};
    use k4_platform::{DeviceStatus, Key, Rect, WifiState};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Test app that records the gestures it receives.
    struct Probe { id: String, focusable: bool, log: Rc<RefCell<Vec<(String, Gesture)>>>, reply: fn(Gesture) -> AppAction }
    impl App for Probe {
        fn id(&self) -> &str { &self.id }
        fn title(&self) -> &str { &self.id }
        fn render(&mut self, cx: &mut RenderCx, area: Rect) { cx.canvas.fill_rect(Rect { h: 10, ..area }, 128); }
        fn on_gesture(&mut self, g: Gesture) -> AppAction { self.log.borrow_mut().push((self.id.clone(), g)); (self.reply)(g) }
        fn takes_focus(&self) -> bool { self.focusable }
    }
    fn none(_: Gesture) -> AppAction { AppAction::None }
    fn launch(g: Gesture) -> AppAction { if g == Gesture::Tap(Key::Select) { AppAction::Handoff(Handoff::ReturnToStock) } else { AppAction::None } }
    fn redraw(_: Gesture) -> AppAction { AppAction::Redraw }
    /// Like More: handles its own moves, leaves Back/Left/Right to the layout.
    fn redraw_but_nav(g: Gesture) -> AppAction {
        match g {
            Gesture::Tap(Key::Back | Key::Left | Key::Right) => AppAction::None,
            _ => AppAction::Redraw,
        }
    }

    fn five(log: &Rc<RefCell<Vec<(String, Gesture)>>>) -> Vec<Box<dyn App>> {
        let mk = |id: &str, focusable, reply| Box::new(Probe { id: id.into(), focusable, log: log.clone(), reply }) as Box<dyn App>;
        vec![mk("home", false, none), mk("read", false, launch), mk("calendar", false, none), mk("tasks", false, none), mk("more", true, redraw_but_nav)]
    }

    #[test] fn tab_icons() {
        assert_eq!(tab_icon("books"), Icon::Books);
        assert_eq!(tab_icon("settings"), Icon::Settings);
        assert_eq!(tab_icon("calendar"), Icon::Calendar);
        assert_eq!(tab_icon("plugin"), Icon::More);
    }
    #[test] fn tabs_wrap_and_home_resets() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 0;
        l.on_gesture(Gesture::Tap(Key::Left), &mut apps, &mut sel); assert_eq!(sel, 4);
        l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); assert_eq!(sel, 0);
        l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); assert_eq!(sel, 2);
        l.on_gesture(Gesture::Tap(Key::Home), &mut apps, &mut sel); assert_eq!(sel, 0);
    }
    #[test] fn select_on_read_tab_launches_directly() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 1;
        assert!(matches!(l.on_gesture(Gesture::Tap(Key::Select), &mut apps, &mut sel), AppAction::Handoff(_)));
    }
    #[test] fn down_focuses_more_and_gestures_reach_it_until_back() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 4;
        l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel); assert!(l.focused()); assert!(log.borrow().is_empty());
        l.on_gesture(Gesture::Hold(Key::Select), &mut apps, &mut sel);
        assert_eq!(log.borrow().last(), Some(&("more".to_string(), Gesture::Hold(Key::Select))));
        l.on_gesture(Gesture::Tap(Key::Back), &mut apps, &mut sel); assert!(!l.focused());
        let n = log.borrow().len(); l.on_gesture(Gesture::Hold(Key::Down), &mut apps, &mut sel); assert_eq!(log.borrow().len(), n);
    }
    #[test] fn hold_select_reaches_unfocused_app() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 4;
        l.on_gesture(Gesture::Hold(Key::Select), &mut apps, &mut sel); assert!(!l.focused());
        assert_eq!(log.borrow().last(), Some(&("more".to_string(), Gesture::Hold(Key::Select))));
    }
    #[test] fn unfocusable_app_cannot_take_focus() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 0;
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel), AppAction::None); assert!(!l.focused());
    }
    #[test] fn left_right_never_leave_a_page() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 4;
        l.on_gesture(Gesture::Tap(Key::Select), &mut apps, &mut sel); assert!(l.focused());
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel), AppAction::None); assert_eq!(sel, 4); assert!(l.focused());
        l.on_gesture(Gesture::Tap(Key::Back), &mut apps, &mut sel); l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); assert_eq!(sel, 0);
    }
    #[test] fn back_goes_to_app_first() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 4;
        // An app that answers Back itself (closing an editor) keeps focus.
        apps[4] = Box::new(Probe { id: "more".into(), focusable: true, log: log.clone(), reply: redraw });
        l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel); assert!(l.focused());
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Back), &mut apps, &mut sel), AppAction::Redraw);
        assert!(l.focused());
        assert_eq!(log.borrow().last(), Some(&("more".to_string(), Gesture::Tap(Key::Back))));
        // An app answering None to Back gives focus back to the tab bar.
        apps[4] = Box::new(Probe { id: "more".into(), focusable: true, log: log.clone(), reply: redraw_but_nav });
        l.on_gesture(Gesture::Tap(Key::Back), &mut apps, &mut sel); assert!(!l.focused());
    }
    #[test] fn left_right_go_to_focused_app_first() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 4;
        apps[4] = Box::new(Probe { id: "more".into(), focusable: true, log: log.clone(), reply: redraw });
        l.on_gesture(Gesture::Tap(Key::Select), &mut apps, &mut sel); assert!(l.focused());
        l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); assert_eq!(sel, 4); assert!(l.focused());
        l.on_gesture(Gesture::Tap(Key::Left), &mut apps, &mut sel); assert_eq!(sel, 4); assert!(l.focused());
        assert_eq!(log.borrow().last(), Some(&("more".to_string(), Gesture::Tap(Key::Left))));
        // Unfocused, Left/Right never reach the app.
        apps[4] = Box::new(Probe { id: "more".into(), focusable: true, log: log.clone(), reply: redraw_but_nav });
        l.on_gesture(Gesture::Tap(Key::Back), &mut apps, &mut sel); assert!(!l.focused());
        let n = log.borrow().len();
        l.on_gesture(Gesture::Tap(Key::Left), &mut apps, &mut sel); assert_eq!(sel, 3); assert_eq!(log.borrow().len(), n);
    }
    /// Like the Today card's "+N more" row: Select asks for the Calendar tab.
    fn switch_to_calendar(g: Gesture) -> AppAction {
        match g {
            Gesture::Tap(Key::Select) => AppAction::SwitchTab(2),
            Gesture::Tap(Key::Down) => AppAction::SwitchTab(99),
            _ => AppAction::None,
        }
    }
    #[test] fn switch_tab_unfocuses_and_switches() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 0;
        apps[0] = Box::new(Probe { id: "home".into(), focusable: true, log: log.clone(), reply: switch_to_calendar });
        l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel); assert!(l.focused());
        // A tab that does not exist is ignored.
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel), AppAction::None);
        assert_eq!((sel, l.focused()), (0, true));
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Select), &mut apps, &mut sel), AppAction::Redraw);
        assert_eq!(sel, 2); assert!(!l.focused());
    }
    /// Focusable until it gets Select (like Today after ticking its only task).
    struct Emptying { left: bool }
    impl App for Emptying {
        fn id(&self) -> &str { "home" }
        fn title(&self) -> &str { "home" }
        fn render(&mut self, _cx: &mut RenderCx, _area: Rect) {}
        fn on_gesture(&mut self, g: Gesture) -> AppAction {
            if g == Gesture::Tap(Key::Select) { self.left = false; AppAction::Redraw } else { AppAction::None }
        }
        fn takes_focus(&self) -> bool { self.left }
    }
    #[test] fn app_with_nothing_left_to_select_loses_focus() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new(); let mut sel = 0;
        apps[0] = Box::new(Emptying { left: true });
        l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel); assert!(l.focused());
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Down), &mut apps, &mut sel), AppAction::None);
        assert!(l.focused());
        assert_eq!(l.on_gesture(Gesture::Tap(Key::Select), &mut apps, &mut sel), AppAction::Redraw);
        assert!(!l.focused());
        l.on_gesture(Gesture::Tap(Key::Right), &mut apps, &mut sel); assert_eq!(sel, 1);
    }
    #[test] fn empty_app_list_does_not_panic() {
        let mut apps: Vec<Box<dyn App>> = Vec::new(); let mut l = TodayTabsLayout::new(); let mut sel = 0;
        for k in [Key::Left, Key::Right, Key::Home, Key::Down, Key::Select] { l.on_gesture(Gesture::Tap(k), &mut apps, &mut sel); }
        let f = Fonts::embedded(); let mut c = Canvas::new(600, 800); let s = Settings::default();
        let st = DeviceStatus { battery_pct: 50, charging: false, wifi: WifiState::Off };
        let mut cx = RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: LocalTime { year: 1970, month: 1, day: 1, weekday: 4, hour: 0, minute: 0 }, status: &st, weather: None };
        l.render(&mut cx, &mut apps, 7);
    }
    #[test] fn render_draws_bars_and_selected_tab() {
        let log = Rc::new(RefCell::new(Vec::new())); let mut apps = five(&log); let mut l = TodayTabsLayout::new();
        let f = Fonts::embedded(); let mut c = Canvas::new(600, 800); let s = Settings::default();
        let st = DeviceStatus { battery_pct: 72, charging: false, wifi: WifiState::Connected };
        let mut cx = RenderCx { canvas: &mut c, fonts: &f, settings: &s, now: LocalTime { year: 2026, month: 12, day: 6, weekday: 0, hour: 14, minute: 32 }, status: &st, weather: None };
        l.render(&mut cx, &mut apps, 2);
        assert_eq!(c.frame.get(300, 43), 0); // top bar rule
        assert_eq!(c.frame.get(300, 44), 128); // app content starts right under the bar
        assert_eq!(c.frame.get(240 + 5, 795), 0); // Calendar cell is inverted
        assert_eq!(c.frame.get(5, 795), 255);
    }
}
