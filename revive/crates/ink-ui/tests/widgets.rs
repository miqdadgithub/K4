use ink_ui::{draw_card, draw_tab_bar, draw_top_bar, top_bar_title_max_x, Canvas, Fonts, Icon, TabItem, TopBarModel};
use k4_platform::{Rect, WifiState};

fn model(title: &str) -> TopBarModel {
    TopBarModel {
        title: title.into(),
        time: "14:32".into(),
        weather: Some((Icon::Cloud, "4°".into())),
        wifi: WifiState::Connected,
        battery_pct: 72,
        charging: false,
    }
}

fn tabs5() -> Vec<TabItem> {
    [("Home", Icon::Home), ("Books", Icon::Books), ("Calendar", Icon::Calendar), ("Tasks", Icon::Tasks), ("Settings", Icon::Settings)]
        .into_iter()
        .map(|(l, icon)| TabItem { label: l.into(), icon })
        .collect()
}

#[test]
fn top_bar_has_rule_at_bottom() {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let r = draw_top_bar(&mut c, &f, &model("REVIVE"), 6);
    assert_eq!(r, Rect { x: 0, y: 0, w: 600, h: 44 });
    assert_eq!(c.frame.get(300, 43), 0);
    assert_eq!(c.frame.get(300, 44), 255);
}

#[test]
fn selected_tab_is_inverted() {
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    draw_tab_bar(&mut c, &f, &tabs5(), 0, true, 6);
    assert_eq!(c.frame.get(5, 800 - 5), 0);
    assert_eq!(c.frame.get(600 - 5, 800 - 5), 255);
    // The cursor is in the page: only a line on top.
    let mut c = Canvas::new(600, 800);
    draw_tab_bar(&mut c, &f, &tabs5(), 0, false, 6);
    assert_eq!(c.frame.get(5, 800 - 5), 255);
    assert_eq!((c.frame.get(5, 800 - 86 + 4), c.frame.get(600 - 5, 800 - 86 + 4)), (0, 255));
}

#[test]
fn long_title_does_not_hit_status_icons() {
    let f = Fonts::embedded();
    let m = model("REVIVE REVIVE REVIVE REVIVE REVIVE REVIVE");
    let mut c = Canvas::new(600, 800);
    draw_top_bar(&mut c, &f, &m, 6);
    let x = top_bar_title_max_x(&f, &m);
    for y in 4..40 {
        for xx in x + 1..x + 16 {
            assert_eq!(c.frame.get(xx as u32, y), 255, "pixel {xx},{y}");
        }
    }
}

#[test]
fn card_inner_rect() {
    let mut c = Canvas::new(600, 800);
    assert_eq!(draw_card(&mut c, Rect { x: 22, y: 100, w: 556, h: 200 }), Rect { x: 42, y: 116, w: 516, h: 168 });
}

#[test]
fn battery_fill_grows_with_percentage() {
    let f = Fonts::embedded();
    let dark = |pct: u8| {
        let mut c = Canvas::new(600, 800);
        let mut m = model("REVIVE");
        m.battery_pct = pct;
        m.weather = None;
        draw_top_bar(&mut c, &f, &m, 6);
        (0..44u32).flat_map(|y| (500..600u32).map(move |x| (x, y))).filter(|&(x, y)| c.frame.get(x, y) < 128).count()
    };
    assert!(dark(100) > dark(50) && dark(50) > dark(0));
}

#[test]
fn icons_draw_something_and_stay_in_bounds() {
    let all = [Icon::Home, Icon::Books, Icon::Settings, Icon::Calendar, Icon::Tasks, Icon::More, Icon::Wifi, Icon::WifiOff, Icon::Battery, Icon::Charging, Icon::Cloud, Icon::Sun, Icon::Rain, Icon::Snow, Icon::Fog, Icon::Thunder, Icon::Folder, Icon::Clock];
    for icon in all {
        let mut c = Canvas::new(100, 100);
        ink_ui::draw_icon(&mut c, icon, Rect { x: 30, y: 30, w: 28, h: 28 }, 0);
        let mut n = 0;
        for y in 0..100 {
            for x in 0..100 {
                if c.frame.get(x, y) < 255 {
                    n += 1;
                    assert!((29..=59).contains(&x) && (29..=59).contains(&y), "{icon:?} drew outside at {x},{y}");
                }
            }
        }
        assert!(n > 20, "{icon:?} drew too little");
    }
}

#[test]
fn keyboard_draw_stays_in_area() {
    use ink_ui::{Keyboard, KEYBOARD_H};
    let f = Fonts::embedded();
    let mut c = Canvas::new(600, 800);
    let area = Rect { x: 0, y: 300, w: 600, h: KEYBOARD_H };
    Keyboard::new(&"long ".repeat(30)).draw(&mut c, &f, area, 8);
    for y in (0..300).chain(300 + KEYBOARD_H..800) {
        for x in 0..600 {
            assert_eq!(c.frame.get(x, y as u32), 255, "pixel {x},{y}");
        }
    }
    let dark = (300..300 + KEYBOARD_H as u32).any(|y| (0..600).any(|x| c.frame.get(x, y) < 128));
    assert!(dark);
}

#[test]
fn keyboard_cursor_move_changes_only_the_two_keys() {
    use ink_ui::{Keyboard, KEYBOARD_H};
    use k4_platform::Key;
    let f = Fonts::embedded();
    let area = Rect { x: 0, y: 300, w: 600, h: KEYBOARD_H };
    let mut k = Keyboard::new("Dentist");
    let mut a = Canvas::new(600, 800);
    k.draw(&mut a, &f, area, 8);
    k.on_key(Key::Right);
    let mut b = Canvas::new(600, 800);
    k.draw(&mut b, &f, area, 8);
    let (r0, r1) = (k.key_rect(area, 1, 0), k.key_rect(area, 1, 1));
    let inside = |r: Rect, x: i32, y: i32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    let mut diff = 0;
    for y in 0..800u32 {
        for x in 0..600u32 {
            if a.frame.get(x, y) != b.frame.get(x, y) {
                diff += 1;
                assert!(inside(r0, x as i32, y as i32) || inside(r1, x as i32, y as i32), "pixel {x},{y}");
            }
        }
    }
    assert!(diff > 0);
}
