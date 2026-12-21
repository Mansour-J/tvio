//! Keeps score of how frames are going, for the performance overlay and for tests on real
//! devices.

use crate::anim::Time;
use crate::launcher::Stats;

const WINDOW: usize = 120;

/// Every host tells one of these about each frame it shows.
pub struct Meter {
    recent: [f32; WINDOW],
    count: usize,
    missed: u32,
    /// Seconds between screen refreshes.
    period: f64,
    /// When the previous frame was due, if it promised that another would follow.
    before: Option<Time>,
}

impl Default for Meter {
    fn default() -> Self {
        Self { recent: [0.0; WINDOW], count: 0, missed: 0, period: 1.0 / 60.0, before: None }
    }
}

impl Meter {
    pub fn set_refresh_rate(&mut self, hz: f32) {
        if (20.0..=500.0).contains(&hz) {
            self.period = 1.0 / hz as f64;
        }
    }

    pub fn period(&self) -> f64 {
        self.period
    }

    /// Records a frame that was due at `time` and kept the processor busy for `ms`. `more`
    /// says that another frame should follow at the next refresh; if it then comes late,
    /// the refreshes in between were missed.
    pub fn frame(&mut self, time: Time, ms: f32, more: bool) {
        if let Some(before) = self.before {
            let refreshes = ((time - before) / self.period).round();
            self.missed += (refreshes - 1.0).clamp(0.0, 1000.0) as u32;
        }
        self.before = more.then_some(time);
        self.recent[self.count % WINDOW] = ms;
        self.count += 1;
    }

    pub fn reset(&mut self) {
        *self = Self { period: self.period, ..Self::default() };
    }

    pub fn stats(&self) -> Stats {
        let recent = &self.recent[..self.count.min(WINDOW)];
        let worst = recent.iter().copied().fold(0.0, f32::max);
        let sum: f32 = recent.iter().sum();
        Stats {
            cpu_ms: sum / recent.len().max(1) as f32,
            worst_ms: worst,
            frames: self.count as u32,
            missed: self.missed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_animation_misses_nothing() {
        let mut m = Meter::default();
        for i in 0..100 {
            // Real refresh timestamps wobble a little.
            m.frame(i as f64 / 60.0 + (i % 3) as f64 * 0.0004, 2.0, i < 99);
        }
        let s = m.stats();
        assert_eq!((s.frames, s.missed), (100, 0));
        assert!((s.cpu_ms - 2.0).abs() < 1e-4 && s.worst_ms == 2.0);
    }

    #[test]
    fn gaps_count_only_while_something_is_moving() {
        let mut m = Meter::default();
        m.frame(1.0, 1.0, true);
        m.frame(1.0 + 3.0 / 60.0, 30.0, false);
        assert_eq!(m.stats().missed, 2);
        // An hour of nothing to draw is not an hour of dropped frames.
        m.frame(3600.0, 1.0, true);
        assert_eq!(m.stats().missed, 2);
    }

    #[test]
    fn follows_the_screen_it_is_on() {
        let mut m = Meter::default();
        m.set_refresh_rate(50.0);
        m.set_refresh_rate(0.0);
        m.frame(0.0, 1.0, true);
        m.frame(0.02, 1.0, true);
        assert_eq!(m.stats().missed, 0);
    }
}
