//! Device-pixel rectangles. Everything downstream of layout is in device pixels.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }

    /// Grows the rectangle by `d` on every side (negative shrinks it).
    pub fn grow(&self, d: f32) -> Self {
        Self::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    /// Scales about the centre, which is how a focused card swells.
    pub fn scale(&self, k: f32) -> Self {
        let (w, h) = (self.w * k, self.h * k);
        Self::new(self.cx() - w * 0.5, self.cy() - h * 0.5, w, h)
    }

    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn touches(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_keeps_the_centre() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        let s = r.scale(1.1);
        assert!((s.cx() - r.cx()).abs() < 1e-3 && (s.cy() - r.cy()).abs() < 1e-3);
        assert!((s.w - 110.0).abs() < 1e-3);
    }

    #[test]
    fn touching_edges_do_not_count_as_overlap() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(!a.touches(&Rect::new(10.0, 0.0, 5.0, 5.0)));
        assert!(a.touches(&Rect::new(9.0, 9.0, 5.0, 5.0)));
    }
}
