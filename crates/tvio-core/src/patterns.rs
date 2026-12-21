//! Full-screen test patterns for setting up a television or projector.

use crate::color::Rgb;
use crate::geom::Rect;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::paint::{Layer, Painter};
use crate::text::Weight;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Is the whole picture visible, square, and level?
    Geometry,
    /// Can the finest detail be resolved, corner to corner?
    Focus,
    /// Are the darkest greys distinguishable from black?
    Black,
    /// Are the brightest greys distinguishable from white?
    White,
    /// Does grey stay neutral from dark to light?
    Grey,
    /// Are the primary and secondary colours right?
    Color,
    /// Are there stuck pixels, clouding or hot spots?
    AllWhite,
    AllBlack,
}

pub const ALL: &[Pattern] = &[
    Pattern::Geometry,
    Pattern::Focus,
    Pattern::Black,
    Pattern::White,
    Pattern::Grey,
    Pattern::Color,
    Pattern::AllWhite,
    Pattern::AllBlack,
];

impl Pattern {
    pub fn key(self) -> &'static str {
        match self {
            Pattern::Geometry => "test.geometry",
            Pattern::Focus => "test.focus",
            Pattern::Black => "test.black",
            Pattern::White => "test.white",
            Pattern::Grey => "test.grey",
            Pattern::Color => "test.color",
            Pattern::AllWhite => "test.all_white",
            Pattern::AllBlack => "test.all_black",
        }
    }
}

const L: Layer = Layer::Panel;

fn grey(v: u8) -> [u8; 4] {
    [v, v, v, 255]
}

pub(crate) fn draw(p: &mut Painter, m: &Metrics, pattern: Pattern) {
    let s = m.screen();
    p.rect(L, s, grey(0));
    match pattern {
        Pattern::AllBlack => {}
        Pattern::AllWhite => p.rect(L, s, grey(255)),
        Pattern::Geometry => geometry(p, m),
        Pattern::Focus => focus(p, m),
        Pattern::Black => steps(p, m, 0, |i| 1 + i as u8),
        Pattern::White => steps(p, m, 255, |i| 254 - i as u8),
        Pattern::Grey => {
            // Smooth ramp above, sixteen flat steps below: banding shows in one, tints in
            // the other.
            let half = (s.h * 0.5).round();
            for i in 0..256 {
                let (a, b) = ((i as f32 * s.w / 256.0).round(), ((i + 1) as f32 * s.w / 256.0).round());
                p.rect(L, Rect::new(a, 0.0, b - a, half), grey(i as u8));
            }
            for i in 0..16 {
                let (a, b) = ((i as f32 * s.w / 16.0).round(), ((i + 1) as f32 * s.w / 16.0).round());
                p.rect(L, Rect::new(a, half, b - a, s.h - half), grey((i * 17) as u8));
            }
        }
        Pattern::Color => {
            // Full strength on top, three-quarter strength below.
            let bars = [(1, 1, 1), (1, 1, 0), (0, 1, 1), (0, 1, 0), (1, 0, 1), (1, 0, 0), (0, 0, 1)];
            let n = bars.len() as f32;
            for (row, level) in [255u8, 191].into_iter().enumerate() {
                let (y, h) = (row as f32 * s.h * 0.5, s.h * 0.5);
                for (i, c) in bars.iter().enumerate() {
                    let (a, b) = ((i as f32 * s.w / n).round(), ((i + 1) as f32 * s.w / n).round());
                    let color = [c.0 * level, c.1 * level, c.2 * level, 255];
                    p.rect(L, Rect::new(a, y, b - a, h), color);
                }
            }
        }
    }
}

/// Twenty patches near one end of the scale, numbered with their level.
fn steps(p: &mut Painter, m: &Metrics, ground: u8, level: fn(usize) -> u8) {
    let s = m.screen();
    p.rect(L, s, grey(ground));
    let (cols, rows) = (5, 4);
    let (cw, ch) = (s.w * 0.8 / cols as f32, s.h * 0.8 / rows as f32);
    let style = m.style(Weight::Regular, 22.0);
    let ink = if ground == 0 { grey(70) } else { grey(170) };
    for i in 0..cols * rows {
        let v = level(i);
        let x = (s.w * 0.1 + (i % cols) as f32 * cw).round();
        let y = (s.h * 0.1 + (i / cols) as f32 * ch).round();
        let box_ = Rect::new(x, y, (cw * 0.82).round(), (ch * 0.68).round());
        p.rect(L, box_, grey(v));
        let run = p.line(&v.to_string(), style, cw);
        p.stamp(L, &run, x, box_.bottom() + m.px(30.0), ink);
    }
}

fn geometry(p: &mut Painter, m: &Metrics) {
    let s = m.screen();
    let one = m.px(2.0).max(1.0);
    let cell = (s.h / 18.0).round();
    let line = grey(90);
    // The grid grows from the centre, so uneven cropping is obvious at the edges.
    let mut d = 0.0;
    while d <= s.w * 0.5 {
        for x in [s.cx() - d, s.cx() + d] {
            p.rect(L, Rect::new(x.round(), 0.0, one, s.h), line);
        }
        d += cell;
    }
    d = 0.0;
    while d <= s.h * 0.5 {
        for y in [s.cy() - d, s.cy() + d] {
            p.rect(L, Rect::new(0.0, y.round(), s.w, one), line);
        }
        d += cell;
    }
    // Nested frames marking 0%, 2.5% and 5% in from the edge.
    let style = m.style(Weight::Bold, 24.0);
    let marks =
        [(0.0, "0%", Rgb(255, 90, 80)), (0.025, "2.5%", Rgb(255, 180, 84)), (0.05, "5%", Rgb(118, 219, 170))];
    for (inset, name, c) in marks {
        let (x, y) = ((s.w * inset).round(), (s.h * inset).round());
        let r = Rect::new(x, y, s.w - 2.0 * x, s.h - 2.0 * y);
        let t = m.px(4.0).max(1.0);
        for edge in [
            Rect::new(r.x, r.y, r.w, t),
            Rect::new(r.x, r.bottom() - t, r.w, t),
            Rect::new(r.x, r.y, t, r.h),
            Rect::new(r.right() - t, r.y, t, r.h),
        ] {
            p.rect(L, edge, c.a(1.0));
        }
        let run = p.line(name, style, s.w);
        p.stamp(L, &run, s.cx() + m.px(14.0), y + m.px(26.0), c.a(1.0));
    }
    // A circle shows stretching better than squares do.
    let r = (s.h * 0.32).round();
    let ring = Rect::new(s.cx() - r, s.cy() - r, 2.0 * r, 2.0 * r);
    // Kept within what the atlas can hold at 4K.
    if r < 340.0 {
        p.ring(L, ring, r as u16, m.px(4.0).max(1.0), grey(230));
    } else {
        for i in 0..720 {
            let a = i as f32 * std::f32::consts::TAU / 720.0;
            let t = m.px(4.0);
            p.rect(
                L,
                Rect::new(s.cx() + r * a.cos() - t * 0.5, s.cy() + r * a.sin() - t * 0.5, t, t),
                grey(230),
            );
        }
    }
    p.icon(L, Icon::Plus, s.cx(), s.cy(), m.px(64.0), grey(255));
}

fn focus(p: &mut Painter, m: &Metrics) {
    let s = m.screen();
    let block = (s.h * 0.16).round();
    let style = m.style(Weight::Regular, 18.0);
    for (fx, fy) in [
        (0.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
        (0.5, 0.5),
        (0.5, 0.0),
        (0.5, 1.0),
        (0.0, 0.5),
        (1.0, 0.5),
    ] {
        let x = (s.w * 0.04 + fx * (s.w * 0.92 - 2.0 * block)).round();
        let y = (s.h * 0.06 + fy * (s.h * 0.80 - block)).round();
        // Line pairs one device pixel wide, then two: upright on the left, flat on the right.
        let mut at = 0.0;
        while at < block {
            let w = if at < block * 0.5 { 1.0 } else { 2.0 };
            p.rect(L, Rect::new(x + at, y, w, block), grey(255));
            p.rect(L, Rect::new(x + block, y + at, block, w), grey(255));
            at += 2.0 * w;
        }
        let run = p.line("Clear at a glance: 0123456789", style, 2.0 * block);
        p.stamp(L, &run, x, y + block + m.px(26.0), grey(255));
    }
}
