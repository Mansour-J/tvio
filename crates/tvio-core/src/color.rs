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
}
