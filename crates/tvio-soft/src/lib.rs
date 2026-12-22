//! Reference renderer. Draws the same frames as the GPU, in plain Rust, following OpenGL's
//! sampling and blending rules. Tests compare against it, and so does the compatibility
//! check that runs on real devices: if a GPU disagrees with this, the GPU path is wrong.

use std::collections::HashMap;
use tvio_core::frame::{
    ATLAS, ATLAS_SIZE, Backdrop, Frame, LUMA, MESH_COLS, MESH_POINTS, MESH_ROWS, Quad, TexId, Upload, Warp,
};

struct Texture {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

pub struct Soft {
    w: usize,
    h: usize,
    out: Vec<u8>,
    atlas: Vec<u8>,
    textures: HashMap<TexId, Texture>,
}

impl Soft {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w: w as usize,
            h: h as usize,
            out: vec![0; (w * h * 4) as usize],
            atlas: vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            textures: HashMap::new(),
        }
    }

    /// The finished picture, RGBA8, top row first.
    pub fn pixels(&self) -> &[u8] {
        &self.out
    }

    pub fn textures(&self) -> usize {
        self.textures.len()
    }

    pub fn apply(&mut self, uploads: Vec<Upload>) {
        for u in uploads {
            match u {
                Upload::Atlas { x, y, w, h, coverage } => {
                    for (row, src) in coverage.chunks_exact(w as usize).take(h as usize).enumerate() {
                        let at = (y as usize + row) * ATLAS_SIZE as usize + x as usize;
                        self.atlas[at..at + w as usize].copy_from_slice(src);
                    }
                }
                Upload::Create { id, w, h, rgba } => {
                    assert_eq!(rgba.len(), (w * h * 4) as usize, "texture {id} has the wrong size");
                    self.textures.insert(id, Texture { w: w as usize, h: h as usize, rgba });
                }
                Upload::Delete { id } => {
                    assert!(self.textures.remove(&id).is_some(), "deleted unknown texture {id}");
                }
            }
        }
    }

    pub fn draw(&mut self, frame: &Frame) {
        assert_eq!((frame.width as usize, frame.height as usize), (self.w, self.h));
        match &frame.backdrop {
            Backdrop::Solid([r, g, b]) => {
                self.out.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[*r, *g, *b, 255]));
            }
            Backdrop::Picture(id) => {
                let t = &self.textures[id];
                assert_eq!((t.w, t.h), (self.w, self.h), "backdrop must match the screen");
                self.out.copy_from_slice(&t.rgba);
            }
            Backdrop::Light(mesh) => self.mesh(mesh),
        }
        for q in &frame.quads {
            self.quad(q);
        }
    }

    fn mesh(&mut self, mesh: &[[u16; 3]; MESH_POINTS]) {
        let stride = MESH_COLS + 1;
        for y in 0..self.h {
            let fy = (y as f32 + 0.5) * MESH_ROWS as f32 / self.h as f32;
            let (j, v) = ((fy as usize).min(MESH_ROWS - 1), fy.fract());
            for x in 0..self.w {
                let fx = (x as f32 + 0.5) * MESH_COLS as f32 / self.w as f32;
                let (i, u) = ((fx as usize).min(MESH_COLS - 1), fx.fract());
                let at = (y * self.w + x) * 4;
                for c in 0..3 {
                    let p = |jj: usize, ii: usize| mesh[jj * stride + ii][c] as f32;
                    let top = p(j, i) + (p(j, i + 1) - p(j, i)) * u;
                    let low = p(j + 1, i) + (p(j + 1, i + 1) - p(j + 1, i)) * u;
                    self.out[at + c] = ((top + (low - top) * v) / 257.0 + 0.5) as u8;
                }
                self.out[at + 3] = 255;
            }
        }
    }

    /// Two triangles in perspective. A pixel on an edge two of them share belongs to one.
    fn warped(&mut self, q: &Quad, warp: &Warp) {
        let art = self.textures.get(&q.tex).filter(|_| q.tex != ATLAS);
        assert!(art.is_some() || q.tex == ATLAS, "quad uses unknown texture {}", q.tex);
        let (tw, th) = art.map_or((ATLAS_SIZE as usize, ATLAS_SIZE as usize), |t| (t.w, t.h));
        let tint = q.color.map(|c| c as f32 / 255.0);
        for mut tri in [[0, 1, 2], [2, 1, 3]] {
            let cross = |a: usize, b: usize, x: f32, y: f32| {
                let (p, q) = (warp.at[a], warp.at[b]);
                (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
            };
            let mut area = cross(tri[0], tri[1], warp.at[tri[2]][0], warp.at[tri[2]][1]);
            if area < 0.0 {
                tri.swap(1, 2);
                area = -area;
            }
            if area <= 0.0 {
                continue;
            }
            let span = |k: usize, max: usize| {
                let v = tri.map(|i| warp.at[i][k]);
                let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
                (lo.floor().clamp(0.0, max as f32) as usize, hi.ceil().clamp(0.0, max as f32) as usize)
            };
            let ((x0, x1), (y0, y1)) = (span(0, self.w), span(1, self.h));
            // Each edge, opposite the corner it weighs, and whether it owns the pixels on it.
            let edges = [(tri[1], tri[2]), (tri[2], tri[0]), (tri[0], tri[1])];
            let owns = edges.map(|(a, b)| {
                let (p, q) = (warp.at[a], warp.at[b]);
                (p[1] == q[1] && q[0] > p[0]) || q[1] < p[1]
            });
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let k = edges.map(|(a, b)| cross(a, b, px, py));
                    if (0..3).any(|i| k[i] < 0.0 || (k[i] == 0.0 && !owns[i])) {
                        continue;
                    }
                    // Over distance, everything is a straight line across the screen.
                    let near: [f32; 3] = std::array::from_fn(|i| k[i] / area / warp.at[tri[i]][2]);
                    let sum = near[0] + near[1] + near[2];
                    let along = |c: usize, size: usize| {
                        let t: f32 = (0..3).map(|i| near[i] * warp.uv[tri[i]][c] as f32).sum();
                        let t = t / sum / 65535.0 * size as f32 - 0.5;
                        let hold = |v: f32| v.clamp(0.0, size as f32 - 1.0) as usize;
                        (hold(t.floor()), hold(t.floor() + 1.0), t - t.floor())
                    };
                    let ((ua, ub, tu), (ta, tb, tv)) = (along(0, tw), along(1, th));
                    let sample = |c: usize| -> f32 {
                        let at = |tx: usize, ty: usize| match art {
                            Some(t) => t.rgba[(ty * tw + tx) * 4 + c] as f32,
                            None => self.atlas[ty * tw + tx] as f32,
                        };
                        let top = at(ua, ta) + (at(ub, ta) - at(ua, ta)) * tu;
                        let low = at(ua, tb) + (at(ub, tb) - at(ua, tb)) * tu;
                        top + (low - top) * tv
                    };
                    let src =
                        if art.is_some() { toned([0, 1, 2, 3].map(sample), q.gray) } else { [sample(0); 4] };
                    let keep = 1.0 - src[3] * tint[3] / 255.0;
                    let dst = &mut self.out[(y * self.w + x) * 4..][..3];
                    for c in 0..3 {
                        dst[c] = (src[c] * tint[c] + dst[c] as f32 * keep + 0.5).min(255.0) as u8;
                    }
                }
            }
        }
    }

    fn quad(&mut self, q: &Quad) {
        if let Some(warp) = &q.warp {
            return self.warped(q, warp);
        }
        // A pixel is covered when its centre is inside the rectangle.
        let edge = |v: f32, max: usize| (v - 0.5).ceil().clamp(0.0, max as f32) as usize;
        let (x0, x1) = (edge(q.rect.x, self.w), edge(q.rect.right(), self.w));
        let (y0, y1) = (edge(q.rect.y, self.h), edge(q.rect.bottom(), self.h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (tw, th) = if q.tex == ATLAS {
            (ATLAS_SIZE as usize, ATLAS_SIZE as usize)
        } else {
            let t =
                self.textures.get(&q.tex).unwrap_or_else(|| panic!("quad uses unknown texture {}", q.tex));
            (t.w, t.h)
        };
        // Texel position and blend weight for each column, then each row.
        let axis = |from: usize, to: usize, start: f32, len: f32, a: u16, b: u16, size: usize| {
            let (a, b) = (a as f32 / 65535.0 * size as f32, b as f32 / 65535.0 * size as f32);
            (from..to)
                .map(|i| {
                    let t = a + (b - a) * (i as f32 + 0.5 - start) / len - 0.5;
                    let lo = t.floor();
                    let hold = |v: f32| v.clamp(0.0, size as f32 - 1.0) as usize;
                    (hold(lo), hold(lo + 1.0), t - lo)
                })
                .collect::<Vec<_>>()
        };
        let cols = axis(x0, x1, q.rect.x, q.rect.w, q.uv.u0, q.uv.u1, tw);
        let rows = axis(y0, y1, q.rect.y, q.rect.h, q.uv.v0, q.uv.v1, th);
        let tint = q.color.map(|c| c as f32 / 255.0);
        let art = self.textures.get(&q.tex).filter(|_| q.tex != ATLAS);
        for (y, &(ta, tb, tv)) in (y0..y1).zip(&rows) {
            let line = &mut self.out[(y * self.w + x0) * 4..(y * self.w + x1) * 4];
            for (dst, &(ua, ub, tu)) in line.chunks_exact_mut(4).zip(&cols) {
                let sample = |c: usize| -> f32 {
                    let at = |tx: usize, ty: usize| match art {
                        Some(t) => t.rgba[(ty * tw + tx) * 4 + c] as f32,
                        None => self.atlas[ty * tw + tx] as f32,
                    };
                    let top = at(ua, ta) + (at(ub, ta) - at(ua, ta)) * tu;
                    let low = at(ua, tb) + (at(ub, tb) - at(ua, tb)) * tu;
                    top + (low - top) * tv
                };
                let src =
                    if art.is_some() { toned([0, 1, 2, 3].map(sample), q.gray) } else { [sample(0); 4] };
                let keep = 1.0 - src[3] * tint[3] / 255.0;
                for c in 0..3 {
                    dst[c] = (src[c] * tint[c] + dst[c] as f32 * keep + 0.5).min(255.0) as u8;
                }
            }
        }
    }
}

/// Takes out some of a pixel's colour, as `Quad::gray` says.
fn toned(c: [f32; 4], gray: u8) -> [f32; 4] {
    let luma = c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2];
    let mix = |v: f32| v + (luma - v) * gray as f32 / 255.0;
    [mix(c[0]), mix(c[1]), mix(c[2]), c[3]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tvio_core::frame::Uv;
    use tvio_core::geom::Rect;

    fn frame(quads: Vec<Quad>) -> Frame {
        Frame { width: 8, height: 4, backdrop: Backdrop::Solid([10, 20, 30]), quads }
    }

    #[test]
    fn covers_exactly_the_pixels_whose_centres_are_inside() {
        let mut s = Soft::new(8, 4);
        s.apply(vec![Upload::Create { id: 5, w: 1, h: 1, rgba: vec![255; 4] }]);
        let rect = Rect::new(1.0, 1.0, 2.0, 1.0);
        s.draw(&frame(vec![Quad { rect, uv: Uv::FULL, color: [255; 4], tex: 5, warp: None, gray: 0 }]));
        let lit: Vec<usize> = (0..32).filter(|i| s.pixels()[i * 4] == 255).collect();
        assert_eq!(lit, [9, 10]);
    }

    #[test]
    fn blends_premultiplied_colour() {
        let mut s = Soft::new(8, 4);
        s.apply(vec![Upload::Create { id: 5, w: 1, h: 1, rgba: vec![255; 4] }]);
        let rect = Rect::new(0.0, 0.0, 8.0, 4.0);
        s.draw(&frame(vec![Quad {
            rect,
            uv: Uv::FULL,
            color: [128, 0, 0, 128],
            tex: 5,
            warp: None,
            gray: 0,
        }]));
        assert_eq!(s.pixels()[..3], [133, 10, 15]);
    }

    /// The corners of a rectangle, at these distances.
    fn warp(r: Rect, away: [f32; 4]) -> Warp {
        let xy = [[r.x, r.y], [r.right(), r.y], [r.x, r.bottom()], [r.right(), r.bottom()]];
        Warp {
            at: std::array::from_fn(|i| [xy[i][0], xy[i][1], away[i]]),
            uv: [[0, 0], [65535, 0], [0, 65535], [65535, 65535]],
        }
    }

    #[test]
    fn a_warp_that_is_flat_draws_like_any_other_quad() {
        let rgba: Vec<u8> = (0..16u32).flat_map(|i| [i as u8 * 15, 90, 255 - i as u8 * 9, 255]).collect();
        let rect = Rect::new(1.0, 0.0, 6.0, 4.0);
        let draw = |warp| {
            let mut s = Soft::new(8, 4);
            s.apply(vec![Upload::Create { id: 5, w: 4, h: 4, rgba: rgba.clone() }]);
            s.draw(&frame(vec![Quad { rect, uv: Uv::FULL, color: [128; 4], tex: 5, warp, gray: 0 }]));
            s.pixels().to_vec()
        };
        let (flat, warped) = (draw(None), draw(Some(warp(rect, [1.0; 4]))));
        // See-through, so a pixel drawn twice along the diagonal would show.
        assert!(flat.iter().zip(&warped).all(|(a, b)| a.abs_diff(*b) <= 1), "{flat:?} {warped:?}");
    }

    #[test]
    fn the_far_side_of_a_warp_is_squeezed() {
        // Half black, half white: seen turned away to the right, the middle of the picture
        // sits nearer the far edge than the middle of the screen.
        let mut s = Soft::new(8, 4);
        let rgba = [[0, 0, 0, 255], [255; 4]].concat();
        s.apply(vec![Upload::Create { id: 5, w: 2, h: 1, rgba }]);
        let w = warp(Rect::new(0.0, 0.0, 8.0, 4.0), [1.0, 3.0, 1.0, 3.0]);
        s.draw(&frame(vec![Quad {
            rect: Rect::default(),
            uv: Uv::FULL,
            color: [255; 4],
            tex: 5,
            warp: Some(w),
            gray: 0,
        }]));
        assert!(s.pixels()[8 * 4 + 4 * 4] < 128, "{:?}", &s.pixels()[32..64]);
    }
}
