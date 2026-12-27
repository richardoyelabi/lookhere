//! Rectangles in pixels.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn area(&self) -> f32 {
        self.width().max(0.0) * self.height().max(0.0)
    }

    pub fn center(&self) -> (f32, f32) {
        ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0)
    }

    pub fn union(&self, other: &Rect) -> Rect {
        Rect::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    pub fn overlap(&self, other: &Rect) -> f32 {
        Rect::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        )
        .area()
    }

    pub fn grow(&self, by: f32) -> Rect {
        Rect::new(self.left - by, self.top - by, self.right + by, self.bottom + by)
    }

    pub fn scale(&self, by: f32) -> Rect {
        Rect::new(self.left * by, self.top * by, self.right * by, self.bottom * by)
    }

    /// Distance from a point to the nearest edge, or 0 inside.
    pub fn distance(&self, (x, y): (f32, f32)) -> f32 {
        let dx = (self.left - x).max(x - self.right).max(0.0);
        let dy = (self.top - y).max(y - self.bottom).max(0.0);
        dx.hypot(dy)
    }

    /// Whether two boxes sit on the same line of text.
    pub fn same_row(&self, other: &Rect) -> bool {
        let shared = self.bottom.min(other.bottom) - self.top.max(other.top);
        shared > 0.5 * self.height().min(other.height())
    }
}

pub fn union_all<'a>(rects: impl IntoIterator<Item = &'a Rect>) -> Option<Rect> {
    rects.into_iter().copied().reduce(|a, b| a.union(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_zero_inside_and_straight_line_outside() {
        let rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert_eq!(rect.distance((15.0, 12.0)), 0.0);
        assert_eq!(rect.distance((23.0, 24.0)), 5.0);
    }

    #[test]
    fn rows_need_real_vertical_overlap() {
        let a = Rect::new(0.0, 0.0, 10.0, 20.0);
        assert!(a.same_row(&Rect::new(50.0, 4.0, 60.0, 24.0)));
        assert!(!a.same_row(&Rect::new(50.0, 18.0, 60.0, 38.0)));
    }
}
