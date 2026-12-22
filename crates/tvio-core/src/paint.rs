//! Turns "a rounded panel here, some text there" into textured quads, in a few layers so
//! that everything sharing the atlas ends up in one draw call.

use crate::atlas::{Atlas, Shape, Sprite};
use crate::color::Rgb;
use crate::frame::{ATLAS, ATLAS_SIZE, Quad, TexId, Uv, Warp};
use crate::geom::Rect;
use crate::icons::Icon;
use crate::text::{Fonts, Run, Style};
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::rc::Rc;

/// Painted in this order. Cards sit on their own layers because each is its own texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Base,
    Cards,
    /// Marks on resting cards, and the glow that spills over them from the focused one.
    Glow,
    /// The focused card, and the one it has just taken over from.
    FocusCard,
    Top,
    Panel,
}

const LAYERS: usize = 6;

/// Text the bundled font cannot draw, rendered by the host into its own texture.
#[derive(Clone, Copy, Debug)]
pub struct HostText {
    pub tex: TexId,
    pub w: f32,
    pub h: f32,
    /// Distance from the top of the bitmap to the baseline.
    pub ascent: f32,
}

/// How whatever is painted is moved, scaled and turned about an upright line, like a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// The point it is scaled and turned about, as painted.
    pub about: (f32, f32),
    /// How far that point is moved.
    pub by: (f32, f32),
    pub scale: f32,
    /// In radians. The right side goes away from the viewer.
    pub angle: f32,
    /// From the viewer's eye to the screen, in pixels.
    pub eye: f32,
}

impl Turn {
    fn map(&self, x: f32, y: f32) -> [f32; 3] {
        let (dx, dy) = ((x - self.about.0) * self.scale, (y - self.about.1) * self.scale);
        let away = 1.0 + dx * self.angle.sin() / self.eye;
        let (x, y) = (dx * self.angle.cos() / away, dy / away);
        [self.about.0 + self.by.0 + x, self.about.1 + self.by.1 + y, away]
    }
}

#[derive(Default)]
pub struct Painter {
    pub atlas: Atlas,
    pub fonts: Fonts,
    /// Applies to everything painted until it is taken away again.
    pub turn: Option<Turn>,
    layers: [Vec<Quad>; LAYERS],
}

impl Painter {
    /// Moves the finished layers into one list, keeping the buffers for the next frame.
    pub fn finish(&mut self, out: &mut Vec<Quad>) {
        out.clear();
        for layer in &mut self.layers {
            out.append(layer);
        }
    }

    pub fn discard(&mut self) {
        self.layers.iter_mut().for_each(Vec::clear);
    }

    fn push(&mut self, layer: Layer, rect: Rect, uv: Uv, color: [u8; 4], tex: TexId) {
        if color[3] > 0 && rect.w > 0.0 && rect.h > 0.0 {
            let warp = self.turn.map(|t| warp(&t, rect, uv));
            self.layers[layer as usize].push(Quad { rect, uv, color, tex, warp, gray: 0 });
        }
    }

    /// A shape drawn whole, filling `rect`.
    pub fn whole(&mut self, layer: Layer, rect: Rect, shape: Shape, color: [u8; 4]) {
        let s = self.shape(shape);
        let uv = Uv::from_px(s.x, s.y, s.size, s.h, ATLAS_SIZE);
        self.push(layer, rect, uv, color, ATLAS);
    }

    /// A small rounded box, whose edges may fall between pixels.
    pub fn pill(&mut self, layer: Layer, rect: Rect, r: f32, color: [u8; 4]) {
        let q = |v: f32| (v * 4.0).round().max(1.0) as u16;
        let shape = Shape::Pill { w4: q(rect.w), h4: q(rect.h), r4: q(r) };
        let s = self.shape(shape);
        let at = Rect::new(
            rect.cx() - s.size as f32 * 0.5,
            rect.cy() - s.h as f32 * 0.5,
            s.size as f32,
            s.h as f32,
        );
        let uv = Uv::from_px(s.x, s.y, s.size, s.h, ATLAS_SIZE);
        self.push(layer, at, uv, color, ATLAS);
    }

    /// A rounded box whose colour thins out downwards, to `last` of itself.
    pub fn faded(&mut self, layer: Layer, r: Rect, radius: u16, last: f32, color: [u8; 4]) {
        let s = self.shape(Shape::Fade { r: radius, h: r.h.round() as u16, last: (last * 255.0) as u8 });
        let r = r.grow(1.0);
        let n = s.inset as f32;
        let xs = [r.x, r.x + n, r.right() - n, r.right()];
        let t = [0, s.inset, s.inset + 1, s.size];
        for i in 0..3 {
            let uv = Uv::from_px(s.x + t[i], s.y, t[i + 1] - t[i], s.h, ATLAS_SIZE);
            self.push(layer, Rect::new(xs[i], r.y, xs[i + 1] - xs[i], r.h), uv, color, ATLAS);
        }
    }

    /// The part of a rounded box between `top` and its bottom edge, and left of `end`.
    pub fn foot(&mut self, layer: Layer, r: Rect, radius: u16, top: f32, end: f32, color: [u8; 4]) {
        let s = self.shape(Shape::Fill { r: radius });
        let r = r.grow(s.rim as f32);
        let n = s.inset as f32;
        // Rows of the shape's lower corners, counted from its bottom.
        let up = (r.bottom() - top).min(n);
        let v = (s.y as f32 + s.size as f32 - up, up);
        let part = |x: f32, w: f32| {
            let c = |t: f32| (t / ATLAS_SIZE as f32 * 65535.0).round() as u16;
            Uv { u0: c(s.x as f32 + x), v0: c(v.0), u1: c(s.x as f32 + x + w), v1: c(v.0 + v.1) }
        };
        for (x0, x1, u) in
            [(r.x, r.x + n, 0.0), (r.x + n, r.right() - n, -1.0), (r.right() - n, r.right(), n + 1.0)]
        {
            let w = end.min(x1) - x0;
            if w > 0.0 {
                let uv = if u < 0.0 { part(n + 0.5, 0.0) } else { part(u, w) };
                self.push(layer, Rect::new(x0, r.bottom() - up, w, up), uv, color, ATLAS);
            }
        }
    }

    /// Part of a ring with rounded ends, clockwise from the top. `sweep` is in turns. Made
    /// of slices of a whole ring, which share edges but never overlap, so it can be
    /// see-through; and since only the slices change, it can fill up without new artwork.
    pub fn arc(&mut self, layer: Layer, (cx, cy): (f32, f32), r: f32, t: f32, sweep: f32, color: [u8; 4]) {
        let q = |v: f32| (v * 4.0).round() as u16;
        let hoop = self.shape(Shape::Hoop { r4: q(r), t4: q(t) });
        let from = -PI * 0.5;
        let to = from + sweep.clamp(0.0, 1.0) * TAU;
        // Where a ray from the middle meets the edge of the square the ring is drawn in.
        let edge = |a: f32| {
            let (s, c) = a.sin_cos();
            let k = 1.0 / s.abs().max(c.abs());
            (c * k, s * k)
        };
        let mut a = from;
        while a < to - 1e-5 {
            // Up to the next corner or middle of a side, twice, makes two triangles.
            let next = |a: f32| (((a / FRAC_PI_4 + 1e-3).floor() + 1.0) * FRAC_PI_4).min(to);
            let (b, c) = (next(a), next(next(a)));
            self.slice(layer, hoop, (cx, cy), [edge(a), edge(b), (0.0, 0.0), edge(c)], color);
            a = c;
        }
        if sweep >= 1.0 {
            return;
        }
        let cap = self.shape(Shape::Disc { r4: q(t * 0.5) });
        for (a, ahead) in [(from, -1.0), (to, 1.0)] {
            let (s, c) = a.sin_cos();
            let (out, along) = ((c, s), (-s * ahead, c * ahead));
            let at = (cx + c * r, cy + s * r);
            let p = |o: f32, l: f32| (out.0 * o + along.0 * l, out.1 * o + along.1 * l);
            self.slice(layer, cap, at, [p(-1.0, 0.0), p(1.0, 0.0), p(-1.0, 1.0), p(1.0, 1.0)], color);
        }
    }

    /// Part of a round shape drawn at its own size about `at`. Corners are given from -1 to
    /// 1 across it. Being round, it may be turned, so a half may lie at any angle: only the
    /// distance from the middle matters, and that is kept.
    fn slice(&mut self, layer: Layer, s: Sprite, at: (f32, f32), corners: [(f32, f32); 4], color: [u8; 4]) {
        let half = s.size as f32 * 0.5;
        let warp = Warp {
            at: corners.map(|(x, y)| match self.turn {
                Some(t) => t.map(at.0 + x * half, at.1 + y * half),
                None => [at.0 + x * half, at.1 + y * half, 1.0],
            }),
            uv: corners.map(|(x, y)| {
                let c = |o: u32, v: f32| {
                    ((o as f32 + half + v * half) / ATLAS_SIZE as f32 * 65535.0).round() as u16
                };
                [c(s.x, x.clamp(-1.0, 1.0)), c(s.y, y.clamp(-1.0, 1.0))]
            }),
        };
        if color[3] > 0 {
            let quad =
                Quad { rect: Rect::default(), uv: Uv::FULL, color, tex: ATLAS, warp: Some(warp), gray: 0 };
            self.layers[layer as usize].push(quad);
        }
    }

    pub fn rect(&mut self, layer: Layer, rect: Rect, color: [u8; 4]) {
        let uv = self.atlas.white();
        self.push(layer, rect, uv, color, ATLAS);
    }

    pub fn image(&mut self, layer: Layer, rect: Rect, tex: TexId, alpha: f32) {
        self.push(layer, rect, Uv::FULL, Rgb::WHITE.a(alpha), tex);
    }

    /// A picture with only `color` of its colour, and `light` of its brightness, left.
    pub fn toned(&mut self, layer: Layer, rect: Rect, tex: TexId, alpha: f32, (color, light): (f32, f32)) {
        self.image(layer, rect, tex, alpha);
        if let Some(q) = self.layers[layer as usize].last_mut().filter(|q| q.tex == tex) {
            q.gray = ((1.0 - color) * 255.0).round() as u8;
            for c in &mut q.color[..3] {
                *c = (*c as f32 * light).round() as u8;
            }
        }
    }

    /// A thin circle of any size, made of short straight pieces: a whole one drawn once
    /// would take a new piece of the atlas for every size it grows through.
    pub fn circle(&mut self, layer: Layer, (cx, cy): (f32, f32), r: f32, t: f32, color: [u8; 4]) {
        const PIECES: usize = 64;
        let s = self.shape(Shape::Pill { w4: 32, h4: (t * 4.0).round() as u16, r4: 0 });
        let half = s.h as f32 * 0.5;
        let c = |v: f32| (v / ATLAS_SIZE as f32 * 65535.0).round() as u16;
        let u = c(s.x as f32 + s.size as f32 * 0.5);
        let (v0, v1) = (c(s.y as f32), c((s.y + s.h) as f32));
        let at = |i: usize, r: f32| {
            let (sin, cos) = (i as f32 / PIECES as f32 * TAU).sin_cos();
            [cx + cos * r, cy + sin * r, 1.0]
        };
        for i in 0..PIECES {
            let warp = Warp {
                at: [at(i, r + half), at(i + 1, r + half), at(i, r - half), at(i + 1, r - half)],
                uv: [[u, v0], [u, v0], [u, v1], [u, v1]],
            };
            let quad =
                Quad { rect: Rect::default(), uv: Uv::FULL, color, tex: ATLAS, warp: Some(warp), gray: 0 };
            self.layers[layer as usize].push(quad);
        }
    }

    pub fn round(&mut self, layer: Layer, rect: Rect, radius: u16, color: [u8; 4]) {
        if radius == 0 {
            return self.rect(layer, rect, color);
        }
        let r = radius.min((rect.w.min(rect.h) * 0.5) as u16);
        self.nine(layer, rect, Shape::Fill { r }, true, color);
    }

    pub fn ring(&mut self, layer: Layer, rect: Rect, radius: u16, thickness: f32, color: [u8; 4]) {
        let shape = Shape::Ring { r: radius, t4: (thickness * 4.0).round().max(4.0) as u16 };
        self.nine(layer, rect, shape, false, color);
    }

    /// Light spilling out of `rect` over `blur` pixels.
    pub fn glow(&mut self, layer: Layer, rect: Rect, radius: u16, blur: u16, color: [u8; 4]) {
        let shape = Shape::Glow { r: radius, blur };
        self.nine(layer, rect, shape, false, color);
    }

    pub fn icon(&mut self, layer: Layer, icon: Icon, cx: f32, cy: f32, px: f32, color: [u8; 4]) {
        let size = px.round().max(4.0);
        let s = self.shape(Shape::Icon { icon, px: size as u16 });
        let uv = Uv::from_px(s.x, s.y, s.size, s.size, ATLAS_SIZE);
        let at = Rect::new((cx - size * 0.5).round(), (cy - size * 0.5).round(), size, size);
        self.push(layer, at, uv, color, ATLAS);
    }

    fn shape(&mut self, shape: Shape) -> Sprite {
        self.atlas.shape(shape).unwrap_or_else(|| {
            // Full: start again. The caller notices the new generation and redraws.
            self.atlas.reset();
            self.atlas.shape(shape).expect("an empty atlas holds any shape")
        })
    }

    /// Stretches a shape's middle while keeping its corners at their true size.
    fn nine(&mut self, layer: Layer, r: Rect, shape: Shape, fill: bool, color: [u8; 4]) {
        let s = self.shape(shape);
        let r = r.grow(s.rim as f32);
        let n = s.inset as f32;
        // Boxes thinner than two corners squash the corners rather than overlap them.
        let (nx, ny) = (n.min(r.w * 0.5), n.min(r.h * 0.5));
        let xs = [r.x, r.x + nx, r.right() - nx, r.right()];
        let ys = [r.y, r.y + ny, r.bottom() - ny, r.bottom()];
        let t = [0, s.inset, s.inset + 1, s.size];
        for j in 0..3 {
            for i in 0..3 {
                if i == 1 && j == 1 && !fill {
                    continue;
                }
                let rect = Rect::new(xs[i], ys[j], xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
                let uv = Uv::from_px(s.x + t[i], s.y + t[j], t[i + 1] - t[i], t[j + 1] - t[j], ATLAS_SIZE);
                self.push(layer, rect, uv, color, ATLAS);
            }
        }
    }

    pub fn line(&mut self, text: &str, style: Style, max_width: f32) -> Rc<Run> {
        self.fonts.line(&mut self.atlas, text, style, max_width)
    }

    /// Draws a laid-out line with its left edge at `x` and its baseline at `y`.
    pub fn stamp(&mut self, layer: Layer, run: &Run, x: f32, y: f32, color: [u8; 4]) {
        if color[3] == 0 {
            return;
        }
        let turn = self.turn;
        let out = &mut self.layers[layer as usize];
        out.extend(run.glyphs.iter().map(|g| {
            let rect = Rect::new(x + g.x, y + g.y, g.w, g.h);
            Quad { rect, uv: g.uv, color, tex: ATLAS, warp: turn.map(|t| warp(&t, rect, g.uv)), gray: 0 }
        }));
    }

    pub fn host_text(&mut self, layer: Layer, t: HostText, x: f32, y: f32, color: [u8; 4]) {
        let at = Rect::new(x.round(), (y - t.ascent).round(), t.w, t.h);
        self.push(layer, at, Uv::FULL, color, t.tex);
    }
}

/// A flat rectangle, turned.
fn warp(t: &Turn, r: Rect, uv: Uv) -> Warp {
    Warp {
        at: [t.map(r.x, r.y), t.map(r.right(), r.y), t.map(r.x, r.bottom()), t.map(r.right(), r.bottom())],
        uv: [[uv.u0, uv.v0], [uv.u1, uv.v0], [uv.u0, uv.v1], [uv.u1, uv.v1]],
    }
}
