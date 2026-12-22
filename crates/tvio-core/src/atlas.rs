//! One coverage texture holding every glyph, icon, rounded corner, ring and glow.
//!
//! Shapes are rasterised here once, on the CPU, at the exact size they are shown. Drawing
//! a rounded rectangle is then nine quads sampling this texture, with no per-pixel maths
//! on the GPU. That is what keeps rounded corners free on hardware where clipping or
//! distance-field shaders are the difference between smooth and juddering.

use crate::frame::{ATLAS_SIZE, Upload, Uv};
use crate::icons::{self, Icon};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// Filled rounded rectangle, radius in pixels.
    Fill {
        r: u16,
    },
    /// Outline drawn inside the edge. Thickness is in quarter pixels.
    Ring {
        r: u16,
        t4: u16,
    },
    /// Soft light around a rounded rectangle, fading out over `blur` pixels.
    Glow {
        r: u16,
        blur: u16,
    },
    Icon {
        icon: Icon,
        px: u16,
    },
    /// A whole ring, thickness `t4` about a circle of radius `r4`, both in quarter pixels.
    Hoop {
        r4: u16,
        t4: u16,
    },
    /// A whole disc, radius in quarter pixels.
    Disc {
        r4: u16,
    },
    /// A small rounded box drawn whole, in quarter pixels, so that it can be any size.
    Pill {
        w4: u16,
        h4: u16,
        r4: u16,
    },
    /// A rounded box this tall whose colour thins out downwards to a `last`th of 255.
    Fade {
        r: u16,
        h: u16,
        last: u8,
    },
    /// A rounded box of this size, blurred, in a box `margin` larger all round. Made at a
    /// quarter of its size, which cannot be told apart once it is stretched.
    Soft {
        w: u16,
        h: u16,
        margin: u16,
        r: u16,
        blur: u16,
    },
    /// A cog, for the Halo layout's settings button.
    Cog {
        px: u16,
    },
}

/// A packed shape.
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub x: u32,
    pub y: u32,
    pub size: u32,
    pub h: u32,
    /// Nine-slice border in pixels; 0 means the shape is drawn whole.
    pub inset: u32,
    /// How far the bitmap extends beyond the box it represents. At least one transparent
    /// pixel, so filtering keeps edges smooth when a shape sits between pixels.
    pub rim: u32,
}

/// A rasterised shape on its way into the atlas.
struct Tile {
    size: u32,
    h: u32,
    inset: u32,
    rim: u32,
    coverage: Vec<u8>,
}

struct Shelf {
    y: u32,
    h: u32,
    x: u32,
}

pub struct Atlas {
    shelves: Vec<Shelf>,
    next_y: u32,
    shapes: HashMap<Shape, Sprite>,
    pending: Vec<Upload>,
    /// Bumped whenever the atlas is emptied, so cached coordinates can be recognised as stale.
    generation: u32,
}

const WHITE: u32 = 4;

impl Default for Atlas {
    fn default() -> Self {
        Self::new()
    }
}

impl Atlas {
    pub fn new() -> Self {
        let mut a = Self {
            shelves: Vec::new(),
            next_y: 0,
            shapes: HashMap::new(),
            pending: Vec::new(),
            generation: 0,
        };
        a.reserve_white();
        a
    }

    /// A solid block at the origin, so plain rectangles are ordinary quads too.
    fn reserve_white(&mut self) {
        let at = self.add(WHITE, WHITE, vec![255; (WHITE * WHITE) as usize]);
        debug_assert_eq!(at, Some((0, 0)));
    }

    /// Coordinates of a single solid texel, away from the block's edges.
    pub fn white(&self) -> Uv {
        Uv::from_px(WHITE / 2, WHITE / 2, 0, 0, ATLAS_SIZE)
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Forgets everything. Used when the atlas fills up or the GL context is lost.
    pub fn reset(&mut self) {
        self.shelves.clear();
        self.shapes.clear();
        self.pending.clear();
        self.next_y = 0;
        self.generation += 1;
        self.reserve_white();
    }

    pub fn take_uploads(&mut self, out: &mut Vec<Upload>) {
        out.append(&mut self.pending);
    }

    /// Packs a bitmap and queues its upload. Returns `None` when there is no room left.
    pub fn add(&mut self, w: u32, h: u32, coverage: Vec<u8>) -> Option<(u32, u32)> {
        debug_assert_eq!(coverage.len(), (w * h) as usize);
        // An empty texel between them keeps bilinear sampling from picking up the neighbours.
        // It has to be sent too: after a reset, something old is still there.
        let (pw, ph) = (w + 1, h + 1);
        if pw > ATLAS_SIZE {
            return None;
        }
        let shelf = self
            .shelves
            .iter_mut()
            .filter(|s| s.h >= ph && s.h <= ph + ph / 2 + 4 && s.x + pw <= ATLAS_SIZE)
            .min_by_key(|s| s.h);
        let (x, y, tall) = match shelf {
            Some(s) => {
                let at = (s.x, s.y, s.h);
                s.x += pw;
                at
            }
            None => {
                if self.next_y + ph > ATLAS_SIZE {
                    return None;
                }
                let y = self.next_y;
                self.next_y += ph;
                self.shelves.push(Shelf { y, h: ph, x: pw });
                // What is shorter than the shelf doesn't reach its last line, and the next
                // shelf starts right under it.
                let empty = vec![0; ATLAS_SIZE as usize];
                self.pending.push(Upload::Atlas {
                    x: 0,
                    y: y + ph - 1,
                    w: ATLAS_SIZE,
                    h: 1,
                    coverage: empty,
                });
                (0, y, ph)
            }
        };
        // As tall as the shelf, for a taller neighbour to its right.
        let mut padded = vec![0; (pw * tall) as usize];
        for (to, from) in padded.chunks_exact_mut(pw as usize).zip(coverage.chunks_exact(w as usize)) {
            to[..w as usize].copy_from_slice(from);
        }
        self.pending.push(Upload::Atlas { x, y, w: pw, h: tall, coverage: padded });
        Some((x, y))
    }

    /// Looks a shape up, rasterising it on first use. `None` means the atlas is full.
    pub fn shape(&mut self, shape: Shape) -> Option<Sprite> {
        if let Some(s) = self.shapes.get(&shape) {
            return Some(*s);
        }
        let Tile { size, h, inset, rim, coverage } = rasterise(shape);
        let (x, y) = self.add(size, h, coverage)?;
        let sprite = Sprite { x, y, size, h, inset, rim };
        self.shapes.insert(shape, sprite);
        Some(sprite)
    }
}

/// Signed distance from a point to a rounded square centred on the origin.
fn rounded_box(px: f32, py: f32, half: f32, r: f32) -> f32 {
    let qx = px.abs() - (half - r);
    let qy = py.abs() - (half - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// The same for a box that need not be square.
fn box_distance(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let (qx, qy) = (px.abs() - (hw - r), py.abs() - (hh - r));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Evaluates a coverage function at the middle of every texel.
fn grid(w: u32, h: u32, cover: impl Fn(f32, f32) -> u8) -> Vec<u8> {
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| cover(x as f32 + 0.5, y as f32 + 0.5))
        .collect()
}

/// A shape about a point, reaching `r` from it, as a function of the distance.
fn round(r: f32, cover: impl Fn(f32) -> u8) -> Tile {
    let size = (r.ceil() as u32 + 1) * 2;
    let mid = size as f32 * 0.5;
    let coverage = grid(size, size, |x, y| cover((x - mid).hypot(y - mid)));
    Tile { size, h: size, inset: 0, rim: 0, coverage }
}

fn rasterise(shape: Shape) -> Tile {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    match shape {
        Shape::Fill { r } => nine_slice(r as u32, r as f32, 1, |d| byte(0.5 - d)),
        Shape::Ring { r, t4 } => {
            let t = t4 as f32 / 4.0;
            let corner = (r as u32).max(t.ceil() as u32);
            nine_slice(corner, r as f32, 1, |d| byte((0.5 - d).min(d + t + 0.5)))
        }
        Shape::Glow { r, blur } => nine_slice(r as u32, r as f32, blur as u32, |d| {
            let k = (1.0 - d.max(0.0) / blur as f32).max(0.0);
            byte(k * k * k)
        }),
        Shape::Icon { icon, px } => {
            let size = px as u32;
            Tile { size, h: size, inset: 0, rim: 0, coverage: icons::rasterise(icon, size) }
        }
        Shape::Hoop { r4, t4 } => {
            let (r, t) = (r4 as f32 / 4.0, t4 as f32 / 8.0);
            round(r + t, |d| byte(t + 0.5 - (d - r).abs()))
        }
        Shape::Disc { r4 } => {
            let r = r4 as f32 / 4.0;
            round(r, |d| byte(r + 0.5 - d))
        }
        Shape::Pill { w4, h4, r4 } => {
            let (w, h, r) = (w4 as f32 / 4.0, h4 as f32 / 4.0, r4 as f32 / 4.0);
            let (tw, th) = (w.ceil() as u32 + 2, h.ceil() as u32 + 2);
            let coverage = grid(tw, th, |x, y| {
                byte(0.5 - box_distance(x - tw as f32 * 0.5, y - th as f32 * 0.5, w * 0.5, h * 0.5, r))
            });
            Tile { size: tw, h: th, inset: 0, rim: 1, coverage }
        }
        Shape::Fade { r, h, last } => {
            let inset = r as u32 + 2;
            let (tw, th) = (inset * 2 + 1, h as u32 + 2);
            let coverage = grid(tw, th, |x, y| {
                let (hw, hh) = (tw as f32 * 0.5 - 1.0, h as f32 * 0.5);
                let d = box_distance(x - tw as f32 * 0.5, y - th as f32 * 0.5, hw, hh, r as f32);
                let down = ((y - 1.0) / h as f32).clamp(0.0, 1.0);
                byte((0.5 - d).clamp(0.0, 1.0) * (1.0 + (last as f32 / 255.0 - 1.0) * down))
            });
            Tile { size: tw, h: th, inset, rim: 1, coverage }
        }
        Shape::Soft { w, h, margin, r, blur } => {
            let q = |v: u16| v as f32 / 4.0;
            let (tw, th) = ((w + 2 * margin) as u32 / 4, (h + 2 * margin) as u32 / 4);
            let mut c: Vec<f32> = Vec::with_capacity((tw * th) as usize);
            let (cx, cy) = (q(margin) + q(w) * 0.5, q(margin) + q(h) * 0.5);
            for y in 0..th {
                for x in 0..tw {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    c.push((0.5 - box_distance(dx, dy, q(w) * 0.5, q(h) * 0.5, q(r))).clamp(0.0, 1.0));
                }
            }
            // Three box blurs are as good as a true one.
            let reach = (blur as usize / 8).max(1);
            for _ in 0..3 {
                crate::art::box_blur(&mut c, tw as usize, th as usize, reach);
            }
            Tile { size: tw, h: th, inset: 0, rim: 0, coverage: c.into_iter().map(byte).collect() }
        }
        Shape::Cog { px } => {
            let size = px as u32;
            Tile { size, h: size, inset: 0, rim: 0, coverage: icons::cog(size) }
        }
    }
}

/// Evaluates a coverage function over four corners and a one-texel middle that stretches.
fn nine_slice(corner: u32, r: f32, rim: u32, cover: impl Fn(f32) -> u8) -> Tile {
    // One spare column beyond the corner makes the stretched middle identical to its
    // neighbour, so filtering across the join shows no seam.
    let inset = corner + rim + 1;
    let size = inset * 2 + 1;
    let mid = size as f32 * 0.5;
    let half = mid - rim as f32;
    let mut coverage = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = rounded_box(x as f32 + 0.5 - mid, y as f32 + 0.5 - mid, half, r);
            coverage.push(cover(d));
        }
    }
    Tile { size, h: size, inset, rim, coverage }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_fades_out_before_its_edge() {
        for shape in [crate::halo::POSTER_GLOW, crate::halo::ICON_GLOW] {
            let t = rasterise(shape);
            let (w, h) = (t.size as usize, t.h as usize);
            let edge = |i: usize| i.is_multiple_of(w) || i % w == w - 1 || i / w == 0 || i / w == h - 1;
            let most = (0..w * h).filter(|&i| edge(i)).map(|i| t.coverage[i]).max();
            assert_eq!(most, Some(0), "{shape:?} is cut off");
        }
    }

    /// After a reset the texture still has everything from before in it, which must not show
    /// around the edges of what is drawn larger or at an angle.
    #[test]
    fn nothing_old_is_left_around_a_sprite() {
        const N: usize = ATLAS_SIZE as usize;
        let mut a = Atlas::new();
        a.reset();
        let mut texture = vec![255u8; N * N];
        let mut placed = Vec::new();
        for i in 0..400u32 {
            let (w, h) = (3 + i * 7 % 61, 3 + i * 13 % 47);
            let (x, y) = a.add(w, h, vec![9; (w * h) as usize]).unwrap();
            placed.push((x as usize, y as usize, w as usize, h as usize));
        }
        let mut uploads = Vec::new();
        a.take_uploads(&mut uploads);
        for u in uploads {
            let Upload::Atlas { x, y, w, h, coverage } = u else { panic!("only the atlas") };
            for (j, line) in coverage.chunks_exact(w as usize).enumerate() {
                let at = (y as usize + j) * N + x as usize;
                texture[at..at + line.len()].copy_from_slice(line);
            }
            assert_eq!(coverage.len(), (w * h) as usize);
        }
        for (x, y, w, h) in placed {
            for v in y.saturating_sub(1)..(y + h + 1).min(N) {
                for u in x.saturating_sub(1)..(x + w + 1).min(N) {
                    let inside = (x..x + w).contains(&u) && (y..y + h).contains(&v);
                    let want = if inside { 9 } else { 0 };
                    assert_eq!(texture[v * N + u], want, "at {u},{v} by the {w}x{h} one at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn packed_rectangles_never_overlap() {
        let mut a = Atlas::new();
        let mut placed: Vec<(u32, u32, u32, u32)> = vec![(0, 0, WHITE, WHITE)];
        let mut n = 1u32;
        loop {
            n = n.wrapping_mul(1103515245).wrapping_add(12345);
            let (w, h) = (4 + (n >> 8) % 60, 4 + (n >> 16) % 60);
            let Some((x, y)) = a.add(w, h, vec![0; (w * h) as usize]) else { break };
            assert!(x + w <= ATLAS_SIZE && y + h <= ATLAS_SIZE);
            for &(ox, oy, ow, oh) in &placed {
                assert!(x >= ox + ow || ox >= x + w || y >= oy + oh || oy >= y + h);
            }
            placed.push((x, y, w, h));
        }
        let used: u32 = placed.iter().map(|p| p.2 * p.3).sum();
        assert!(used > ATLAS_SIZE * ATLAS_SIZE / 2, "packs poorly: {used} texels");
    }

    #[test]
    fn a_filled_corner_is_empty_outside_and_solid_inside() {
        let Tile { size, inset, coverage: px, .. } = rasterise(Shape::Fill { r: 12 });
        assert_eq!(size, inset * 2 + 1);
        assert_eq!(px[0], 0);
        assert_eq!(px[(size * inset + inset) as usize], 255);
        // The stretched middle column must match its neighbour or edges would show seams.
        for y in 0..size {
            let row = (y * size + inset) as usize;
            assert_eq!(px[row], px[row - 1]);
        }
    }

    #[test]
    fn a_ring_is_hollow() {
        let Tile { size, inset, coverage: px, .. } = rasterise(Shape::Ring { r: 12, t4: 12 });
        assert_eq!(px[(size * inset + inset) as usize], 0);
        assert!(px[(size * inset + 1) as usize] > 200);
    }

    #[test]
    fn a_full_atlas_reports_it_and_reset_recovers() {
        let mut a = Atlas::new();
        while a.add(200, 200, vec![0; 40_000]).is_some() {}
        assert!(a.add(200, 200, vec![0; 40_000]).is_none());
        let before = a.generation();
        a.reset();
        assert_ne!(a.generation(), before);
        assert!(a.add(200, 200, vec![0; 40_000]).is_some());
    }
}
