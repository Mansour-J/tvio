//! Screenshots: saving, loading and telling whether two of them match.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

#[derive(Clone, PartialEq)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    /// RGBA8, top row first.
    pub rgba: Vec<u8>,
}

/// How far two pictures are apart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Difference {
    /// Largest difference in any channel.
    pub worst: u8,
    /// Most pixels over the tolerance in any one block, and that block's top left corner.
    pub crowd: u32,
    pub at: (u32, u32),
}

/// What still counts as the same picture.
///
/// Wrong pixels are counted per small block, not across the picture: a missing word is a
/// tiny share of a television screen, but most of the block it sits in.
#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    pub channel: u8,
    pub crowd: u32,
}

const BLOCK: u32 = 16;

impl Tolerance {
    /// The reference renderer against its own saved output: only maths-library rounding.
    pub const EXACT: Tolerance = Tolerance { channel: 3, crowd: 2 };
    /// A GPU against the reference: dithering, and filtering precision that varies by chip.
    pub const GPU: Tolerance = Tolerance { channel: 24, crowd: 12 };
}

impl Picture {
    pub fn difference(&self, other: &Picture, tolerance: u8) -> Difference {
        if (self.w, self.h) != (other.w, other.h) {
            return Difference { worst: 255, crowd: u32::MAX, at: (0, 0) };
        }
        let across = self.w.div_ceil(BLOCK);
        let mut blocks = vec![0u32; (across * self.h.div_ceil(BLOCK)) as usize];
        let mut worst = 0;
        let line = self.w as usize * 4;
        let rows = self.rgba.chunks_exact(line).zip(other.rgba.chunks_exact(line));
        for (y, (a, b)) in (0u32..).zip(rows) {
            if a == b {
                continue;
            }
            for (x, (a, b)) in (0u32..).zip(a.chunks_exact(4).zip(b.chunks_exact(4))) {
                let d = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
                worst = worst.max(d);
                blocks[(y / BLOCK * across + x / BLOCK) as usize] += (d > tolerance) as u32;
            }
        }
        let (at, crowd) = (0u32..).zip(blocks).max_by_key(|b| b.1).unwrap_or_default();
        Difference { worst, crowd, at: (at % across * BLOCK, at / across * BLOCK) }
    }

    pub fn check(&self, expected: &Picture, t: Tolerance) -> Result<Difference, String> {
        let d = self.difference(expected, t.channel);
        if d.crowd <= t.crowd {
            return Ok(d);
        }
        if (self.w, self.h) != (expected.w, expected.h) {
            let (a, b) = ((self.w, self.h), (expected.w, expected.h));
            return Err(format!("size is {}x{}, expected {}x{}", a.0, a.1, b.0, b.1));
        }
        Err(format!(
            "{} of {} pixels near {},{} are off by more than {} (worst anywhere {})",
            d.crowd,
            BLOCK * BLOCK,
            d.at.0,
            d.at.1,
            t.channel,
            d.worst,
        ))
    }

    /// Compares, and when they differ saves both and a map of where, for a person to look at.
    pub fn check_or_save(
        &self,
        expected: &Picture,
        t: Tolerance,
        dir: &Path,
        name: &str,
    ) -> Result<Difference, String> {
        self.check(expected, t).or_else(|e| {
            for (kind, p) in [("got", self), ("want", expected), ("difference", &self.heat(expected))] {
                p.save(&dir.join(format!("{name}-{kind}.png")))?;
            }
            Err(e)
        })
    }

    /// Highlights where two pictures differ.
    pub fn heat(&self, other: &Picture) -> Picture {
        let rgba = self
            .rgba
            .chunks_exact(4)
            .zip(other.rgba.chunks_exact(4))
            .flat_map(|(a, b)| {
                let d = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
                [d.saturating_mul(8), a[1] / 4, a[2] / 4, 255]
            })
            .collect();
        Picture { w: self.w, h: self.h, rgba }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let run = || -> Result<(), Box<dyn std::error::Error>> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut e = png::Encoder::new(BufWriter::new(File::create(path)?), self.w, self.h);
            // Opaque by construction, so the alpha channel is not worth storing.
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.set_compression(png::Compression::High);
            let rgb: Vec<u8> = self.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            e.write_header()?.write_image_data(&rgb)?;
            Ok(())
        };
        run().map_err(|e| format!("cannot save {}: {e}", path.display()))
    }

    pub fn load(path: &Path) -> Result<Picture, String> {
        let run = || -> Result<Picture, Box<dyn std::error::Error>> {
            let mut d = png::Decoder::new(BufReader::new(File::open(path)?));
            d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut r = d.read_info()?;
            let mut buf = vec![0; r.output_buffer_size().ok_or("image is too large")?];
            let info = r.next_frame(&mut buf)?;
            buf.truncate(info.buffer_size());
            let rgba = match info.color_type {
                png::ColorType::Rgba => buf,
                png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
                png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
                png::ColorType::GrayscaleAlpha => {
                    buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()
                }
                other => return Err(format!("unsupported colour type {other:?}").into()),
            };
            Ok(Picture { w: info.width, h: info.height, rgba })
        };
        run().map_err(|e| format!("cannot read {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(v: u8) -> Picture {
        Picture { w: 10, h: 10, rgba: [v, v, v, 255].repeat(100) }
    }

    #[test]
    fn small_differences_pass_and_large_ones_do_not() {
        assert!(flat(100).check(&flat(102), Tolerance::EXACT).is_ok());
        assert!(flat(100).check(&flat(110), Tolerance::EXACT).is_err());
    }

    #[test]
    fn a_missing_word_is_noticed_on_a_full_screen() {
        let blank = Picture { w: 1920, h: 1080, rgba: [20, 20, 20, 255].repeat(1920 * 1080) };
        let mut word = blank.clone();
        // Strokes the size of a short label, straddling block edges: 0.01% of the screen.
        for y in 1000..1012 {
            for x in (700..760).step_by(4) {
                word.rgba[(y * 1920 + x) * 4] = 230;
            }
        }
        for t in [Tolerance::EXACT, Tolerance::GPU] {
            let e = blank.check(&word, t).unwrap_err();
            assert!(e.contains("near 7") && e.contains(",992"), "{e}");
        }
    }

    #[test]
    fn different_sizes_never_match() {
        let other = Picture { w: 5, h: 20, ..flat(100) };
        assert!(flat(100).check(&other, Tolerance::GPU).is_err());
    }

    #[test]
    fn a_wrong_picture_is_kept_for_a_person_to_look_at() {
        let dir = std::env::temp_dir().join(format!("tvio-heat-{}", std::process::id()));
        let mut spot = flat(100);
        spot.rgba[..160].fill(120);
        let e = spot.check_or_save(&flat(100), Tolerance::EXACT, &dir, "x");
        assert!(e.unwrap_err().starts_with("40 of 256 pixels near 0,0"));
        assert!(Picture::load(&dir.join("x-got.png")).unwrap().rgba[..3] == [120; 3]);
        assert!(Picture::load(&dir.join("x-want.png")).unwrap() == flat(100));
        let heat = Picture::load(&dir.join("x-difference.png")).unwrap();
        assert_eq!((&heat.rgba[..4], &heat.rgba[396..400]), (&[160, 30, 30, 255][..], &[0, 25, 25, 255][..]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_kind_of_png_can_be_read() {
        let path = std::env::temp_dir().join(format!("tvio-kinds-{}.png", std::process::id()));
        for (kind, data, want) in [
            (png::ColorType::Grayscale, &[7u8][..], [7, 7, 7, 255]),
            (png::ColorType::GrayscaleAlpha, &[7, 8], [7, 7, 7, 8]),
            (png::ColorType::Rgba, &[1, 2, 3, 4], [1, 2, 3, 4]),
        ] {
            let mut e = png::Encoder::new(File::create(&path).unwrap(), 1, 1);
            e.set_color(kind);
            e.write_header().unwrap().write_image_data(data).unwrap();
            assert_eq!(Picture::load(&path).unwrap().rgba, want, "{kind:?}");
        }
        std::fs::write(&path, "not a picture").unwrap();
        assert!(Picture::load(&path).err().unwrap().starts_with("cannot read "));
        std::fs::remove_file(&path).unwrap();
        assert!(flat(1).save(&std::env::temp_dir()).unwrap_err().starts_with("cannot save "));
    }

    #[test]
    fn survives_a_round_trip_through_png() {
        let path = std::env::temp_dir().join(format!("tvio-picture-{}.png", std::process::id()));
        let p = Picture { w: 2, h: 1, rgba: vec![1, 2, 3, 255, 250, 251, 252, 255] };
        p.save(&path).unwrap();
        let back = Picture::load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(back == p);
    }
}
