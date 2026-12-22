//! Text layout and glyph rasterisation for the bundled typefaces.
//!
//! Glyphs are outlined on first use instead of up front, which keeps cold start short.
//! Strings the bundled font cannot show in full (Cyrillic, Arabic, CJK, emoji...) are
//! handed to the host, which has a complete system text stack for shaping and fallback.

use crate::atlas::Atlas;
use crate::frame::{ATLAS_SIZE, Uv};
use ab_glyph_rasterizer::{Point, Rasterizer, point};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
use ttf_parser::{GlyphId, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Bold,
    /// The Halo layout's own typefaces: Sora, and JetBrains Mono for its small print.
    Light,
    Book,
    Semi,
    Heavy,
    Mono,
    MonoMid,
}

impl Weight {
    /// Whether letters are set a whole number of pixels apart, as Android sets them. The Halo
    /// layout's are, so that every line of it is as long as it is in Halo.
    pub(crate) fn whole(self) -> bool {
        !matches!(self, Weight::Regular | Weight::Bold)
    }

    /// For text the host draws, which only knows two.
    pub fn bold(self) -> bool {
        matches!(self, Weight::Bold | Weight::Semi | Weight::Heavy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub weight: Weight,
    pub px: u16,
    /// Space added to each letter, half on either side, in thousandths of the size.
    pub track: i16,
    /// Figures that are all as wide as each other, for a clock.
    pub tabular: bool,
}

impl Style {
    pub fn new(weight: Weight, px: u16) -> Style {
        Style { weight, px, track: 0, tabular: false }
    }

    /// Letters set wider apart by this part of their size.
    pub fn spaced(self, em: f32) -> Style {
        Style { track: (em * 1000.0).round() as i16, ..self }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub uv: Uv,
    /// Offset of the bitmap from the pen position on the baseline.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A laid-out line of text, ready to be stamped anywhere.
#[derive(Debug, Default)]
pub struct Run {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
}

struct FaceData {
    face: ttf_parser::Face<'static>,
    kerning: HashMap<(u16, u16), i16>,
    /// The figures 0 to 9 at one width, where the font has them.
    figures: [Option<GlyphId>; 10],
}

/// Glyphs are rasterised at four horizontal phases so letter spacing stays even.
const PHASES: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    style: Style,
    glyph: u16,
    phase: u8,
}

pub struct Fonts {
    faces: [FaceData; 8],
    glyphs: HashMap<GlyphKey, Option<Glyph>>,
    runs: HashMap<u64, Rc<Run>>,
    generation: u32,
}

static REGULAR: &[u8] = include_bytes!("../../../assets/fonts/regular.ttf");
static SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/semibold.ttf");
static SORA: &[u8] = include_bytes!("../../../assets/fonts/sora.ttf");
static MONO: &[u8] = include_bytes!("../../../assets/fonts/mono.ttf");

/// Cached lines kept before starting over. A busy screen shows fewer than a hundred.
const MAX_RUNS: usize = 1024;

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Self {
        let load = |bytes, weight: Option<f32>| {
            let mut face = ttf_parser::Face::parse(bytes, 0).expect("bundled font is valid");
            if let Some(w) = weight {
                face.set_variation(Tag::from_bytes(b"wght"), w).expect("this font has weights");
            }
            let figures =
                std::array::from_fn(|i| tabular(&face, face.glyph_index((b'0' + i as u8) as char)?));
            FaceData { face, kerning: HashMap::new(), figures }
        };
        Self {
            // In the order of `Weight`.
            faces: [
                load(REGULAR, None),
                load(SEMIBOLD, None),
                load(SORA, Some(300.0)),
                load(SORA, Some(400.0)),
                load(SORA, Some(600.0)),
                load(SORA, Some(700.0)),
                load(MONO, Some(400.0)),
                load(MONO, Some(500.0)),
            ],
            glyphs: HashMap::new(),
            runs: HashMap::new(),
            generation: 0,
        }
    }

    /// Whether the bundled font can draw the whole string.
    pub fn covers(&self, text: &str, weight: Weight) -> bool {
        let face = &self.faces[weight as usize].face;
        text.chars().all(|c| c.is_ascii() || face.glyph_index(c).is_some())
    }

    /// How far a line reaches above and below its baseline, as Android reckons it.
    pub fn reach(&self, style: Style) -> (f32, f32) {
        let f = &self.faces[style.weight as usize].face;
        let k = style.px as f32 / f.units_per_em() as f32;
        (f.ascender() as f32 * k, -f.descender() as f32 * k)
    }

    /// Distance from the baseline to the top of a capital letter.
    pub fn cap_height(&self, style: Style) -> f32 {
        let f = &self.faces[style.weight as usize].face;
        f.capital_height().unwrap_or(700) as f32 * style.px as f32 / f.units_per_em() as f32
    }

    /// Lays out one line, shortening it with an ellipsis if it is wider than `max_width`.
    pub fn line(&mut self, atlas: &mut Atlas, text: &str, style: Style, max_width: f32) -> Rc<Run> {
        if self.generation != atlas.generation() {
            self.glyphs.clear();
            self.runs.clear();
            self.generation = atlas.generation();
        }
        let key = {
            let mut h = std::hash::DefaultHasher::new();
            (text, style, max_width.to_bits()).hash(&mut h);
            h.finish()
        };
        if let Some(run) = self.runs.get(&key) {
            return run.clone();
        }
        if self.runs.len() >= MAX_RUNS {
            self.runs.clear();
        }
        let run = Rc::new(self.layout(atlas, text, style, max_width));
        // A glyph that did not fit resets the atlas; what was laid out so far is stale.
        if self.generation == atlas.generation() {
            self.runs.insert(key, run.clone());
        }
        run
    }

    fn layout(&mut self, atlas: &mut Atlas, text: &str, style: Style, max_width: f32) -> Run {
        let ids = self.glyph_ids(text, style);
        let mut pens = self.advance(&ids, style);
        let mut width = pens.pop().unwrap_or(0.0);
        let mut ids = ids;
        if width > max_width {
            let dots = self.glyph_ids("\u{2026}", style);
            let dots_w = self.advance(&dots, style).pop().unwrap_or(0.0);
            let keep = pens.iter().rposition(|&x| x + dots_w <= max_width).unwrap_or(0);
            let end = pens.get(keep).copied().unwrap_or(0.0);
            ids.truncate(keep);
            pens.truncate(keep);
            ids.extend(dots);
            pens.push(end);
            width = end + dots_w;
        }
        let mut glyphs = Vec::with_capacity(ids.len());
        // Spacing goes half on either side of each letter.
        let lead = style.track as f32 * style.px as f32 / 2000.0;
        // In big letters a quarter of a pixel can't be seen, and each costs a lot of atlas.
        let phases = if style.px > 48 || style.weight.whole() { 1.0 } else { PHASES };
        for (id, pen) in ids.into_iter().zip(pens) {
            let part = ((pen + lead) * phases).round();
            let whole = (part / phases).floor();
            let phase = ((part - whole * phases) * PHASES / phases) as u8;
            if let Some(mut g) = self.glyph(atlas, GlyphKey { style, glyph: id.0, phase }) {
                g.x += whole;
                glyphs.push(g);
            }
        }
        Run { glyphs, width }
    }

    /// Draws a line into its own coverage bitmap: `(width, height, baseline, coverage)`.
    pub fn bitmap(&mut self, text: &str, style: Style) -> (u32, u32, f32, Vec<u8>) {
        let ids = self.glyph_ids(text, style);
        let pens = self.advance(&ids, style);
        let (w, h) = (pens.last().map_or(1.0, |w| w.ceil() + 2.0) as u32, style.px as u32 * 3 / 2);
        let base = (style.px as f32 * 1.1).round();
        let mut out = vec![0u8; (w * h) as usize];
        for (id, pen) in ids.into_iter().zip(pens) {
            let key = GlyphKey { style, glyph: id.0, phase: 0 };
            let face = &self.faces[style.weight as usize].face;
            let Some((gx, gy, gw, gh, cover)) = outline(face, key) else { continue };
            let (x0, y0) = ((pen.round() + gx) as i32, (base + gy) as i32);
            for y in 0..gh as i32 {
                for x in 0..gw as i32 {
                    let (px, py) = (x0 + x, y0 + y);
                    if px >= 0 && py >= 0 && px < w as i32 && py < h as i32 {
                        let at = &mut out[(py as u32 * w + px as u32) as usize];
                        *at = (*at).max(cover[(y as u32 * gw + x as u32) as usize]);
                    }
                }
            }
        }
        (w, h, base, out)
    }

    fn glyph_ids(&self, text: &str, style: Style) -> Vec<GlyphId> {
        let f = &self.faces[style.weight as usize];
        let glyph = |c: char| {
            let figure = c.to_digit(10).filter(|_| style.tabular).and_then(|d| f.figures[d as usize]);
            figure.or_else(|| f.face.glyph_index(c)).unwrap_or(GlyphId(0))
        };
        text.chars().filter(|c| !c.is_control()).map(glyph).collect()
    }

    /// Pen position before each glyph, plus the total width as a final entry.
    fn advance(&mut self, ids: &[GlyphId], style: Style) -> Vec<f32> {
        let f = &mut self.faces[style.weight as usize];
        let scale = style.px as f32 / f.face.units_per_em() as f32;
        let mut pens = Vec::with_capacity(ids.len() + 1);
        let mut x = 0.0;
        for (i, &id) in ids.iter().enumerate() {
            pens.push(x);
            let mut adv = f.face.glyph_hor_advance(id).unwrap_or(0) as f32 * scale;
            // Android rounds what each letter takes up, and then pulls pairs together.
            if style.weight.whole() {
                adv = adv.round();
            }
            if let Some(&next) = ids.get(i + 1) {
                adv += f.kern(id, next) as f32 * scale;
            }
            x += adv + style.track as f32 * style.px as f32 / 1000.0;
        }
        pens.push(x);
        pens
    }

    fn glyph(&mut self, atlas: &mut Atlas, key: GlyphKey) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let face = &self.faces[key.style.weight as usize].face;
        let made = outline(face, key).map(|(x, y, w, h, coverage)| {
            let at = atlas.add(w, h, coverage.clone()).or_else(|| {
                atlas.reset();
                atlas.add(w, h, coverage)
            });
            let (ax, ay) = at.expect("an empty atlas holds any glyph");
            let uv = Uv::from_px(ax, ay, w, h, ATLAS_SIZE);
            Glyph { uv, x, y, w: w as f32, h: h as f32 }
        });
        self.glyphs.insert(key, made);
        made
    }
}

impl FaceData {
    /// Pair kerning from the font's GPOS table, in font units.
    fn kern(&mut self, left: GlyphId, right: GlyphId) -> i16 {
        let face = &self.face;
        *self.kerning.entry((left.0, right.0)).or_insert_with(|| {
            let Some(gpos) = face.tables().gpos else { return 0 };
            let kern = Tag::from_bytes(b"kern");
            for feature in gpos.features.into_iter().filter(|f| f.tag == kern) {
                for index in feature.lookup_indices {
                    let Some(lookup) = gpos.lookups.get(index) else { continue };
                    for sub in lookup.subtables.into_iter::<PositioningSubtable>() {
                        if let Some(v) = pair(&sub, left, right) {
                            return v;
                        }
                    }
                }
            }
            0
        })
    }
}

/// The same figure at the width all figures share, if the font has one.
fn tabular(face: &ttf_parser::Face, figure: GlyphId) -> Option<GlyphId> {
    let gsub = face.tables().gsub?;
    let want = Tag::from_bytes(b"tnum");
    let lookups = gsub.features.into_iter().filter(|f| f.tag == want).flat_map(|f| f.lookup_indices);
    lookups.filter_map(|i| gsub.lookups.get(i)).find_map(|lookup| {
        lookup.subtables.into_iter::<SubstitutionSubtable>().find_map(|sub| {
            let SubstitutionSubtable::Single(s) = sub else { return None };
            let at = s.coverage().get(figure)?;
            match s {
                SingleSubstitution::Format1 { delta, .. } => {
                    Some(GlyphId(figure.0.wrapping_add_signed(delta)))
                }
                SingleSubstitution::Format2 { substitutes, .. } => substitutes.get(at),
            }
        })
    })
}

/// `None` means this subtable does not cover the pair, so the next one gets a say.
fn pair(sub: &PositioningSubtable, left: GlyphId, right: GlyphId) -> Option<i16> {
    let PositioningSubtable::Pair(p) = sub else { return None };
    match p {
        PairAdjustment::Format1 { coverage, sets } => {
            let set = sets.get(coverage.get(left)?)?;
            Some(set.get(right)?.0.x_advance)
        }
        PairAdjustment::Format2 { coverage, classes, matrix } => {
            coverage.get(left)?;
            Some(matrix.get((classes.0.get(left), classes.1.get(right)))?.0.x_advance)
        }
    }
}

struct Pen<'a> {
    raster: &'a mut Rasterizer,
    scale: f32,
    dx: f32,
    dy: f32,
    start: Point,
    last: Point,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        point(x * self.scale + self.dx, self.dy - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.at(x, y);
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.raster.draw_line(self.last, p);
        self.last = p;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.at(x1, y1), self.at(x, y));
        self.raster.draw_quad(self.last, c, p);
        self.last = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.raster.draw_cubic(self.last, a, b, p);
        self.last = p;
    }
    fn close(&mut self) {
        self.raster.draw_line(self.last, self.start);
        self.last = self.start;
    }
}

/// Rasterises one glyph: bitmap offset, size and coverage. `None` for blanks like space.
fn outline(face: &ttf_parser::Face, key: GlyphKey) -> Option<(f32, f32, u32, u32, Vec<u8>)> {
    let id = GlyphId(key.glyph);
    let scale = key.style.px as f32 / face.units_per_em() as f32;
    let shift = key.phase as f32 / PHASES;
    let b = face.glyph_bounding_box(id)?;
    let x0 = (b.x_min as f32 * scale + shift).floor() - 1.0;
    let x1 = (b.x_max as f32 * scale + shift).ceil() + 1.0;
    let y0 = (-b.y_max as f32 * scale).floor() - 1.0;
    let y1 = (-b.y_min as f32 * scale).ceil() + 1.0;
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut raster = Rasterizer::new(w, h);
    let zero = point(0.0, 0.0);
    let mut pen = Pen { raster: &mut raster, scale, dx: shift - x0, dy: -y0, start: zero, last: zero };
    face.outline_glyph(id, &mut pen)?;
    let mut coverage = vec![0u8; w * h];
    raster.for_each_pixel(|i, a| {
        if let Some(px) = coverage.get_mut(i) {
            *px = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    });
    Some((x0, y0, w as u32, h as u32, coverage))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: Style = Style { weight: Weight::Regular, px: 26, track: 0, tabular: false };

    fn width(f: &mut Fonts, a: &mut Atlas, s: &str) -> f32 {
        f.line(a, s, BODY, f32::MAX).width
    }

    #[test]
    fn kerning_pulls_awkward_pairs_together() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        let apart = width(&mut f, &mut a, "T") + width(&mut f, &mut a, "o");
        assert!(width(&mut f, &mut a, "To") < apart - 0.3, "no kerning applied");
    }

    #[test]
    fn a_heavier_weight_of_the_same_font_is_wider() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        let mut w = |weight| f.line(&mut a, "Low Orbit", Style::new(weight, 74), f32::MAX).width;
        let (light, heavy) = (w(Weight::Light), w(Weight::Heavy));
        assert!(heavy > light + 8.0, "{light} {heavy}");
        assert_eq!(w(Weight::Mono), 9.0 * 44.0, "every letter as wide as the next, in whole pixels");
    }

    #[test]
    fn letters_can_be_set_apart() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        let plain = Style::new(Weight::Mono, 20);
        let (near, far) = (
            f.line(&mut a, "RESUME", plain, f32::MAX),
            f.line(&mut a, "RESUME", plain.spaced(0.3), f32::MAX),
        );
        assert!((far.width - near.width - 6.0 * 6.0).abs() < 0.01);
        assert!((far.glyphs[0].x - near.glyphs[0].x - 3.0).abs() <= 1.0, "half of it comes first");
    }

    #[test]
    fn clock_figures_are_all_as_wide() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        let style = Style { tabular: true, ..Style::new(Weight::Light, 44) };
        let mut w = |s: &str| f.line(&mut a, s, style, f32::MAX).width;
        assert_eq!(w("11"), w("00"));
    }

    #[test]
    fn long_text_is_shortened_to_fit() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        let text = "A very long programme title that cannot possibly fit";
        let run = f.line(&mut a, text, BODY, 200.0);
        assert!(run.width <= 200.0 && run.width > 150.0, "{}", run.width);
        assert!(run.glyphs.len() < text.len());
    }

    #[test]
    fn hopelessly_narrow_boxes_do_not_panic() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        for w in [0.0, 1.0, 5.0] {
            f.line(&mut a, "Wide", BODY, w);
        }
        assert_eq!(f.line(&mut a, "", BODY, 100.0).width, 0.0);
    }

    #[test]
    fn knows_what_it_cannot_draw() {
        let f = Fonts::new();
        for w in [Weight::Regular, Weight::Bold, Weight::Light, Weight::Heavy, Weight::Mono] {
            assert!(f.covers("Café Zürich 4K+ · …", w), "{w:?}");
        }
        assert!(!f.covers("テレビ", Weight::Regular));
        assert!(!f.covers("قناة", Weight::Book));
    }

    #[test]
    fn survives_an_atlas_reset_mid_line() {
        let (mut f, mut a) = (Fonts::new(), Atlas::new());
        while a.add(100, 100, vec![0; 10_000]).is_some() {}
        while a.add(8, 8, vec![0; 64]).is_some() {}
        f.line(&mut a, "Hello there", BODY, f32::MAX);
        let run = f.line(&mut a, "Hello there", BODY, f32::MAX);
        assert_eq!(run.glyphs.len(), 10);
    }
}
