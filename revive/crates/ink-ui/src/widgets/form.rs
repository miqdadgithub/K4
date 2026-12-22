//! Form rows and the screen header.
use crate::text::{TextStyle, Weight};
use crate::widgets::{MARGIN, MUTED};
use crate::{Canvas, Fonts};
use k4_platform::Rect;

pub const FORM_ROW_H: i32 = 64;
pub const HEADER_H: i32 = 52;
/// The header's title text (to fit a title before drawing it).
pub const HEADER_TITLE: TextStyle = TextStyle { weight: Weight::Bold, size: 28.0, grey: 0 };
/// The hint at its right.
pub const HEADER_HINT: TextStyle = TextStyle { weight: Weight::Regular, size: 16.0, grey: MUTED };
const PAD: i32 = MARGIN;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormRow {
    pub label: String,
    pub value: String,
    /// Left/Right change the value (shown as `‹ value ›`).
    pub choice: bool,
}

pub fn draw_form(c: &mut Canvas, f: &Fonts, area: Rect, rows: &[FormRow], selected: usize, darkness: u8) {
    c.fill_rect(area, 255);
    let label = |grey| TextStyle { weight: Weight::Regular, size: 16.0, grey };
    let value = |grey| TextStyle { weight: Weight::Regular, size: 22.0, grey };
    for (i, row) in rows.iter().enumerate() {
        let r = Rect { x: area.x, y: area.y + i as i32 * FORM_ROW_H, w: area.w, h: FORM_ROW_H };
        if r.y + r.h > area.y + area.h {
            break;
        }
        let sel = i == selected;
        if sel {
            c.fill_rect(r, 0);
        } else {
            c.hline(r.x + PAD, r.y + r.h - 1, r.w - 2 * PAD, 1, 200);
        }
        let (lg, vg) = if sel { (255, 255) } else { (MUTED, 0) };
        let max_w = r.w - 2 * PAD;
        f.draw_fit(c, &label(lg), r.x + PAD, r.y + 20, max_w, &row.label, darkness);
        let text = if row.choice { format!("‹ {} ›", row.value) } else { row.value.clone() };
        f.draw_fit(c, &value(vg), r.x + PAD, r.y + 50, max_w, &text, darkness);
    }
    c.mark_dirty(area);
}

/// Title (bold 28 px) at the left, `hint` (16 px, muted) at the right, a 1 px rule below.
/// Returns the area under the header.
pub fn draw_header(c: &mut Canvas, f: &Fonts, area: Rect, title: &str, hint: &str, darkness: u8) -> Rect {
    c.fill_rect(Rect { x: area.x, y: area.y, w: area.w, h: HEADER_H }, 255);
    let hs = HEADER_HINT;
    let right = area.x + area.w - MARGIN;
    // The title first: a hint too long for the rest (in some languages) is cut.
    let room = area.w - 2 * MARGIN - 12 - f.measure(&HEADER_TITLE, title).min(area.w / 2);
    let hw = if hint.is_empty() { 0 } else { f.measure(&hs, hint).min(room) };
    if hw > 0 {
        f.draw_fit(c, &hs, right - hw, area.y + 32, hw, hint, darkness);
    }
    let gap = if hw > 0 { hw + 12 } else { 0 };
    f.draw_fit(c, &HEADER_TITLE, area.x + MARGIN, area.y + 36, area.w - 2 * MARGIN - gap, title, darkness);
    c.hline(area.x, area.y + HEADER_H - 1, area.w, 1, 0);
    c.mark_dirty(Rect { x: area.x, y: area.y, w: area.w, h: HEADER_H });
    Rect { x: area.x, y: area.y + HEADER_H, w: area.w, h: (area.h - HEADER_H).max(0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0, y: 44, w: 600, h: 670 };

    fn rows3() -> Vec<FormRow> {
        vec![
            FormRow { label: "Title".into(), value: "Dentist".into(), choice: false },
            FormRow { label: "Repeats".into(), value: "Never".into(), choice: true },
            FormRow { label: "Ends".into(), value: "Never".into(), choice: true },
        ]
    }

    #[test]
    fn form_selected_row_inverted() {
        let mut c = Canvas::new(600, 800);
        let f = Fonts::embedded();
        draw_form(&mut c, &f, AREA, &rows3(), 1, 8);
        assert_eq!(c.frame.get(5, (AREA.y + 64 + 5) as u32), 0);
        assert_eq!(c.frame.get(5, (AREA.y + 5) as u32), 255);
        assert_eq!(c.frame.get(5, (AREA.y + 128 + 5) as u32), 255);
    }

    #[test]
    fn form_choice_shows_arrows_and_long_values_fit() {
        let mut c = Canvas::new(600, 800);
        let f = Fonts::embedded();
        let mut rows = rows3();
        rows[0].value = "x".repeat(120);
        draw_form(&mut c, &f, Rect { x: 0, y: 44, w: 300, h: 670 }, &rows, 9, 8);
        for y in 0..800 {
            for x in 300..600 {
                assert_eq!(c.frame.get(x, y), 255);
            }
        }
        // Too many rows for the area: the third is dropped, nothing leaks below.
        let mut c = Canvas::new(600, 800);
        draw_form(&mut c, &f, Rect { x: 0, y: 44, w: 600, h: 140 }, &rows3(), 0, 8);
        for y in 184..800 {
            assert_eq!(c.frame.get(10, y), 255);
        }
        draw_form(&mut c, &f, AREA, &[], 0, 8);
    }

    #[test]
    fn header_returns_area_below_rule() {
        let mut c = Canvas::new(600, 800);
        let f = Fonts::embedded();
        let rest = draw_header(&mut c, &f, AREA, "December 2026", "Menu: New event", 8);
        assert_eq!(rest, Rect { x: 0, y: 44 + 52, w: 600, h: 670 - 52 });
        assert_eq!(c.frame.get(300, (AREA.y + 51) as u32), 0);
        assert!(c.frame.pixels.iter().any(|&p| p < 64));
        // Long title with a hint: the title stays left of the hint, tiny areas survive.
        let mut c = Canvas::new(600, 800);
        draw_header(&mut c, &f, AREA, &"T".repeat(120), "hint", 8);
        let tiny = draw_header(&mut c, &f, Rect { x: 0, y: 44, w: 10, h: 20 }, "Title", "hint", 8);
        assert_eq!(tiny.h, 0);
    }
}
