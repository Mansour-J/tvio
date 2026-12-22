//! Tvio's own icon set, described as a handful of strokes on a 24 x 24 grid and
//! rasterised at whatever pixel size is needed. No image files, no icon font.

use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Search,
    Settings,
    Offline,
    Input,
    Star,
    Lock,
    Check,
    Left,
    Right,
    Up,
    Down,
    EyeOff,
    Eye,
    Info,
    Trash,
    Move,
    Plus,
    Play,
    Rows,
    Grid,
    Palette,
    Home,
    Power,
    Target,
    Save,
    Gauge,
    Key,
    Remote,
    /// A plug: plugins.
    Plug,
}

/// One stroke. Coordinates are on the 24 x 24 grid; angles are turns, clockwise from 3 o'clock.
#[derive(Clone, Copy)]
enum S {
    Line(f32, f32, f32, f32),
    Arc(f32, f32, f32, f32, f32),
    Dot(f32, f32, f32),
}
use S::*;

const STROKE: f32 = 2.0;

fn strokes(icon: Icon) -> &'static [S] {
    match icon {
        Icon::Search => &[Arc(10.5, 10.5, 6.5, 0.0, 1.0), Line(15.5, 15.5, 20.5, 20.5)],
        // Three faders rather than a cog: this opens adjustments, not machinery.
        Icon::Settings => &[
            Line(4.0, 6.0, 20.0, 6.0),
            Line(4.0, 12.0, 20.0, 12.0),
            Line(4.0, 18.0, 20.0, 18.0),
            Dot(15.5, 6.0, 2.8),
            Dot(8.0, 12.0, 2.8),
            Dot(13.0, 18.0, 2.8),
        ],
        Icon::Offline => &[
            Arc(12.0, 19.0, 12.0, 0.635, 0.865),
            Arc(12.0, 19.0, 7.0, 0.635, 0.865),
            Dot(12.0, 18.5, 1.7),
            Line(4.5, 4.0, 19.5, 20.5),
        ],
        Icon::Input => &[
            Line(3.5, 7.5, 20.5, 7.5),
            Line(3.5, 7.5, 3.5, 12.5),
            Line(20.5, 7.5, 20.5, 12.5),
            Line(3.5, 12.5, 6.5, 16.5),
            Line(20.5, 12.5, 17.5, 16.5),
            Line(6.5, 16.5, 17.5, 16.5),
            Line(8.5, 11.5, 15.5, 11.5),
        ],
        Icon::Star => &[
            Line(12.0, 3.0, 14.6, 8.9),
            Line(14.6, 8.9, 21.0, 9.6),
            Line(21.0, 9.6, 16.2, 13.9),
            Line(16.2, 13.9, 17.6, 20.2),
            Line(17.6, 20.2, 12.0, 16.9),
            Line(12.0, 16.9, 6.4, 20.2),
            Line(6.4, 20.2, 7.8, 13.9),
            Line(7.8, 13.9, 3.0, 9.6),
            Line(3.0, 9.6, 9.4, 8.9),
            Line(9.4, 8.9, 12.0, 3.0),
        ],
        Icon::Lock => &[
            Line(5.0, 11.0, 19.0, 11.0),
            Line(5.0, 11.0, 5.0, 20.0),
            Line(19.0, 11.0, 19.0, 20.0),
            Line(5.0, 20.0, 19.0, 20.0),
            Line(8.0, 11.0, 8.0, 8.0),
            Line(16.0, 11.0, 16.0, 8.0),
            Arc(12.0, 8.0, 4.0, 0.5, 1.0),
            Dot(12.0, 15.5, 1.6),
        ],
        Icon::Check => &[Line(5.0, 12.5, 10.0, 17.5), Line(10.0, 17.5, 19.0, 7.0)],
        Icon::Left => &[Line(14.5, 6.0, 8.5, 12.0), Line(8.5, 12.0, 14.5, 18.0)],
        Icon::Right => &[Line(9.5, 6.0, 15.5, 12.0), Line(15.5, 12.0, 9.5, 18.0)],
        Icon::Up => &[Line(6.0, 14.5, 12.0, 8.5), Line(12.0, 8.5, 18.0, 14.5)],
        Icon::Down => &[Line(6.0, 9.5, 12.0, 15.5), Line(12.0, 15.5, 18.0, 9.5)],
        Icon::Eye => {
            &[Arc(12.0, 18.0, 11.0, 0.59, 0.91), Arc(12.0, 6.0, 11.0, 0.09, 0.41), Dot(12.0, 12.0, 2.8)]
        }
        Icon::EyeOff => {
            &[Arc(12.0, 18.0, 11.0, 0.59, 0.91), Arc(12.0, 6.0, 11.0, 0.09, 0.41), Line(4.5, 4.0, 19.5, 20.0)]
        }
        Icon::Info => &[Arc(12.0, 12.0, 9.0, 0.0, 1.0), Line(12.0, 11.5, 12.0, 16.5), Dot(12.0, 7.8, 1.4)],
        Icon::Trash => &[
            Line(4.0, 7.0, 20.0, 7.0),
            Line(9.5, 7.0, 9.5, 4.0),
            Line(9.5, 4.0, 14.5, 4.0),
            Line(14.5, 4.0, 14.5, 7.0),
            Line(6.0, 7.0, 7.0, 20.5),
            Line(18.0, 7.0, 17.0, 20.5),
            Line(7.0, 20.5, 17.0, 20.5),
        ],
        Icon::Move => &[
            Line(12.0, 3.5, 12.0, 20.5),
            Line(3.5, 12.0, 20.5, 12.0),
            Line(12.0, 3.5, 9.3, 6.2),
            Line(12.0, 3.5, 14.7, 6.2),
            Line(12.0, 20.5, 9.3, 17.8),
            Line(12.0, 20.5, 14.7, 17.8),
            Line(3.5, 12.0, 6.2, 9.3),
            Line(3.5, 12.0, 6.2, 14.7),
            Line(20.5, 12.0, 17.8, 9.3),
            Line(20.5, 12.0, 17.8, 14.7),
        ],
        Icon::Plus => &[Line(12.0, 5.0, 12.0, 19.0), Line(5.0, 12.0, 19.0, 12.0)],
        Icon::Plug => &[
            Line(9.0, 3.5, 9.0, 8.0),
            Line(15.0, 3.5, 15.0, 8.0),
            Line(5.5, 8.0, 18.5, 8.0),
            Line(5.5, 8.0, 5.5, 11.0),
            Line(18.5, 8.0, 18.5, 11.0),
            Arc(12.0, 11.0, 6.5, 0.0, 0.5),
            Line(12.0, 17.5, 12.0, 20.5),
        ],
        Icon::Play => &[Line(7.5, 5.0, 7.5, 19.0), Line(7.5, 5.0, 18.5, 12.0), Line(7.5, 19.0, 18.5, 12.0)],
        Icon::Rows => &[Line(4.0, 6.0, 20.0, 6.0), Line(4.0, 12.0, 16.0, 12.0), Line(4.0, 18.0, 12.0, 18.0)],
        Icon::Grid => &[
            Line(4.5, 4.5, 9.5, 4.5),
            Line(9.5, 4.5, 9.5, 9.5),
            Line(9.5, 9.5, 4.5, 9.5),
            Line(4.5, 9.5, 4.5, 4.5),
            Line(14.5, 4.5, 19.5, 4.5),
            Line(19.5, 4.5, 19.5, 9.5),
            Line(19.5, 9.5, 14.5, 9.5),
            Line(14.5, 9.5, 14.5, 4.5),
            Line(4.5, 14.5, 9.5, 14.5),
            Line(9.5, 14.5, 9.5, 19.5),
            Line(9.5, 19.5, 4.5, 19.5),
            Line(4.5, 19.5, 4.5, 14.5),
            Line(14.5, 14.5, 19.5, 14.5),
            Line(19.5, 14.5, 19.5, 19.5),
            Line(19.5, 19.5, 14.5, 19.5),
            Line(14.5, 19.5, 14.5, 14.5),
        ],
        Icon::Palette => &[
            Arc(12.0, 12.0, 9.0, 0.0, 1.0),
            Dot(8.2, 10.0, 1.6),
            Dot(12.4, 7.6, 1.6),
            Dot(16.0, 10.6, 1.6),
            Dot(9.6, 15.0, 1.6),
        ],
        Icon::Home => &[
            Line(3.5, 11.5, 12.0, 4.0),
            Line(12.0, 4.0, 20.5, 11.5),
            Line(6.0, 10.0, 6.0, 20.0),
            Line(18.0, 10.0, 18.0, 20.0),
            Line(6.0, 20.0, 18.0, 20.0),
        ],
        Icon::Power => &[Arc(12.0, 13.0, 8.0, 0.86, 1.64), Line(12.0, 3.5, 12.0, 11.5)],
        Icon::Target => &[
            Arc(12.0, 12.0, 8.5, 0.0, 1.0),
            Arc(12.0, 12.0, 3.5, 0.0, 1.0),
            Line(12.0, 1.8, 12.0, 5.0),
            Line(12.0, 19.0, 12.0, 22.2),
            Line(1.8, 12.0, 5.0, 12.0),
            Line(19.0, 12.0, 22.2, 12.0),
        ],
        Icon::Save => &[
            Line(12.0, 3.5, 12.0, 14.5),
            Line(12.0, 14.5, 7.5, 10.0),
            Line(12.0, 14.5, 16.5, 10.0),
            Line(4.0, 15.5, 4.0, 20.0),
            Line(20.0, 15.5, 20.0, 20.0),
            Line(4.0, 20.0, 20.0, 20.0),
        ],
        Icon::Gauge => &[Arc(12.0, 14.0, 9.0, 0.44, 1.06), Line(12.0, 14.0, 16.0, 9.0), Dot(12.0, 14.0, 2.0)],
        Icon::Remote => &[
            Line(9.0, 3.0, 15.0, 3.0),
            Line(9.0, 21.0, 15.0, 21.0),
            Line(7.5, 4.5, 7.5, 19.5),
            Line(16.5, 4.5, 16.5, 19.5),
            Arc(9.0, 4.5, 1.5, 0.5, 0.75),
            Arc(15.0, 4.5, 1.5, 0.75, 1.0),
            Arc(9.0, 19.5, 1.5, 0.25, 0.5),
            Arc(15.0, 19.5, 1.5, 0.0, 0.25),
            Dot(12.0, 8.5, 2.2),
            Dot(12.0, 13.8, 1.1),
            Dot(12.0, 17.2, 1.1),
        ],
        Icon::Key => &[
            Arc(7.5, 12.0, 4.0, 0.0, 1.0),
            Line(11.5, 12.0, 21.0, 12.0),
            Line(17.0, 12.0, 17.0, 15.5),
            Line(21.0, 12.0, 21.0, 16.0),
        ],
    }
}

fn distance(s: S, x: f32, y: f32) -> f32 {
    match s {
        Line(x0, y0, x1, y1) => {
            let (dx, dy) = (x1 - x0, y1 - y0);
            let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (x - x0 - dx * t).hypot(y - y0 - dy * t) - STROKE * 0.5
        }
        Arc(cx, cy, r, from, to) => {
            let (dx, dy) = (x - cx, y - cy);
            // Measure around from the arc's midpoint so the wrap at 0 never matters.
            let mid = (from + to) * PI;
            let half = (to - from) * PI;
            let mut a = dy.atan2(dx) - mid;
            a -= (a / TAU).round() * TAU;
            if a.abs() <= half {
                return (dx.hypot(dy) - r).abs() - STROKE * 0.5;
            }
            let end = mid + half * a.signum();
            (dx - r * end.cos()).hypot(dy - r * end.sin()) - STROKE * 0.5
        }
        Dot(cx, cy, r) => (x - cx).hypot(y - cy) - r,
    }
}

pub fn rasterise(icon: Icon, px: u32) -> Vec<u8> {
    let scale = px as f32 / 24.0;
    let list = strokes(icon);
    let mut out = Vec::with_capacity((px * px) as usize);
    for j in 0..px {
        for i in 0..px {
            let (x, y) = ((i as f32 + 0.5) / scale, (j as f32 + 0.5) / scale);
            let d = list.iter().map(|&s| distance(s, x, y)).fold(f32::MAX, f32::min);
            out.push(((0.5 - d * scale).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
    }
    out
}

/// Eight teeth and a hole, for the Halo layout. On the same scale as the button it was
/// drawn for: 46 across.
pub(crate) fn cog(px: u32) -> Vec<u8> {
    const FINE: u32 = 4;
    let k = 46.0 / (px * FINE) as f32;
    let inside = |x: u32, y: u32| {
        let (dx, dy) = ((x as f32 + 0.5) * k - 23.0, (y as f32 + 0.5) * k - 23.0);
        // Every half tooth is the same: flat on top, a slope, and flat in the gap.
        let step = TAU / 64.0;
        let turn = dy.atan2(dx).rem_euclid(8.0 * step);
        let turn = turn.min(8.0 * step - turn);
        let d = dx.hypot(dy);
        let p = (d * turn.cos(), d * turn.sin());
        let at = |r: f32, steps: f32| (r * (steps * step).cos(), r * (steps * step).sin());
        let (a, b) = match turn / step {
            t if t < 1.0 => (at(11.0, -1.0), at(11.0, 1.0)),
            t if t < 3.0 => (at(11.0, 1.0), at(8.2, 3.0)),
            _ => (at(8.2, 3.0), at(8.2, 5.0)),
        };
        (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0 && d >= 4.0
    };
    (0..px * px)
        .map(|i| {
            let (x, y) = (i % px * FINE, i / px * FINE);
            let hits = (0..FINE * FINE).filter(|s| inside(x + s % FINE, y + s / FINE)).count() as u32;
            (hits * 255 / (FINE * FINE)) as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Icon; 29] = [
        Icon::Search,
        Icon::Settings,
        Icon::Offline,
        Icon::Input,
        Icon::Star,
        Icon::Lock,
        Icon::Check,
        Icon::Left,
        Icon::Right,
        Icon::Up,
        Icon::Down,
        Icon::EyeOff,
        Icon::Eye,
        Icon::Info,
        Icon::Trash,
        Icon::Move,
        Icon::Plus,
        Icon::Play,
        Icon::Rows,
        Icon::Palette,
        Icon::Home,
        Icon::Power,
        Icon::Target,
        Icon::Save,
        Icon::Gauge,
        Icon::Key,
        Icon::Remote,
        Icon::Grid,
        Icon::Plug,
    ];

    #[test]
    fn every_icon_has_ink_and_stays_inside_its_box() {
        for icon in ALL {
            let px = rasterise(icon, 48);
            let ink = px.iter().filter(|&&v| v > 128).count();
            assert!(ink > 60, "{icon:?} is nearly empty");
            let edge = (0..48).flat_map(|i| [px[i], px[47 * 48 + i], px[i * 48], px[i * 48 + 47]]);
            assert!(edge.into_iter().all(|v| v < 200), "{icon:?} touches the edge");
        }
    }
}
