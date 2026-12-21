//! Critically damped springs, solved exactly.
//!
//! The usual per-frame integration drifts with frame rate: a dropped frame changes where
//! things land. The closed form depends only on elapsed time, so a stutter on a slow box
//! skips ahead instead of slowing down, and tests can sample any instant they like.

/// Monotonic seconds, supplied by the host.
pub type Time = f64;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    target: f32,
    /// Displacement from the target when the current motion began.
    c1: f32,
    /// Integration constant: initial velocity + omega * displacement.
    c2: f32,
    start: Time,
    omega: f32,
    /// Distance at which the motion is over.
    rest: f32,
    moving: bool,
}

impl Spring {
    /// `settle` is roughly how long, in seconds, the motion takes to look finished.
    /// `rest` is the distance from the target that counts as arrived.
    pub fn new(value: f32, settle: f32, rest: f32) -> Self {
        // A critically damped spring is within ~1.5% of its target after 6/omega.
        Self { target: value, c1: 0.0, c2: 0.0, start: 0.0, omega: 6.0 / settle, rest, moving: false }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    pub fn value(&self, now: Time) -> f32 {
        if !self.moving {
            return self.target;
        }
        let t = (now - self.start).max(0.0) as f32;
        self.target + (self.c1 + self.c2 * t) * (-self.omega * t).exp()
    }

    fn velocity(&self, now: Time) -> f32 {
        if !self.moving {
            return 0.0;
        }
        let t = (now - self.start).max(0.0) as f32;
        (self.c2 - self.omega * (self.c1 + self.c2 * t)) * (-self.omega * t).exp()
    }

    /// Redirects the motion, carrying the current velocity so a change of mind has no kink.
    pub fn go(&mut self, now: Time, target: f32) {
        if target == self.target {
            return;
        }
        let (x, v) = (self.value(now), self.velocity(now));
        self.target = target;
        self.c1 = x - target;
        self.c2 = v + self.omega * self.c1;
        self.start = now;
        self.moving = true;
    }

    /// Adds a push without changing the target: the nudge when you hit the end of a row.
    pub fn kick(&mut self, now: Time, velocity: f32) {
        let (x, v) = (self.value(now), self.velocity(now));
        self.c1 = x - self.target;
        self.c2 = v + velocity + self.omega * self.c1;
        self.start = now;
        self.moving = true;
    }

    pub fn jump(&mut self, value: f32) {
        self.target = value;
        self.moving = false;
    }

    /// Retires the motion once it can no longer be seen. Returns whether it is still going.
    pub fn tick(&mut self, now: Time) -> bool {
        if self.moving {
            let left = (self.value(now) - self.target).abs();
            // Velocity is compared as distance covered in one 60 Hz frame.
            if left < self.rest && self.velocity(now).abs() / 60.0 < self.rest {
                self.moving = false;
            }
        }
        self.moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_and_stops() {
        let mut s = Spring::new(0.0, 0.25, 0.25);
        s.go(0.0, 100.0);
        assert_eq!(s.value(0.0), 0.0);
        let mut t = 0.0;
        while s.tick(t) {
            t += 1.0 / 60.0;
            assert!(t < 1.0, "never settled");
        }
        assert_eq!(s.value(t), 100.0);
        assert!(t < 0.5, "took {t}s");
    }

    #[test]
    fn never_overshoots_from_rest() {
        let mut s = Spring::new(0.0, 0.25, 0.1);
        s.go(0.0, 1.0);
        for i in 0..240 {
            assert!(s.value(i as f64 / 240.0) <= 1.0001);
        }
    }

    #[test]
    fn position_does_not_depend_on_how_often_it_is_sampled() {
        let mut a = Spring::new(0.0, 0.3, 0.01);
        let mut b = a;
        a.go(0.0, 50.0);
        b.go(0.0, 50.0);
        for i in 1..=30 {
            a.tick(i as f64 / 120.0);
        }
        b.tick(0.25);
        assert_eq!(a.value(0.25), b.value(0.25));
    }

    #[test]
    fn redirecting_mid_flight_keeps_position_and_speed() {
        let mut s = Spring::new(0.0, 0.3, 0.01);
        s.go(0.0, 100.0);
        let (x, v) = (s.value(0.05), s.velocity(0.05));
        s.go(0.05, -40.0);
        assert!((s.value(0.05) - x).abs() < 1e-3);
        assert!((s.velocity(0.05) - v).abs() < 1e-1);
    }

    #[test]
    fn a_kick_returns_home() {
        let mut s = Spring::new(10.0, 0.2, 0.1);
        s.kick(0.0, 400.0);
        assert!(s.value(0.03) > 12.0);
        let mut t = 0.0;
        while s.tick(t) {
            t += 1.0 / 60.0;
        }
        assert_eq!(s.value(t), 10.0);
    }
}
