//! Colour helpers. All quads carry premultiplied RGBA8.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const WHITE: Rgb = Rgb(255, 255, 255);
    pub const BLACK: Rgb = Rgb(0, 0, 0);

    /// Premultiplied RGBA at the given opacity.
    pub fn a(self, alpha: f32) -> [u8; 4] {
        let a = alpha.clamp(0.0, 1.0);
        let m = |c: u8| (c as f32 * a + 0.5) as u8;
        [m(self.0), m(self.1), m(self.2), (a * 255.0 + 0.5) as u8]
    }

    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t + 0.5) as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    /// Rec. 709 luma on gamma-encoded values: cheap, and good enough to rank contrast.
    pub fn luma(self) -> f32 {
        (0.2126 * self.0 as f32 + 0.7152 * self.1 as f32 + 0.0722 * self.2 as f32) / 255.0
    }

    /// Mixes towards white until the colour is at least `min` bright, so a focus ring made
    /// from a dark app colour is still visible across a room.
    pub fn at_least(self, min: f32) -> Rgb {
        let l = self.luma();
        if l >= min {
            return self;
        }
        self.mix(Rgb::WHITE, (min - l) / (1.0 - l))
    }

    /// Mixes towards black until the colour is at most `max` bright.
    pub fn at_most(self, max: f32) -> Rgb {
        let l = self.luma();
        if l <= max {
            return self;
        }
        self.mix(Rgb::BLACK, 1.0 - max / l)
    }

    /// Relative luminance as WCAG defines it, for checking that text can be read.
    pub fn luminance(self) -> f32 {
        let lin = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }

    /// WCAG contrast ratio, from 1 to 21. AA asks for 4.5 for text, 3 for large text and
    /// for marks such as a focus ring.
    pub fn contrast(self, other: Rgb) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Of `self` and `other`, the one that reads better on `ground`.
    pub fn or_on(self, other: Rgb, ground: Rgb) -> Rgb {
        if other.contrast(ground) > self.contrast(ground) { other } else { self }
    }

    /// Mixes towards black until the colour's relative luminance is at most `max`. Unlike
    /// [`Rgb::at_most`], this is what contrast is reckoned from, so a green and a blue of the
    /// same luma both end up dark enough.
    pub fn deepened(self, max: f32) -> Rgb {
        if self.luminance() <= max {
            return self;
        }
        // Halving the interval a dozen times is closer than 8-bit colour can show.
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            if self.mix(Rgb::BLACK, mid).luminance() <= max { hi = mid } else { lo = mid }
        }
        self.mix(Rgb::BLACK, hi)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn from_hex(s: &str) -> Option<Rgb> {
        let s = s.strip_prefix('#')?;
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Rgb(b(0)?, b(2)?, b(4)?))
    }

    pub fn to_u32(self) -> u32 {
        (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32
    }

    pub fn from_u32(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
}

impl Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::from_hex(&s).ok_or_else(|| serde::de::Error::custom("expected a colour like #FFB454"))
    }
}

/// What text and marks are drawn in on a ground, and how they keep their contrast there.
///
/// On a dark ground that is white, at the strengths the design was made with. On a light
/// ground it is a near-black: dark ink at the same strength reads weaker than white on
/// black, so quieter text is made a little stronger, and colours are deepened rather than
/// brightened to stand out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub ink: Rgb,
    /// The ground is light.
    pub paper: bool,
}

impl Pen {
    /// White on a dark ground: every dark palette, and anything on a scrimmed picture.
    pub const NIGHT: Pen = Pen { ink: Rgb::WHITE, paper: false };
    /// How much of the gap to full strength quiet text keeps on a light ground.
    const LIFT: f32 = 0.62;
    /// The most luminous a colour may be to stand out from a light ground.
    const DEEP: f32 = 0.11;

    /// The ink at this opacity.
    pub fn a(self, alpha: f32) -> [u8; 4] {
        self.ink.a(alpha)
    }

    /// The opacity text of this emphasis needs on this ground: as given on a dark one.
    pub fn em(self, emphasis: f32) -> f32 {
        if self.paper { 1.0 - (1.0 - emphasis) * Self::LIFT } else { emphasis }
    }

    /// A colour that must stand out from the ground, such as a focus ring made from an app's
    /// own colour.
    pub fn strong(self, c: Rgb) -> Rgb {
        if self.paper { c.deepened(Self::DEEP) } else { c.at_least(0.62) }
    }

    /// The accent drawn straight on the ground: deepened on a light one, where a pale accent
    /// would vanish, and on a dark one lifted only if it is deep itself. Every built-in accent
    /// but Indigo is already bright enough to be left as chosen.
    pub fn mark(self, c: Rgb) -> Rgb {
        if self.paper { c.deepened(Self::DEEP) } else { c.at_least(0.45) }
    }
}

/// Picks one representative colour from RGBA pixels: the most common hue, weighted by how
/// colourful each pixel is, so a red logo on a white banner gives red rather than grey.
pub fn dominant(rgba: &[u8]) -> Rgb {
    // 4 bits per channel is plenty to separate brand colours.
    let mut bins = [(0u32, 0u32, 0u32, 0u32); 4096];
    // Sampling a fixed budget keeps this flat whatever the source size.
    let pixels = rgba.len() / 4;
    let step = (pixels / 4096).max(1);
    for px in rgba.chunks_exact(4).step_by(step) {
        if px[3] < 128 {
            continue;
        }
        let (r, g, b) = (px[0] as u32, px[1] as u32, px[2] as u32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let chroma = max - min;
        // Near-black and near-white say nothing about a brand.
        let usable = if max < 28 { 0 } else { 6 + chroma * 2 };
        let i = (r >> 4 << 8 | g >> 4 << 4 | b >> 4) as usize;
        let e = &mut bins[i];
        *e = (e.0 + r * usable, e.1 + g * usable, e.2 + b * usable, e.3 + usable);
    }
    match bins.iter().max_by_key(|b| b.3) {
        Some(&(r, g, b, n)) if n > 0 => Rgb((r / n) as u8, (g / n) as u8, (b / n) as u8),
        _ => Rgb(92, 96, 104),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_rejects_junk() {
        assert_eq!(Rgb::from_hex("#FFB454"), Some(Rgb(255, 180, 84)));
        assert_eq!(Rgb(255, 180, 84).to_hex(), "#FFB454");
        for bad in ["", "#FFF", "FFB454", "#GGGGGG", "#FFB4544", "#é1234"] {
            assert_eq!(Rgb::from_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn dominant_prefers_the_logo_over_the_background() {
        let mut px = Vec::new();
        for i in 0..1000 {
            px.extend_from_slice(if i % 5 == 0 { &[210, 20, 30, 255] } else { &[255, 255, 255, 255] });
        }
        let c = dominant(&px);
        assert!(c.0 > 180 && c.1 < 60 && c.2 < 60, "{c:?}");
    }

    #[test]
    fn dominant_survives_empty_and_transparent_input() {
        dominant(&[]);
        dominant(&[1, 2, 3, 0]);
    }

    #[test]
    fn at_least_reaches_the_requested_brightness() {
        assert!(Rgb(20, 10, 60).at_least(0.5).luma() >= 0.49);
        assert_eq!(Rgb::WHITE.at_least(0.5), Rgb::WHITE);
        assert!(Rgb::WHITE.at_most(0.3).luma() <= 0.31);
    }

    #[test]
    fn deepened_reaches_the_requested_luminance() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let c = Rgb(r as u8, g as u8, b as u8);
                    assert!(c.deepened(0.11).luminance() <= 0.112, "{c:?}");
                }
            }
        }
        assert_eq!(Rgb(46, 84, 178).deepened(0.11), Rgb(46, 84, 178));
        assert!((Rgb::WHITE.contrast(Rgb::BLACK) - 21.0).abs() < 0.01);
    }
}
