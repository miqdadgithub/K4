/// Axis-aligned rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn union(self, other: Rect) -> Rect {
        let x1 = self.x.min(other.x);
        let y1 = self.y.min(other.y);
        let x2 = (self.x + self.w).max(other.x + other.w);
        let y2 = (self.y + self.h).max(other.y + other.h);
        Rect { x: x1, y: y1, w: x2 - x1, h: y2 - y1 }
    }

    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = (self.x + self.w).min(other.x + other.w);
        let y2 = (self.y + self.h).min(other.y + other.h);
        if x2 > x1 && y2 > y1 {
            Some(Rect { x: x1, y: y1, w: x2 - x1, h: y2 - y1 })
        } else {
            None
        }
    }

    pub fn area(self) -> i64 {
        self.w.max(0) as i64 * self.h.max(0) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rect_union_and_intersect() {
        let a = Rect { x: 0, y: 0, w: 10, h: 10 }; let b = Rect { x: 5, y: 5, w: 10, h: 10 };
        assert_eq!(a.union(b), Rect { x: 0, y: 0, w: 15, h: 15 });
        assert_eq!(a.intersect(b), Some(Rect { x: 5, y: 5, w: 5, h: 5 }));
        assert_eq!(a.intersect(Rect { x: 20, y: 0, w: 5, h: 5 }), None);
        assert_eq!(b.area(), 100);
    }
}
