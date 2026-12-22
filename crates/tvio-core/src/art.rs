//! Card artwork: resampled once to the exact size it is shown at, with its rounded corners
//! baked in, so drawing a card costs the GPU a single texture fetch per pixel.

use crate::color::{Rgb, dominant};
use crate::frame::{MESH_COLS, MESH_ROWS};
use crate::metrics::Metrics;

/// Finished art. Premultiplied RGBA8 with a one-pixel transparent rim: bilinear filtering
/// across the rim is what keeps edges smooth while a card grows or slides.
#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    /// Of the corners, in pixels, as asked for.
    pub radius: f32,
    /// The art's own colour, used for its focus ring and the light behind it.
    pub tint: Rgb,
}

pub const RIM: u32 = 1;

/// What a piece of art is for. The last four are the Halo layout's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtKind {
    Card,
    /// The same at the size of a spotlight's front card.
    Spotlight,
    /// An upright poster; for an app, a poster made from its icon.
    Poster,
    /// A blurred copy that lights the whole screen, one pixel for each point of the
    /// backdrop's grid. Its tint is the title's accent.
    Wash,
    /// An app's icon in the dock.
    Badge,
    /// An app's icon while it opens.
    Icon,
}

impl ArtKind {
    pub const ALL: [ArtKind; 6] =
        [ArtKind::Card, ArtKind::Spotlight, ArtKind::Poster, ArtKind::Wash, ArtKind::Badge, ArtKind::Icon];

    /// Whether an app's wide banner suits it better than its icon.
    pub fn wide(self) -> bool {
        matches!(self, ArtKind::Card | ArtKind::Spotlight)
    }

    /// The key a card's art of this kind is kept under, apart from its other kinds.
    pub fn key(self, tile: u64) -> u64 {
        match self {
            ArtKind::Card => tile,
            ArtKind::Spotlight => tile.rotate_left(29) ^ 0x5b07_11e1_5b07_11e1,
            other => tile.rotate_left(29 + other as u32) ^ 0x4a10_11e1_4a10_11e1,
        }
    }
}

/// Art of whichever kind `m` is for, from a picture.
pub fn from_picture(src: Pixels, m: &Metrics) -> Art {
    match m.art_kind {
        ArtKind::Wash => wash(src),
        _ => banner(src, m.art_w, m.art_h, m.art_radius),
    }
}

/// Art of whichever kind `m` is for, from an app's square icon.
pub fn from_icon(src: Pixels, m: &Metrics) -> Art {
    let (w, h, r) = (m.art_w, m.art_h, m.art_radius);
    match m.art_kind {
        ArtKind::Card | ArtKind::Spotlight => icon(src, w, h, r),
        ArtKind::Badge | ArtKind::Icon => {
            let tint = vivid(src);
            finish(resample(src, (0.0, 0.0, src.w as f32, src.h as f32), w, h), w, h, r, tint)
        }
        ArtKind::Poster => {
            let tint = vivid(src);
            finish(app_poster(src, tint, w, h), w, h, r, tint)
        }
        ArtKind::Wash => {
            let tint = vivid(src);
            let poster = app_poster(src, tint, 300, 450);
            let seen = Pixels { w: 300, h: 450, stride: 1200, data: &poster };
            Art { tint, ..wash(seen) }
        }
    }
}

/// Marks a packed card. Change the last digit when the layout or the look of art changes,
/// and every device will quietly make its art again.
const MAGIC: [u8; 4] = *b"tva2";
const HEADER: usize = 27;

impl Art {
    /// Bytes for a cache file. `stamp` identifies the version of the app it was made from.
    pub fn pack(&self, stamp: u64) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER + self.rgba.len() / 2);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&stamp.to_le_bytes());
        out.extend_from_slice(&self.w.to_le_bytes());
        out.extend_from_slice(&self.h.to_le_bytes());
        out.extend_from_slice(&self.radius.to_le_bytes());
        out.extend_from_slice(&[self.tint.0, self.tint.1, self.tint.2]);
        out.extend_from_slice(&lz4_flex::block::compress(&self.rgba));
        out
    }

    /// Reads a cache file back. Anything unexpected, such as an older stamp, another size or
    /// a damaged file, is simply not a hit.
    pub fn unpack(data: &[u8], stamp: u64, w: u32, h: u32, radius: f32) -> Option<Art> {
        let (head, body) = data.split_at_checked(HEADER)?;
        let same = head[..4] == MAGIC
            && head[4..12] == stamp.to_le_bytes()
            && head[12..16] == w.to_le_bytes()
            && head[16..20] == h.to_le_bytes()
            && head[20..24] == radius.to_le_bytes();
        let size = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        let rgba = same.then(|| lz4_flex::block::decompress(body, size).ok()).flatten()?;
        let tint = Rgb(head[24], head[25], head[26]);
        (rgba.len() == size).then_some(Art { w, h, rgba, radius, tint })
    }
}

/// Borrowed premultiplied RGBA8 pixels, as Android bitmaps and decoded PNGs provide.
#[derive(Clone, Copy)]
pub struct Pixels<'a> {
    pub w: u32,
    pub h: u32,
    /// Bytes per row; Android bitmaps may be padded.
    pub stride: usize,
    pub data: &'a [u8],
}

impl<'a> Pixels<'a> {
    pub fn new(w: u32, h: u32, stride: usize, data: &'a [u8]) -> Option<Self> {
        let need = stride.checked_mul(h.checked_sub(1)? as usize)?.checked_add(w as usize * 4)?;
        (w > 0 && stride >= w as usize * 4 && data.len() >= need).then_some(Self { w, h, stride, data })
    }

    fn row(&self, y: u32) -> &'a [u8] {
        let at = y as usize * self.stride;
        &self.data[at..at + self.w as usize * 4]
    }
}

/// Fills the card with a wide image, cropping whatever does not fit 16:9.
pub fn banner(src: Pixels, w: u32, h: u32, radius: f32) -> Art {
    let tint = tint_of(src);
    let (sw, sh) = (src.w as f32, src.h as f32);
    let want = w as f32 / h as f32;
    let (cw, ch) = if sw / sh > want { (sh * want, sh) } else { (sw, sw / want) };
    let scaled = resample(src, ((sw - cw) * 0.5, (sh - ch) * 0.5, cw, ch), w, h);
    // Banners with see-through areas get a quiet version of their own colour behind them.
    let under = tint.at_most(0.22);
    let mut out = canvas(w, h, |_, _| under);
    over(&mut out, w, 0, 0, &scaled, w, h);
    finish(out, w, h, radius, tint)
}

/// Centres a square icon on a card tinted to match it, for apps that ship no banner.
pub fn icon(src: Pixels, w: u32, h: u32, radius: f32) -> Art {
    let tint = tint_of(src);
    let side = (h as f32 * 0.62).round() as u32;
    let scaled = resample(src, (0.0, 0.0, src.w as f32, src.h as f32), side, side);
    let (top, bottom) = (tint.at_most(0.34), tint.at_most(0.18));
    let mut out = canvas(w, h, |_, y| top.mix(bottom, y as f32 / h as f32));
    over(&mut out, w, (w - side) / 2, (h - side) / 2, &scaled, side, side);
    finish(out, w, h, radius, tint)
}

/// The size a wash is blurred at.
const WASH: (u32, u32) = (96, 54);

/// Shrinks a picture until only its colours are left, blurs those, and reads them off at each
/// point of the backdrop's grid. Halo hangs it a little larger than the screen.
fn wash(src: Pixels) -> Art {
    let (w, h) = WASH;
    let (sw, sh) = (src.w as f32, src.h as f32);
    let want = w as f32 / h as f32;
    let (cw, ch) = if sw / sh > want { (sh * want, sh) } else { (sw, sw / want) };
    let small = resample(src, ((sw - cw) * 0.5, (sh - ch) * 0.5, cw, ch), w, h);
    let mut planes: [Vec<f32>; 3] =
        std::array::from_fn(|c| small.chunks_exact(4).map(|p| p[c] as f32 / 255.0).collect());
    for p in &mut planes {
        for _ in 0..3 {
            box_blur(p, w as usize, h as usize, 3);
        }
    }
    let at = |p: &[f32], u: f32, v: f32| {
        let (x, y) = (
            (u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0),
            (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0),
        );
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w as usize - 1), (y0 + 1).min(h as usize - 1));
        let row = |y: usize| {
            let (a, b) = (p[y * w as usize + x0], p[y * w as usize + x1]);
            a + (b - a) * x.fract()
        };
        row(y0) + (row(y1) - row(y0)) * y.fract()
    };
    // The most vivid spot of the blurred picture, a little more so.
    let mut best = (-1.0, [0.55, 0.3, 0.8]);
    for y in 0..18 {
        for x in 0..32 {
            let (u, v) = ((x as f32 + 0.5) / 32.0, (y as f32 + 0.5) / 18.0);
            let hsv = to_hsv([0, 1, 2].map(|c| at(&planes[c], u, v)));
            let score = hsv[1] * hsv[1] * hsv[2] * if hsv[2] < 0.25 { 0.4 } else { 1.0 };
            if score > best.0 {
                best = (score, hsv);
            }
        }
    }
    let (pw, ph) = (MESH_COLS as u32 + 1, MESH_ROWS as u32 + 1);
    let mut out = Vec::with_capacity((pw * ph * 4) as usize);
    for j in 0..ph {
        for i in 0..pw {
            let u = (i as f32 / MESH_COLS as f32 * 1920.0 + 80.0) / 2080.0;
            let v = (j as f32 / MESH_ROWS as f32 * 1080.0 + 80.0) / 1240.0;
            out.extend(planes.iter().map(|p| (at(p, u, v) * 255.0 + 0.5) as u8));
            out.push(255);
        }
    }
    finish(out, pw, ph, 0.0, brighten(best.1))
}

/// An app's own colour, bright enough to glow.
fn vivid(src: Pixels) -> Rgb {
    let c = tint_of(src);
    brighten(to_hsv([c.0, c.1, c.2].map(|c| c as f32 / 255.0)))
}

fn brighten([h, s, v]: [f32; 3]) -> Rgb {
    let (s, v) = ((s * 0.9 + 0.1).min(1.0), v.max(0.75));
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
    };
    Rgb(f(5.0), f(3.0), f(1.0))
}

/// Hue, saturation and value, all from 0 to 1.
fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, if max > 0.0 { d / max } else { 0.0 }, max]
}

/// A poster for an app, as Halo makes them: its icon on a glow of its own colour, over faint
/// scan lines. Its name is written on top when it is drawn.
fn app_poster(src: Pixels, tint: Rgb, w: u32, h: u32) -> Vec<u8> {
    let night = Rgb(11, 16, 32);
    let foot = night.mix(tint, 0.38);
    let k = w as f32 / 300.0;
    let (cx, cy, half) = (w as f32 * 0.5, h as f32 * 0.4, 75.0 * k);
    let r = 36.0 * k;
    // Signed distance to the icon's rounded box, moved down by `drop`.
    let outside = |x: f32, y: f32, drop: f32| {
        let (qx, qy) = ((x - cx).abs() - half + r, (y - cy - drop).abs() - half + r);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };
    let line = (6.0 * k).round().max(2.0) as u32;
    let mut out = canvas(w, h, |x, y| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let glow = 0.45 * (1.0 - (px - cx).hypot(py - cy) / (w as f32 * 0.75)).max(0.0);
        let mut c = night.mix(foot, py / h as f32).mix(tint, glow);
        if y % line == 0 {
            c = c.mix(Rgb::WHITE, 0.05);
        }
        let shadow = 0.6 * (0.5 - outside(px, py, 12.0 * k) / (48.0 * k)).clamp(0.0, 1.0);
        c.mix(Rgb::BLACK, shadow).mix(Rgb::BLACK, 0.4 * (0.5 - outside(px, py, 0.0)).clamp(0.0, 1.0))
    });
    let side = (half * 2.0).round() as u32;
    let mut face = resample(src, (0.0, 0.0, src.w as f32, src.h as f32), side, side);
    let (x0, y0) = ((cx - half).round() as u32, (cy - half).round() as u32);
    for (i, px) in face.chunks_exact_mut(4).enumerate() {
        let (x, y) = (x0 + i as u32 % side, y0 + i as u32 / side);
        let cover = (0.5 - outside(x as f32 + 0.5, y as f32 + 0.5, 0.0)).clamp(0.0, 1.0);
        px.iter_mut().for_each(|c| *c = (*c as f32 * cover + 0.5) as u8);
    }
    over(&mut out, w, x0, y0, &face, side, side);
    out
}

/// Averages each value with those within `r` of it, both ways. Edges repeat.
pub(crate) fn box_blur(px: &mut [f32], w: usize, h: usize, r: usize) {
    let mut line = vec![0.0; w.max(h)];
    let mut pass = |start: usize, step: usize, len: usize| {
        let at = |i: isize| start + i.clamp(0, len as isize - 1) as usize * step;
        let r = r as isize;
        let mut sum: f32 = (-r..=r).map(|i| px[at(i)]).sum();
        for i in 0..len as isize {
            line[i as usize] = sum / (2 * r + 1) as f32;
            sum += px[at(i + r + 1)] - px[at(i - r)];
        }
        for (i, v) in line[..len].iter().enumerate() {
            px[start + i * step] = v.max(0.0);
        }
    };
    (0..h).for_each(|y| pass(y * w, 1, w));
    (0..w).for_each(|x| pass(x, w, h));
}

/// Crops, dims and scrims a picture into a finished full-screen backdrop, so the renderer
/// copies it with blending off. The scrim keeps white text readable on any photo.
pub fn wallpaper(src: Pixels, w: u32, h: u32) -> Vec<u8> {
    let (sw, sh) = (src.w as f32, src.h as f32);
    let want = w as f32 / h as f32;
    let (cw, ch) = if sw / sh > want { (sh * want, sh) } else { (sw, sw / want) };
    let mut out = resample(src, ((sw - cw) * 0.5, (sh - ch) * 0.5, cw, ch), w, h);
    for (y, row) in out.chunks_exact_mut(w as usize * 4).enumerate() {
        let t = y as f32 / h as f32;
        // Darker towards the bottom, where the rows are.
        let k = ((0.62 - 0.30 * t) * 256.0) as u32;
        for px in row.chunks_exact_mut(4) {
            for c in &mut px[..3] {
                *c = ((*c as u32 * k) >> 8) as u8;
            }
            px[3] = 255;
        }
    }
    out
}

fn tint_of(src: Pixels) -> Rgb {
    if src.stride == src.w as usize * 4 {
        return dominant(&src.data[..src.stride * src.h as usize]);
    }
    let packed: Vec<u8> = (0..src.h).flat_map(|y| src.row(y).iter().copied()).collect();
    dominant(&packed)
}

fn canvas(w: u32, h: u32, color: impl Fn(u32, u32) -> Rgb) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = color(x, y);
            out.extend_from_slice(&[c.0, c.1, c.2, 255]);
        }
    }
    out
}

/// Premultiplied source-over.
fn over(dst: &mut [u8], dw: u32, x0: u32, y0: u32, src: &[u8], sw: u32, sh: u32) {
    for y in 0..sh {
        let d = (((y0 + y) * dw + x0) * 4) as usize;
        let s = (y * sw * 4) as usize;
        let n = (sw * 4) as usize;
        for (d, s) in dst[d..d + n].chunks_exact_mut(4).zip(src[s..s + n].chunks_exact(4)) {
            let keep = 255 - s[3] as u32;
            for i in 0..4 {
                d[i] = (s[i] as u32 + (d[i] as u32 * keep + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// Bakes in the corners and adds the transparent rim.
fn finish(body: Vec<u8>, w: u32, h: u32, radius: f32, tint: Rgb) -> Art {
    let (tw, th) = (w + 2 * RIM, h + 2 * RIM);
    let mut rgba = vec![0u8; (tw * th * 4) as usize];
    let r = radius.min(w.min(h) as f32 * 0.5);
    for y in 0..h {
        let d = (((y + RIM) * tw + RIM) * 4) as usize;
        let s = (y * w * 4) as usize;
        let n = (w * 4) as usize;
        rgba[d..d + n].copy_from_slice(&body[s..s + n]);
        let dy = corner(y, h, r);
        if dy <= 0.0 {
            continue;
        }
        let row = &mut rgba[d..d + n];
        for x in 0..r.ceil() as u32 {
            let cover = (r - corner(x, w, r).hypot(dy) + 0.5).clamp(0.0, 1.0);
            for px in [x, w - 1 - x] {
                let i = (px * 4) as usize;
                for c in &mut row[i..i + 4] {
                    *c = (*c as f32 * cover + 0.5) as u8;
                }
            }
        }
    }
    Art { w: tw, h: th, rgba, radius, tint }
}

/// How far a pixel centre is into the corner zone along one axis; negative when clear of it.
fn corner(i: u32, len: u32, r: f32) -> f32 {
    let c = i as f32 + 0.5;
    r - c.min(len as f32 - c)
}

/// Separable triangle filter over the source region `(x, y, w, h)`. Widens when shrinking,
/// so detail is averaged rather than skipped, and becomes bilinear when enlarging.
fn resample(src: Pixels, region: (f32, f32, f32, f32), w: u32, h: u32) -> Vec<u8> {
    let (rx, ry, rw, rh) = region;
    let across = weights(rx, rw, src.w, w);
    let down = weights(ry, rh, src.h, h);
    let first = down.first().map_or(0, |c| c.0);
    let last = down.iter().map(|c| c.0 + c.1.len()).max().unwrap_or(0);
    // Horizontal pass, only for the source rows the vertical pass will read.
    let mut mid = vec![0f32; (last - first) * w as usize * 4];
    for (y, out) in (first..last).zip(mid.chunks_exact_mut(w as usize * 4)) {
        let row = src.row(y as u32);
        for ((start, ws), px) in across.iter().zip(out.chunks_exact_mut(4)) {
            let mut sum = [0f32; 4];
            for (&k, s) in ws.iter().zip(row[start * 4..].chunks_exact(4)) {
                for i in 0..4 {
                    sum[i] += k * s[i] as f32;
                }
            }
            px.copy_from_slice(&sum);
        }
    }
    let line = w as usize * 4;
    let mut out = Vec::with_capacity(line * h as usize);
    let mut acc = vec![0f32; line];
    for (start, ws) in &down {
        acc.fill(0.0);
        for (i, &k) in ws.iter().enumerate() {
            let at = (start - first + i) * line;
            for (a, &m) in acc.iter_mut().zip(&mid[at..at + line]) {
                *a += k * m;
            }
        }
        out.extend(acc.iter().map(|&v| (v + 0.5) as u8));
    }
    out
}

fn weights(origin: f32, extent: f32, src: u32, dst: u32) -> Vec<(usize, Vec<f32>)> {
    let ratio = extent / dst as f32;
    let reach = ratio.max(1.0);
    (0..dst)
        .map(|i| {
            let c = origin + (i as f32 + 0.5) * ratio;
            let lo = ((c - reach).floor().max(0.0) as usize).min(src as usize - 1);
            let hi = ((c + reach).ceil().min(src as f32) as usize).max(lo + 1);
            let mut ws: Vec<f32> =
                (lo..hi).map(|s| (1.0 - (s as f32 + 0.5 - c).abs() / reach).max(0.0)).collect();
            let sum: f32 = ws.iter().sum();
            if sum > 0.0 {
                ws.iter_mut().for_each(|k| *k /= sum);
            } else {
                ws[0] = 1.0;
            }
            (lo, ws)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        px.repeat((w * h) as usize)
    }

    fn at(a: &Art, x: u32, y: u32) -> &[u8] {
        let i = ((y * a.w + x) * 4) as usize;
        &a.rgba[i..i + 4]
    }

    #[test]
    fn a_flat_banner_stays_flat() {
        let data = flat(320, 180, [200, 40, 30, 255]);
        let a = banner(Pixels::new(320, 180, 1280, &data).unwrap(), 295, 166, 15.0);
        assert_eq!((a.w, a.h), (297, 168));
        assert_eq!(at(&a, 148, 84), [200, 40, 30, 255]);
        assert_eq!(at(&a, 148, 1), [200, 40, 30, 255]);
    }

    #[test]
    fn a_wash_keeps_the_colours_and_picks_the_most_vivid() {
        // Grey, with one orange corner.
        let data: Vec<u8> = (0..320 * 180u32)
            .flat_map(|i| if i % 320 > 220 && i / 320 < 80 { [230, 120, 30, 255] } else { [90, 90, 90, 255] })
            .collect();
        let m = Metrics::new(1920, 1080, &crate::config::Look::default()).for_art(ArtKind::Wash);
        let a = from_picture(Pixels::new(320, 180, 1280, &data).unwrap(), &m);
        assert_eq!((a.w, a.h), (MESH_COLS as u32 + 3, MESH_ROWS as u32 + 3));
        assert!(a.tint.0 > 180 && a.tint.2 < 90, "{:?}", a.tint);
        let (corner, far) = (at(&a, 31, 2), at(&a, 3, 17));
        assert!(corner[0] > corner[2] + 100 && far[0].abs_diff(far[2]) < 3, "{corner:?} {far:?}");
    }

    #[test]
    fn colours_survive_hue_and_back() {
        for c in [[1.0, 0.2, 0.2], [0.2, 1.0, 0.4], [0.3, 0.2, 1.0], [1.0, 0.9, 0.2], [0.9, 0.2, 1.0]] {
            let [h, s, v] = to_hsv(c);
            let b = brighten([h, (s - 0.1) / 0.9, v]);
            let back = [b.0, b.1, b.2].map(|v| v as f32 / 255.0);
            assert!((0..3).all(|i| (back[i] - c[i]).abs() < 0.01), "{c:?} came back {back:?}");
        }
    }

    #[test]
    fn corners_and_rim_are_transparent() {
        let data = flat(320, 180, [200, 40, 30, 255]);
        let a = banner(Pixels::new(320, 180, 1280, &data).unwrap(), 295, 166, 15.0);
        for (x, y) in [(0, 0), (1, 1), (295, 1), (1, 166), (295, 166), (148, 0), (0, 84)] {
            assert_eq!(at(&a, x, y)[3], 0, "at {x},{y}");
        }
        let square = banner(Pixels::new(320, 180, 1280, &data).unwrap(), 295, 166, 0.0);
        assert_eq!(at(&square, 1, 1)[3], 255);
    }

    #[test]
    fn colour_never_exceeds_alpha() {
        let mut data = Vec::new();
        for i in 0..96 * 96u32 {
            let a = (i % 256) as u8;
            data.extend_from_slice(&[a, a / 2, 0, a]);
        }
        let art = icon(Pixels::new(96, 96, 384, &data).unwrap(), 295, 166, 15.0);
        assert!(art.rgba.chunks_exact(4).all(|p| p[0].max(p[1]).max(p[2]) <= p[3]));
    }

    #[test]
    fn cached_art_comes_back_exactly_or_not_at_all() {
        let data = flat(320, 180, [200, 40, 30, 255]);
        let a = banner(Pixels::new(320, 180, 1280, &data).unwrap(), 295, 166, 15.0);
        let packed = a.pack(77);
        assert!(packed.len() < a.rgba.len() / 10, "flat art should pack small, not {}", packed.len());
        assert_eq!(Art::unpack(&packed, 77, a.w, a.h, 15.0).as_ref(), Some(&a));
        assert_eq!(Art::unpack(&packed, 78, a.w, a.h, 15.0), None, "the app was updated");
        assert_eq!(Art::unpack(&packed, 77, a.w + 1, a.h, 15.0), None, "cards changed size");
        assert_eq!(Art::unpack(&packed, 77, a.w, a.h, 0.0), None, "corners changed");
        for cut in [0, 3, HEADER, HEADER + 1, packed.len() / 2, packed.len() - 1] {
            assert_eq!(Art::unpack(&packed[..cut], 77, a.w, a.h, 15.0), None, "cut at {cut}");
        }
        for i in 0..packed.len() {
            let mut bad = packed.clone();
            bad[i] ^= 0x55;
            // Must not panic; a flipped colour byte is allowed to slip through.
            let _ = Art::unpack(&bad, 77, a.w, a.h, 15.0);
        }
    }

    #[test]
    fn odd_shapes_and_sizes_work() {
        for (w, h) in [(1, 1), (1, 500), (500, 1), (3, 2), (2000, 100)] {
            let data = flat(w, h, [10, 200, 90, 255]);
            let p = Pixels::new(w, h, w as usize * 4, &data).unwrap();
            assert_eq!(at(&banner(p, 40, 22, 4.0), 20, 11), [10, 200, 90, 255], "{w}x{h}");
            icon(p, 40, 22, 4.0);
            assert_eq!(wallpaper(p, 32, 18).len(), 32 * 18 * 4);
        }
    }

    #[test]
    fn padded_rows_are_respected() {
        let mut data = Vec::new();
        for _ in 0..4 {
            data.extend_from_slice(&[50, 60, 70, 255].repeat(4));
            data.extend_from_slice(&[255; 8]);
        }
        let a = banner(Pixels::new(4, 4, 24, &data).unwrap(), 16, 9, 0.0);
        assert_eq!(at(&a, 8, 4), [50, 60, 70, 255]);
    }

    #[test]
    fn short_buffers_are_refused() {
        assert!(Pixels::new(10, 10, 40, &[0; 399]).is_none());
        assert!(Pixels::new(10, 10, 39, &[0; 400]).is_none());
        assert!(Pixels::new(0, 10, 40, &[0; 400]).is_none());
        assert!(Pixels::new(10, 0, 40, &[0; 400]).is_none());
    }
}
