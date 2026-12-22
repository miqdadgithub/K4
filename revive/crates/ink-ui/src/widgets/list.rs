//! Scrolling list of rows with an optional checkbox and right-aligned detail.
use crate::text::{TextStyle, Weight};
use crate::widgets::{draw_icon, Icon, MARGIN, MUTED};
use crate::{fill, Canvas, Fonts};
use k4_platform::Rect;

pub const ROW_H: i32 = 56;
const PAD: i32 = MARGIN;
const BOX: i32 = 22;
const BOX_GAP: i32 = 14;
const ICON: i32 = 26;
const ICON_GAP: i32 = 14;
const DETAIL_GAP: i32 = 8;
const TEXT_SIZE: f32 = 24.0;
const DETAIL_SIZE: f32 = 20.0;
const NOTE_SIZE: f32 = 19.0;
/// Heading rows: a 2 px rule this far below the row top, then a small bold uppercase label.
const HEADING_RULE_Y: i32 = 18;
const HEADING_SIZE: f32 = 16.0;

/// How a row is drawn. A line goes between two items, or a note and the item after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowStyle {
    #[default]
    Item,
    /// A section label ("DONE"): 2 px rule above, bold 16 px uppercase, black.
    Heading,
    /// A remark, smaller than an item and close under the one before it ("No tasks").
    Note,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListRow {
    pub text: String,
    /// Right-aligned, e.g. "14:00".
    pub detail: Option<String>,
    pub checkbox: Option<bool>,
    /// Drawn at the left, like the checkbox (a folder).
    pub icon: Option<Icon>,
    pub muted: bool,
    pub style: RowStyle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListView {
    pub selected: usize,
    pub top: usize,
}

impl ListView {
    /// Moves the selection by `delta`, clamped to `0..len` (no wrap).
    pub fn move_by(&mut self, delta: i32, len: usize) {
        self.selected = Self::clamped(self.selected, delta as i64, len);
    }

    /// Moves the selection by `delta` pages of `visible` rows, clamped.
    pub fn page(&mut self, delta: i32, len: usize, visible: usize) {
        self.selected = Self::clamped(self.selected, delta as i64 * visible as i64, len);
    }

    fn clamped(sel: usize, by: i64, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        (sel as i64 + by).clamp(0, len as i64 - 1) as usize
    }

    /// How many whole rows fit in `area`.
    pub fn visible(area: Rect) -> usize {
        (area.h.max(0) / ROW_H).max(1) as usize
    }

    /// `hint`, after `Page 2 of 3` when `len` rows need more than one page.
    pub fn page_hint(&self, len: usize, visible: usize, hint: &str) -> String {
        if len <= visible {
            return hint.into();
        }
        let page = fill("Page {1} of {2}", &[&(self.selected.min(len - 1) / visible + 1), &len.div_ceil(visible)]);
        if hint.is_empty() { page } else { format!("{page} · {hint}") }
    }

    /// Whole pages at a time: every key past the edge would otherwise move (and redraw)
    /// the whole list, which e-paper does slowly.
    pub fn draw(&mut self, c: &mut Canvas, f: &Fonts, area: Rect, rows: &[ListRow], focused: bool, darkness: u8) {
        c.fill_rect(area, 255);
        if rows.is_empty() || area.w <= 0 || area.h < ROW_H {
            return;
        }
        let visible = Self::visible(area);
        self.selected = self.selected.min(rows.len() - 1);
        self.top = self.selected / visible * visible;
        let text_style = |grey| TextStyle { weight: Weight::Regular, size: TEXT_SIZE, grey };
        let detail_style = |grey| TextStyle { weight: Weight::Regular, size: DETAIL_SIZE, grey };
        for (n, row) in rows.iter().enumerate().skip(self.top).take(visible) {
            let r = Rect { x: area.x, y: area.y + (n - self.top) as i32 * ROW_H, w: area.w, h: ROW_H };
            if row.style == RowStyle::Heading {
                c.fill_rect(Rect { x: r.x + PAD, y: r.y + HEADING_RULE_Y, w: r.w - 2 * PAD, h: 2 }, 0);
                let hs = TextStyle { weight: Weight::Bold, size: HEADING_SIZE, grey: 0 };
                f.draw_fit(c, &hs, r.x + PAD, r.y + HEADING_RULE_Y + 26, r.w - 2 * PAD, &row.text.to_uppercase(), darkness);
                continue;
            }
            let inverted = focused && n == self.selected;
            let ink = if inverted {
                255
            } else if row.muted {
                MUTED
            } else {
                0
            };
            if inverted {
                c.fill_rect(r, 0);
            } else if n + 1 < self.top + visible && rows.get(n + 1).is_some_and(|next| next.style == RowStyle::Item) {
                c.hline(r.x + PAD, r.y + ROW_H - 1, r.w - 2 * PAD, 1, 200);
            }
            let mut x = r.x + PAD;
            if let Some(done) = row.checkbox {
                let b = Rect { x, y: r.y + (ROW_H - BOX) / 2, w: BOX, h: BOX };
                c.stroke_rect(b, 2, ink);
                if done {
                    c.fill_rect(Rect { x: b.x + 6, y: b.y + 6, w: BOX - 12, h: BOX - 12 }, ink);
                }
                x += BOX + BOX_GAP;
            }
            if let Some(icon) = row.icon {
                draw_icon(c, icon, Rect { x, y: r.y + (ROW_H - ICON) / 2, w: ICON, h: ICON }, ink);
                x += ICON + ICON_GAP;
            }
            let mut right = r.x + r.w - PAD;
            if let Some(d) = &row.detail {
                let ds = detail_style(ink);
                // Cut with `…` where it would squeeze the text under 2/5 of the row.
                let (room, tw) = (right - x, f.measure(&text_style(ink), &row.text));
                let w = f.measure(&ds, d).min(room - tw.min(room * 2 / 5) - DETAIL_GAP).max(0);
                f.draw_fit(c, &ds, right - w, r.y + 35, w, d, darkness);
                right -= w + DETAIL_GAP;
            }
            let (style, baseline) = match row.style {
                RowStyle::Note => (TextStyle { size: NOTE_SIZE, ..text_style(ink) }, 28),
                _ => (text_style(ink), 37),
            };
            f.draw_fit(c, &style, x, r.y + baseline, right - x, &row.text, darkness);
        }
        c.mark_dirty(area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::Icon;

    fn row(t: &str) -> ListRow {
        ListRow { text: t.into(), ..Default::default() }
    }

    fn setup() -> (Canvas, Fonts) {
        (Canvas::new(600, 800), Fonts::embedded())
    }

    const AREA: Rect = Rect { x: 0, y: 44, w: 600, h: 300 };

    #[test]
    fn list_scrolls_to_keep_selection_visible() {
        let (mut c, f) = setup();
        let mut v = ListView::default();
        let rows: Vec<ListRow> = (0..12).map(|i| row(&format!("Event {i}"))).collect();
        v.move_by(11, 12);
        v.draw(&mut c, &f, AREA, &rows, true, 8);
        assert!(v.top > 0 && v.selected == 11);
        assert_eq!(v.top, 10, "the third page of five rows");
        assert_eq!(v.page_hint(12, 5, "Menu"), "Page 3 of 3 · Menu");
        assert_eq!(v.page_hint(4, 5, "Menu"), "Menu");
        // Moving back up scrolls up again.
        v.move_by(-11, 12);
        v.draw(&mut c, &f, AREA, &rows, true, 8);
        assert_eq!(v.top, 0);
    }

    #[test]
    fn list_move_is_clamped() {
        let mut v = ListView::default();
        v.move_by(-3, 5);
        assert_eq!(v.selected, 0);
        v.move_by(10, 5);
        assert_eq!(v.selected, 4);
        v.move_by(1, 0);
        assert_eq!(v.selected, 0);
    }

    #[test]
    fn page_moves_by_visible_rows_clamped() {
        let mut v = ListView::default();
        v.page(1, 12, 5);
        assert_eq!(v.selected, 5);
        v.page(1, 12, 5);
        v.page(1, 12, 5);
        assert_eq!(v.selected, 11);
        v.page(-1, 12, 5);
        assert_eq!(v.selected, 6);
        v.page(-5, 12, 5);
        assert_eq!(v.selected, 0);
    }

    #[test]
    fn selected_row_inverted_only_when_focused() {
        let (mut c, f) = setup();
        let rows = vec![row("One"), row("Two")];
        ListView { selected: 1, top: 0 }.draw(&mut c, &f, AREA, &rows, true, 8);
        assert_eq!(c.frame.get(3, (AREA.y + ROW_H + 3) as u32), 0);
        assert_eq!(c.frame.get(3, (AREA.y + 3) as u32), 255);
        let (mut c, f) = setup();
        ListView { selected: 1, top: 0 }.draw(&mut c, &f, AREA, &rows, false, 8);
        assert_eq!(c.frame.get(3, (AREA.y + ROW_H + 3) as u32), 255);
    }

    #[test]
    fn long_row_text_stays_left_of_detail() {
        let (mut c, f) = setup();
        let mut r = row(&"w".repeat(120));
        r.detail = Some("14:00".into());
        ListView::default().draw(&mut c, &f, AREA, &[r], false, 8);
        let ds = TextStyle { weight: Weight::Regular, size: DETAIL_SIZE, grey: 0 };
        let detail_left = AREA.w - PAD - f.measure(&ds, "14:00");
        let (mut text_ink, mut detail_ink) = (false, false);
        for y in AREA.y..AREA.y + ROW_H - 2 {
            for x in 0..AREA.w {
                let dark = c.frame.get(x as u32, y as u32) < 200;
                if x >= detail_left - DETAIL_GAP && x < detail_left {
                    assert!(!dark, "ink in the gap at ({x},{y})");
                }
                text_ink |= dark && x < detail_left - DETAIL_GAP;
                detail_ink |= dark && x >= detail_left;
            }
        }
        assert!(text_ink && detail_ink);
    }

    #[test]
    fn long_detail_is_cut_and_leaves_room_for_the_text() {
        let (mut c, f) = setup();
        let mut r = row("Your name");
        r.detail = Some("Alex ".repeat(30));
        ListView::default().draw(&mut c, &f, AREA, &[r], false, 8);
        let ink = |x0: i32, x1: i32| (AREA.y..AREA.y + ROW_H - 2).any(|y| (x0..x1).any(|x| c.frame.get(x as u32, y as u32) < 200));
        assert!(ink(PAD, PAD + 60), "the label is still drawn");
        assert!(!ink(0, PAD) && !ink(AREA.w - PAD, AREA.w), "nothing in the side padding");
        // A short label leaves a long value more than half the row.
        let (mut c, f) = setup();
        let mut r = row("About");
        r.detail = Some("Revive 0.1.0 · 72 % · 312.4 GB free".into());
        ListView::default().draw(&mut c, &f, AREA, &[r.clone()], false, 8);
        let mut whole = Canvas::new(600, 800);
        let ds = TextStyle { weight: Weight::Regular, size: DETAIL_SIZE, grey: 0 };
        let w = f.measure(&ds, r.detail.as_deref().unwrap());
        assert!(w > AREA.w / 2);
        f.draw(&mut whole, &ds, AREA.w - PAD - w, AREA.y + 35, r.detail.as_deref().unwrap(), 8);
        for x in AREA.w - PAD - w..AREA.w - PAD {
            for y in AREA.y..AREA.y + ROW_H - 2 {
                assert_eq!(c.frame.get(x as u32, y as u32), whole.frame.get(x as u32, y as u32), "value not cut at {x},{y}");
            }
        }
    }

    #[test]
    fn checkbox_and_muted_rows() {
        let (mut c, f) = setup();
        let rows = vec![
            ListRow { text: "Open".into(), checkbox: Some(false), ..Default::default() },
            ListRow { text: "Done".into(), checkbox: Some(true), muted: true, ..Default::default() },
        ];
        ListView::default().draw(&mut c, &f, AREA, &rows, false, 8);
        // Box border at the left of both rows; centre filled only on the checked row.
        let cy0 = (AREA.y + ROW_H / 2) as u32;
        let cy1 = cy0 + ROW_H as u32;
        assert_eq!(c.frame.get(PAD as u32, cy0), 0);
        assert_eq!(c.frame.get(PAD as u32 + 11, cy0), 255);
        assert_eq!(c.frame.get(PAD as u32 + 11, cy1), MUTED);
    }

    #[test]
    fn icon_rows_draw_the_icon_and_move_the_text_right() {
        let (mut c, f) = setup();
        let rows = vec![ListRow { text: "Want to Read".into(), icon: Some(Icon::Folder), ..Default::default() }, row("Want to Read")];
        ListView::default().draw(&mut c, &f, AREA, &rows, false, 8);
        let ink = |x0: i32, x1: i32, row: i32| {
            (AREA.y + row * ROW_H..AREA.y + (row + 1) * ROW_H - 2).any(|y| (x0..x1).any(|x| c.frame.get(x as u32, y as u32) < 128))
        };
        assert!(ink(PAD, PAD + ICON, 0), "the icon");
        assert!(!ink(PAD + ICON, PAD + ICON + ICON_GAP, 0), "a gap after the icon");
        assert!(ink(PAD + ICON + ICON_GAP, AREA.w, 0), "then the text");
        assert!(ink(PAD, PAD + 10, 1), "without an icon the text starts at the edge");
    }

    #[test]
    fn heading_and_note_rows_look_different() {
        let (mut c, f) = setup();
        let rows = vec![
            ListRow { text: "No tasks".into(), style: RowStyle::Note, ..Default::default() },
            ListRow { text: "Done".into(), style: RowStyle::Heading, ..Default::default() },
            row("Item"),
            row("Last"),
        ];
        ListView::default().draw(&mut c, &f, AREA, &rows, false, 8);
        let line = |y: i32| (PAD..AREA.w - PAD).all(|x| c.frame.get(x as u32, y as u32) < 255);
        // A line only between two items: not at a heading, not after the last row.
        assert!(!line(AREA.y + ROW_H - 1));
        assert!(!line(AREA.y + 2 * ROW_H - 1));
        assert!(line(AREA.y + 3 * ROW_H - 1));
        assert!(!line(AREA.y + 4 * ROW_H - 1));
        // A 2 px black rule above the heading label.
        let rule = AREA.y + ROW_H + HEADING_RULE_Y;
        assert!((PAD..AREA.w - PAD).all(|x| c.frame.get(x as u32, rule as u32) == 0 && c.frame.get(x as u32, rule as u32 + 1) == 0));
    }

    #[test]
    fn empty_list_draws_nothing_and_does_not_panic() {
        let (mut c, f) = setup();
        ListView::default().draw(&mut c, &f, AREA, &[], true, 8);
        ListView { selected: 9, top: 9 }.draw(&mut c, &f, AREA, &[row("a")], true, 8);
        ListView::default().draw(&mut c, &f, Rect { x: 0, y: 44, w: 600, h: 10 }, &[row("a")], true, 8);
        ListView::default().draw(&mut c, &f, Rect { x: 0, y: 44, w: 0, h: 300 }, &[row("a")], true, 8);
    }
}
