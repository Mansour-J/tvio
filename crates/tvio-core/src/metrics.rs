//! Sizes for the current screen. Designed on a 1920 x 1080 canvas and scaled to whatever
//! the device renders its interface at: 720p boxes, 4K panels and 16:10 projectors alike.

use crate::art::ArtKind;
use crate::color::{Pen, Rgb};
use crate::config::{CardSize, Corners, Edge, Look, Shape};
use crate::geom::Rect;
use crate::text::{Style, Weight};

/// How much the focused card grows.
pub const POP: f32 = 1.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub w: f32,
    pub h: f32,
    /// Device pixels per design pixel.
    pub k: f32,
    pub margin_x: f32,
    pub margin_y: f32,
    /// Cards that fit across the screen, and so on each line of a grid.
    pub columns: usize,
    pub card_w: f32,
    pub card_h: f32,
    pub gap: f32,
    /// Top of the first row's title.
    pub rows_top: f32,
    /// From a row's title to the top of its cards.
    pub title_h: f32,
    /// From one line of cards to the next, with room for a name underneath.
    pub line_h: f32,
    pub radius: u16,
    /// Card art is stored at the focused size so the card being looked at is pixel-sharp.
    pub art_w: u32,
    pub art_h: u32,
    pub art_radius: f32,
    /// What `art_w` and the rest are for, when a host is making art.
    pub art_kind: ArtKind,
    /// The front card of a spotlight, and its art.
    pub spot_w: f32,
    pub spot_h: f32,
    pub spot_art_w: u32,
    pub spot_art_h: u32,
    pub spot_art_radius: f32,
    /// The wall, panels and cards without art, from the palette.
    pub base: Rgb,
    pub sheet: Rgb,
    pub blank: Rgb,
    /// Text and icons on the wall, panels and empty cards, from the palette. On a picture
    /// the wall is scrimmed dark whatever the palette, so text there uses [`Pen::NIGHT`].
    pub pen: Pen,
    /// Text and icons on an accent-coloured background.
    pub on_accent: Rgb,
    /// Scrims: behind panels, and under marks on artwork. Dark on every palette, because
    /// what they sit on is pictures, and the marks on them are white.
    pub shade: Rgb,
}

/// Text on an accent, when the accent is light, as all the built-in dark-theme ones are.
const ON_LIGHT_ACCENT: Rgb = Rgb(24, 20, 14);

impl Metrics {
    pub fn new(width: u32, height: u32, look: &Look) -> Self {
        let (w, h) = (width.max(1) as f32, height.max(1) as f32);
        let k = (w / 1920.0).min(h / 1080.0);
        let px = |v: f32| (v * k).round();
        let edge = match look.edge {
            Edge::None => 0.0,
            Edge::Small => 0.025,
            Edge::Safe => 0.05,
        };
        // Even with no overscan margin the focused card needs room to swell.
        let margin_x = (w * edge).max(px(36.0)).round();
        let margin_y = (h * edge).max(px(24.0)).round();
        let columns = match look.cards {
            CardSize::Small => 8,
            CardSize::Medium => 6,
            CardSize::Large => 5,
        };
        let gap = px(24.0);
        let card_w = ((w - 2.0 * margin_x - (columns - 1) as f32 * gap) / columns as f32).floor();
        let card_h = (card_w * 9.0 / 16.0).round();
        let radius = match look.corners {
            Corners::Square => 0.0,
            Corners::Soft => 14.0,
            Corners::Round => 28.0,
        };
        let spot_w = px(704.0);
        let spot_h = (spot_w * 9.0 / 16.0).round();
        let [base, sheet, blank] = look.palette.colors();
        Self {
            w,
            h,
            k,
            margin_x,
            margin_y,
            columns,
            card_w,
            card_h,
            gap,
            rows_top: margin_y + px(104.0),
            // Clear of the ring around a focused card, which reaches 18 px above it.
            title_h: px(58.0),
            line_h: card_h + px(64.0),
            radius: px(radius) as u16,
            art_w: (card_w * POP).round() as u32,
            art_h: (card_h * POP).round() as u32,
            art_radius: (radius * k * POP).round(),
            art_kind: ArtKind::Card,
            spot_w,
            spot_h,
            spot_art_w: (spot_w * POP).round() as u32,
            spot_art_h: (spot_h * POP).round() as u32,
            // Bigger cards, rounder corners, in proportion.
            spot_art_radius: (radius * 1.6 * k * POP).round(),
            base,
            sheet,
            blank,
            pen: look.palette.pen(),
            on_accent: ON_LIGHT_ACCENT.or_on(Rgb::WHITE, look.accent),
            shade: Rgb::BLACK,
        }
    }

    /// These metrics with the size of this kind of art, for hosts making it.
    pub fn for_art(&self, art_kind: ArtKind) -> Metrics {
        use crate::frame::{MESH_COLS, MESH_ROWS};
        let (w, h, r) = match art_kind {
            ArtKind::Card => (self.art_w, self.art_h, self.art_radius),
            ArtKind::Spotlight => (self.spot_art_w, self.spot_art_h, self.spot_art_radius),
            // A little larger than it is ever drawn, as Halo's are: shrinking keeps it crisp.
            ArtKind::Poster => (self.px(360.0) as u32, self.px(540.0) as u32, 21.6 * self.k),
            ArtKind::Wash => (MESH_COLS as u32 + 1, MESH_ROWS as u32 + 1, 0.0),
            ArtKind::Badge => (self.px(49.28) as u32, self.px(49.28) as u32, 11.0 * 1.12 * self.k),
            ArtKind::Icon => (self.px(104.0) as u32, self.px(104.0) as u32, 0.0),
        };
        Metrics { art_w: w.max(1), art_h: h.max(1), art_radius: r, art_kind, ..*self }
    }

    /// The corner radius of a spotlight's front card, at rest.
    pub fn spot_radius(&self) -> u16 {
        (self.spot_art_radius / POP).round() as u16
    }

    /// Between a spotlight's title and its front card, which grows towards it.
    pub fn spot_gap(&self) -> f32 {
        self.px(16.0)
    }

    /// Height of a card, as laid out in a row of this shape.
    pub fn card_height(&self, shape: Shape) -> f32 {
        match shape {
            Shape::Spotlight => self.spot_gap() + self.spot_h,
            _ => self.card_h,
        }
    }

    /// From one line of cards to the next, in a row of this shape.
    pub fn line_height(&self, shape: Shape) -> f32 {
        match shape {
            Shape::Spotlight => self.spot_gap() + self.spot_h + self.px(84.0),
            _ => self.line_h,
        }
    }

    pub fn px(&self, design: f32) -> f32 {
        (design * self.k).round()
    }

    pub fn style(&self, weight: Weight, size: f32) -> Style {
        Style::new(weight, (size * self.k).round().max(8.0) as u16)
    }

    pub fn screen(&self) -> Rect {
        Rect::new(0.0, 0.0, self.w, self.h)
    }

    pub fn content_w(&self) -> f32 {
        self.w - 2.0 * self.margin_x
    }

    pub fn step(&self) -> f32 {
        self.card_w + self.gap
    }

    /// Height of a row with this many lines of cards, up to the next row's title.
    pub fn row_h(&self, lines: usize) -> f32 {
        self.row_height(Shape::Strip, lines)
    }

    pub fn row_height(&self, shape: Shape, lines: usize) -> f32 {
        self.title_h + lines as f32 * self.line_height(shape)
    }

    /// Where a row should scroll to so the focused card, and one beyond it, are in view.
    pub fn scroll_x(&self, current: f32, focus: usize, len: usize) -> f32 {
        let left = focus as f32 * self.step();
        let lead = self.step();
        let max = (len as f32 * self.step() - self.gap - self.content_w()).max(0.0);
        let low = left + self.card_w + lead - self.content_w();
        let high = left - lead;
        // On a very small screen both cannot hold; favour showing the focused card.
        current.min(high).max(low.min(high)).clamp(0.0, max)
    }

    /// Whether everything from line `first` to line `last` can be on screen in full.
    fn fits(&self, lines: &[(f32, f32)], first: usize, last: usize) -> bool {
        let room = self.h - self.margin_y * 0.5 - self.rows_top;
        lines[last].0 - lines[first].0 + self.title_h + lines[last].1 + self.px(24.0) <= room
    }

    /// Vertical scroll for the focused line, given where each line of cards starts and how
    /// tall its cards are. Always stops at the start of a line, so the top of the list is
    /// tidy, with one line kept in view above the focused one when there is room for it.
    pub fn scroll_y(&self, lines: &[(f32, f32)], at: usize) -> f32 {
        let Some(last) = lines.len().checked_sub(1) else { return 0.0 };
        let at = at.min(last);
        let above = at.saturating_sub(1);
        let mut first = if self.fits(lines, above, at) { above } else { at };
        // Going further than it takes to show the end would only show emptiness.
        while first > 0 && self.fits(lines, first - 1, last) {
            first -= 1;
        }
        lines[first].0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Metrics> {
        let sizes = [(1920, 1080), (1280, 720), (3840, 2160), (1920, 1200), (2560, 1080), (854, 480)];
        sizes.into_iter().flat_map(|(w, h)| {
            CardSize::ALL.iter().flat_map(move |&cards| {
                Edge::ALL
                    .iter()
                    .map(move |&edge| Metrics::new(w, h, &Look { cards, edge, ..Look::default() }))
            })
        })
    }

    #[test]
    fn the_focused_card_is_always_fully_on_screen() {
        for m in all() {
            for len in [1usize, 5, 6, 7, 40] {
                let mut scroll = 0.0;
                for focus in (0..len).chain((0..len).rev()) {
                    scroll = m.scroll_x(scroll, focus, len);
                    let left = m.margin_x + focus as f32 * m.step() - scroll;
                    let r = Rect::new(left, 0.0, m.card_w, m.card_h).scale(POP);
                    assert!(r.x >= 0.0 && r.right() <= m.w, "{m:?} focus {focus}/{len}: {r:?}");
                }
            }
        }
    }

    /// Where each line of cards starts and how tall its cards are, for rows with these
    /// numbers of lines. No lines means a spotlight.
    fn tops(m: &Metrics, rows: &[usize]) -> Vec<(f32, f32)> {
        let mut top = 0.0;
        let mut out = Vec::new();
        for &lines in rows {
            let shape = if lines == 0 { Shape::Spotlight } else { Shape::Strip };
            let lines = lines.max(1);
            out.extend((0..lines).map(|l| (top + l as f32 * m.line_height(shape), m.card_height(shape))));
            top += m.row_height(shape, lines);
        }
        out
    }

    #[test]
    fn the_focused_line_is_always_fully_on_screen() {
        for m in all() {
            for rows in [
                &[1][..],
                &[1, 1],
                &[1, 1, 1, 1, 1],
                &[9],
                &[1, 1, 8, 1],
                &[3, 40, 2],
                &[2, 2, 2],
                &[0, 1, 4],
                &[1, 0, 1],
            ] {
                let tops = tops(&m, rows);
                for (at, &(top, card)) in tops.iter().enumerate() {
                    let y = m.rows_top + top - m.scroll_y(&tops, at);
                    assert!(y >= m.rows_top - 1.0, "{m:?} line {at} of {rows:?} at {y}");
                    assert!(y + m.title_h + card <= m.h, "{m:?} line {at} of {rows:?} at {y}");
                }
            }
        }
    }

    #[test]
    fn the_list_never_scrolls_past_its_end() {
        let m = Metrics::new(1920, 1080, &Look::default());
        let tops = tops(&m, &[1, 1, 8]);
        let end = m.scroll_y(&tops, tops.len() - 1);
        let lines = tops.iter().filter(|&&(t, _)| t >= end).count();
        assert_eq!(lines, 4, "as many lines as fit");
        assert_eq!(m.scroll_y(&tops, tops.len() - 2), end);
        assert_eq!(m.scroll_y(&[], 0), 0.0);
    }

    #[test]
    fn a_grid_line_never_needs_to_scroll_sideways() {
        for m in all() {
            for focus in 0..m.columns {
                assert_eq!(m.scroll_x(0.0, focus, m.columns), 0.0, "{m:?}");
            }
        }
    }

    #[test]
    fn cards_fill_the_width_exactly_enough() {
        let m = Metrics::new(1920, 1080, &Look::default());
        assert_eq!((m.card_w, m.card_h), (268.0, 151.0));
        assert_eq!((m.art_w, m.art_h), (295, 166));
    }

    /// Text at this opacity on a ground, as blending draws it.
    fn over(ink: Rgb, alpha: f32, ground: Rgb) -> Rgb {
        ground.mix(ink, alpha)
    }

    #[test]
    fn text_reads_on_every_palette() {
        use crate::config::Palette;
        for &palette in Palette::ALL {
            let [base, sheet, blank] = palette.colors();
            let pen = palette.pen();
            // Where the light falls, a light wall is darker.
            let lit = if pen.paper { base.mix(Rgb::BLACK, crate::draw::STAIN) } else { base };
            // The quietest text each ground carries: dates and hints on the wall, values in a
            // panel, names on empty cards.
            for (ground, quietest) in [(base, 0.55), (lit, 0.55), (sheet, 0.55), (blank, 0.8)] {
                let c = over(pen.ink, pen.em(quietest), ground).contrast(ground);
                assert!(c >= 4.5, "{palette:?}: {quietest} on {ground:?} is only {c:.2}:1");
            }
        }
    }

    #[test]
    fn rings_stand_out_from_a_light_wall() {
        use crate::config::Palette;
        let pen = Palette::Linen.pen();
        let [base, ..] = Palette::Linen.colors();
        let lit = base.mix(Rgb::BLACK, crate::draw::STAIN);
        let steps = [0u8, 64, 128, 192, 255];
        for r in steps {
            for g in steps {
                for b in steps {
                    let ring = pen.strong(Rgb(r, g, b));
                    for ground in [base, lit] {
                        let c = ring.contrast(ground);
                        assert!(c >= 3.0, "{:?} becomes {ring:?}, {c:.2}:1 on {ground:?}", Rgb(r, g, b));
                    }
                }
            }
        }
    }

    #[test]
    fn text_on_every_accent_reads_and_dark_themes_keep_theirs() {
        use crate::config::ACCENTS;
        for &(key, accent) in ACCENTS {
            let m = Metrics::new(1920, 1080, &Look { accent, ..Look::default() });
            // Values on the focused line of a panel are the quietest text on an accent.
            let c = over(m.on_accent, 0.8, accent).contrast(accent);
            assert!(c >= 4.5, "{key}: {c:.2}:1");
            // What the dark themes were made with stays as it was.
            if key != "accent.indigo" {
                assert_eq!(m.on_accent, ON_LIGHT_ACCENT, "{key}");
                assert_eq!(Pen::NIGHT.mark(accent), accent, "{key}");
            }
        }
    }

    #[test]
    fn the_light_theme_accent_reads_on_its_wall() {
        use crate::config::{Palette, THEMES};
        let linen = THEMES.iter().find(|t| t.key == "theme.linen").unwrap().applied(&Look::default());
        let m = Metrics::new(1920, 1080, &linen);
        assert_eq!(linen.palette, Palette::Linen);
        for ground in [m.base, m.sheet] {
            // The offline warning is accent-coloured text on the wall.
            let c = m.pen.mark(linen.accent).contrast(ground);
            assert!(c >= 4.5, "{c:.2}:1 on {ground:?}");
        }
    }
}
