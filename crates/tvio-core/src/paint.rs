//! Turns "a rounded panel here, some text there" into textured quads, in a few layers so
//! that everything sharing the atlas ends up in one draw call.

use crate::atlas::{Atlas, Shape, Sprite};
use crate::color::Rgb;
use crate::frame::{ATLAS, ATLAS_SIZE, Quad, TexId, Uv};
use crate::geom::Rect;
use crate::icons::Icon;
use crate::text::{Fonts, Run, Style};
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

#[derive(Default)]
pub struct Painter {
    pub atlas: Atlas,
    pub fonts: Fonts,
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
            self.layers[layer as usize].push(Quad { rect, uv, color, tex });
        }
    }

    pub fn rect(&mut self, layer: Layer, rect: Rect, color: [u8; 4]) {
        let uv = self.atlas.white();
        self.push(layer, rect, uv, color, ATLAS);
    }

    pub fn image(&mut self, layer: Layer, rect: Rect, tex: TexId, alpha: f32) {
        self.push(layer, rect, Uv::FULL, Rgb::WHITE.a(alpha), tex);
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
        let out = &mut self.layers[layer as usize];
        out.extend(run.glyphs.iter().map(|g| Quad {
            rect: Rect::new(x + g.x, y + g.y, g.w, g.h),
            uv: g.uv,
            color,
            tex: ATLAS,
        }));
    }

    pub fn host_text(&mut self, layer: Layer, t: HostText, x: f32, y: f32, color: [u8; 4]) {
        let at = Rect::new(x.round(), (y - t.ascent).round(), t.w, t.h);
        self.push(layer, at, Uv::FULL, color, t.tex);
    }
}
