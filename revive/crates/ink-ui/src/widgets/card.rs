use crate::Canvas;
use k4_platform::Rect;

/// Draws a white card with a 2 px border and radius 14; returns the inner content rect
/// (16 px vertical, 20 px horizontal padding).
pub fn draw_card(c: &mut Canvas, r: Rect) -> Rect {
    c.rounded_rect(r, 14, Some(255), Some((2, 0)));
    c.mark_dirty(r);
    Rect { x: r.x + 20, y: r.y + 16, w: r.w - 40, h: r.h - 32 }
}
