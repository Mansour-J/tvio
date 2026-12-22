//! Paints the launcher's current state. The whole screen is rebuilt every time it changes:
//! a couple of hundred quads costs less than working out which ones to keep.

use crate::anim::Time;
use crate::art::{ArtKind, RIM};
use crate::color::{Pen, Rgb};
use crate::config::{Labels, Layout, Look, RingColor, RowKind, Shape, Wall};
use crate::frame::{Backdrop, Frame, MESH_COLS, MESH_POINTS, MESH_ROWS};
use crate::geom::Rect;
use crate::icons::Icon;
use crate::launcher::{After, At, BAR, Effect, FADE_IN, Launcher, Overlay, PAD, PinPad, Source, Texture};
use crate::metrics::{Metrics, POP};
use crate::model::{Tile, What, hash};
use crate::paint::{HostText, Layer, Painter};
use crate::panel::{Act, Panel};
use crate::text::{Style, Weight};
use std::collections::HashMap;

const PANEL_W: f32 = 660.0;
const NOTE_PX: f32 = 23.0;

/// Text drawing that knows when to ask the host for help.
pub(crate) struct Ink<'a> {
    pub p: &'a mut Painter,
    pub texts: &'a mut HashMap<u64, Option<HostText>>,
    pub effects: &'a mut Vec<Effect>,
}

impl Ink<'_> {
    fn host(&mut self, text: &str, style: Style, max: f32) -> Option<HostText> {
        let bold = style.weight.bold();
        let max_width = max.clamp(1.0, 4096.0) as u32;
        let id = hash(&[text])
            ^ (style.px as u64 | (bold as u64) << 16 | (max_width as u64) << 32)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15);
        *self.texts.entry(id).or_insert_with(|| {
            self.effects.push(Effect::NeedText { id, text: text.into(), px: style.px, bold, max_width });
            None
        })
    }

    pub fn width(&mut self, text: &str, style: Style, max: f32) -> f32 {
        if self.p.fonts.covers(text, style.weight) {
            self.p.line(text, style, max).width
        } else {
            self.host(text, style, max).map_or(0.0, |t| t.w)
        }
    }

    /// Draws one line with its baseline at `y`, returning its width. `align` is 0 for left,
    /// 0.5 for centred and 1 for right.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        layer: Layer,
        text: &str,
        style: Style,
        (x, y): (f32, f32),
        align: f32,
        max: f32,
        color: [u8; 4],
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if self.p.fonts.covers(text, style.weight) {
            let run = self.p.line(text, style, max);
            self.p.stamp(layer, &run, (x - run.width * align).round(), y.round(), color);
            run.width
        } else if let Some(t) = self.host(text, style, max) {
            self.p.host_text(layer, t, x - t.w * align, y, color);
            t.w
        } else {
            0.0
        }
    }
}

/// How one card should look right now.
struct Card<'a> {
    tile: &'a Tile,
    rect: Rect,
    /// 0 at rest, 1 when fully in focus.
    pop: f32,
    focused: bool,
    fade: f32,
    art: Option<&'a Texture>,
    /// Width the art was made at, so its one-pixel rim can be placed exactly.
    art_w: f32,
    /// Corner radius at rest.
    radius: f32,
    ring: Rgb,
    /// Text on the wall: the card's name below it.
    pen: Pen,
    locked: bool,
    label: Option<&'a str>,
    labels: Labels,
    /// The name under the card when it has focus. A spotlight shows it beside the card.
    named: bool,
}

/// How far each card behind a spotlight's front one peeks out, and how much smaller it is.
const FAN: f32 = 82.0;
const SHRINK: f32 = 0.11;
/// Cards further from the front than this, either side, are not drawn.
const FAN_AHEAD: f32 = 3.6;
const FAN_BEHIND: f32 = 2.6;

/// The front card of a spotlight whose cards start at `y`, kept clear of the row's title
/// when it grows.
pub(crate) fn spot_front(m: &Metrics, y: f32) -> Rect {
    Rect::new(m.margin_x + m.px(FAN) * 2.0, y + m.spot_gap(), m.spot_w, m.spot_h)
}

/// Where a card `rel` places from the front of a spotlight sits, how much it is shaded, and
/// how visible it is.
fn spot_card(m: &Metrics, front: Rect, rel: f32) -> (Rect, f32, f32) {
    let d = rel.abs();
    let s = 1.0 - SHRINK * d.min(4.0);
    let (w, h) = (front.w * s, front.h * s);
    let y = front.y + (front.h - h) / 2.0;
    let x = if rel >= 0.0 { front.right() + m.px(FAN) * rel - w } else { front.x - m.px(FAN) * d };
    let end = if rel >= 0.0 { FAN_AHEAD } else { FAN_BEHIND };
    (Rect::new(x, y, w, h), (0.26 * d).min(0.8), ((end - d) / 0.6).clamp(0.0, 1.0))
}

impl Launcher {
    pub(crate) fn bar_center(&self, i: usize) -> (f32, f32) {
        let m = &self.m;
        let from_right = (BAR.len() - 1 - i) as f32 * m.px(76.0);
        (m.w - m.margin_x - m.px(28.0) - from_right, m.margin_y + m.px(26.0))
    }

    /// Text on the wall: the palette's, unless the wall is a picture, which is scrimmed dark.
    fn wall_pen(&self) -> Pen {
        match (self.cfg.look.wall, self.wall) {
            (Wall::Picture, Some(_)) => Pen::NIGHT,
            _ => self.m.pen,
        }
    }

    /// Builds the picture for this instant.
    pub fn frame(&mut self, now: Time) -> &Frame {
        self.frames += 1;
        self.drawn_at = now;
        self.tick(now);
        // If the atlas fills up part way through it is emptied, which strands whatever was
        // already painted. Painting again from a clean start always fits.
        for _ in 0..3 {
            let generation = self.p.atlas.generation();
            self.paint(now);
            if self.p.atlas.generation() == generation {
                break;
            }
            self.p.discard();
        }
        self.p.finish(&mut self.frame.quads);
        self.paint_wall(now);
        self.shed();
        &self.frame
    }

    /// The frame most recently built.
    pub fn current(&self) -> &Frame {
        &self.frame
    }

    /// Breaks a menu's explanation into lines that fit the panel.
    pub(crate) fn wrap_note(&mut self, note: &str) -> Vec<String> {
        let m = self.m;
        let style = m.style(Weight::Regular, NOTE_PX);
        let Self { p, texts, effects, .. } = self;
        wrap(&mut Ink { p, texts, effects }, note, style, m.px(PANEL_W) - m.px(96.0))
    }

    fn paint(&mut self, now: Time) {
        if self.halo_on() {
            self.paint_halo(now);
            self.paint_overlays(now);
            return self.paint_halo_over(now);
        }
        self.paint_rows(now);
        self.paint_bar(now);
        self.paint_overlays(now);
    }

    /// Keeps texture memory flat however many apps are installed.
    fn shed(&mut self) {
        let over = self.art.len().saturating_sub(self.art_limit());
        if over > 0 {
            let mut ages: Vec<u64> = self.art.values().map(|t| t.seen).collect();
            ages.sort_unstable();
            let cutoff = ages[over - 1].min(self.frames.saturating_sub(2));
            self.evict(|t| t.seen <= cutoff);
        }
        if self.texts.len() > 240 {
            self.forget_texts();
        }
    }

    fn paint_wall(&mut self, now: Time) {
        if self.halo_on() && self.light_room(now) {
            return;
        }
        self.frame.backdrop = match (self.cfg.look.wall, self.wall) {
            (Wall::Picture, Some(tex)) => return self.frame.backdrop = Backdrop::Picture(tex),
            (Wall::Solid, _) => Backdrop::Solid([self.m.base.0, self.m.base.1, self.m.base.2]),
            _ => {
                let l = &self.light;
                let center = (l.x.value(now), l.y.value(now));
                let rgb = [0, 1, 2].map(|i| l.rgb[i].value(now));
                // Reuse last frame's allocation.
                let old = std::mem::replace(&mut self.frame.backdrop, Backdrop::Solid([0; 3]));
                let mut mesh = match old {
                    Backdrop::Light(m) => m,
                    _ => Box::new([[0; 3]; MESH_POINTS]),
                };
                light(&mut mesh, &self.m, center, rgb);
                Backdrop::Light(mesh)
            }
        };
    }

    fn paint_rows(&mut self, now: Time) {
        let m = self.m;
        let scroll = self.scroll_y.value(now);
        let moving = matches!(self.overlays.last(), Some(Overlay::Moving { .. }));
        let hint = self.s.get("move.hint");
        let title_style = m.style(Weight::Bold, 27.0);
        let mut near: Vec<(u64, u64, Source, ArtKind)> = Vec::new();
        let limit = self.art_limit();
        let words = [self.s.get("spot.play"), self.s.get("spot.resume"), self.s.get("spot.watched")];
        let pen = self.wall_pen();
        if self.wraps.len() > 64 {
            self.wraps.clear();
        }
        let Self { rows, p, texts, effects, art, pops, cfg, asked, frames, at, wraps, .. } = self;
        let mut ink = Ink { p, texts, effects };
        // Lines of cards dissolve as they pass under the clock.
        let fade_at = |y: f32| (1.0 - (m.rows_top - y) / (m.line_h * 0.45)).clamp(0.0, 1.0);
        let mut below = m.rows_top - scroll;
        for (r, row) in rows.iter().enumerate() {
            let top = below;
            below += row.height(&m);
            let in_focus = *at == At::Row(r);
            // The name of a grid stays in view while its cards go past underneath. (Not
            // `clamp`, which panics if rounding puts one limit a hair past the other.)
            let y = m.rows_top.min(below - m.row_h(1)).max(top);
            let fade = fade_at(y);
            if y < m.h && fade > 0.0 {
                let color = pen.a(fade * pen.em(if in_focus { 0.95 } else { 0.55 }));
                let at = (m.margin_x, y + m.px(27.0));
                ink.text(Layer::Glow, &row.title, title_style, at, 0.0, m.content_w(), color);
            }
            let sx = row.scroll.value(now);
            if row.shape == Shape::Spotlight {
                let y = top;
                let fade = fade_at(y);
                let visible = y + m.title_h < m.h && fade > 0.0;
                if !visible && (y > m.h + m.line_h || y < m.rows_top - 1.5 * row.line_height(&m)) {
                    continue;
                }
                let front = spot_front(&m, y + m.title_h);
                // Back to front, so nearer cards cover further ones; on the stack, as a frame
                // allocates nothing.
                let first = (sx - FAN_BEHIND - 1.0).ceil().max(0.0) as usize;
                let mut order = [(0usize, 0.0f32); 10];
                let mut n = 0;
                for i in first..row.tiles.len() {
                    let rel = i as f32 - sx;
                    if rel >= FAN_AHEAD + 1.0 || n == order.len() {
                        break;
                    }
                    order[n] = (i, rel);
                    n += 1;
                }
                let order = &mut order[..n];
                order.sort_unstable_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
                for &mut (i, rel) in order {
                    let tile = &row.tiles[i];
                    let key = row.art_key(tile);
                    let (rect, shade, seen) = spot_card(&m, front, rel);
                    let shown = visible && seen > 0.0;
                    if let Some(t) = art.get_mut(&key) {
                        t.seen = t.seen.max(if shown { *frames } else { *frames - 1 });
                    } else if !asked.contains(&key) {
                        match source_of(tile) {
                            None => {
                                asked.insert(key);
                            }
                            Some(source) if shown => {
                                asked.insert(key);
                                ink.effects.push(Effect::NeedArt {
                                    tile: key,
                                    stamp: tile.stamp,
                                    source,
                                    kind: ArtKind::Spotlight,
                                });
                            }
                            Some(source) => near.push((key, tile.stamp, source, ArtKind::Spotlight)),
                        }
                    }
                    if !shown || i == row.focus {
                        continue;
                    }
                    let alpha = seen * fade;
                    let radius = (m.spot_radius() as f32 * rect.w / m.spot_w).round() as u16;
                    let texture = art.get(&key);
                    let full = texture.map_or(0.0, |t| ((now - t.born) / FADE_IN).clamp(0.0, 1.0) as f32);
                    if full < 1.0 {
                        ink.p.round(Layer::Cards, rect, radius, m.blank.a(alpha));
                        let style = m.style(Weight::Bold, 25.0);
                        let at = (rect.cx(), rect.cy() + m.px(9.0));
                        ink.text(
                            Layer::Cards,
                            &tile.label,
                            style,
                            at,
                            0.5,
                            rect.w - m.px(28.0),
                            m.pen.a(m.pen.em(0.8) * alpha),
                        );
                    }
                    if let Some(t) = texture {
                        let rim = RIM as f32 * rect.w / m.spot_art_w as f32;
                        ink.p.image(Layer::Cards, rect.grow(rim), t.tex, alpha * full);
                    }
                    ink.p.round(Layer::Cards, rect.grow(1.0), radius, m.base.a(shade * alpha));
                }
                let Some(tile) = row.tiles.get(row.focus) else { continue };
                let key = row.art_key(tile);
                let (rect, _, seen) = spot_card(&m, front, row.focus as f32 - sx);
                let place = Self::place(row.uid, tile.id);
                let pop = pops.iter().find(|p| p.place == place).map_or(0.0, |p| p.s.value(now));
                let texture = art.get(&key);
                let ring = ring(&cfg.look, pen, texture.map(|t| t.tint));
                // The room's light already takes its colour from the front card.
                if visible {
                    let card = Card {
                        tile,
                        rect,
                        pop: pop.clamp(0.0, 1.0),
                        focused: true,
                        fade: fade * seen,
                        art: texture,
                        art_w: m.spot_art_w as f32,
                        radius: m.spot_radius() as f32 * rect.w / m.spot_w,
                        ring,
                        pen,
                        locked: false,
                        label: None,
                        labels: Labels::Focused,
                        named: false,
                    };
                    card.paint(&mut ink, &m, now);
                    // Its details fade in as it arrives at the front.
                    let arrived = (1.0 - (sx - row.focus as f32).abs() * 1.6).clamp(0.0, 1.0);
                    let alpha = arrived * fade * if in_focus { 1.0 } else { 0.7 };
                    let at = (row.focus + 1, row.tiles.len());
                    let look = (cfg.look.accent, pen, words);
                    paint_details(&mut ink, wraps, &m, tile, front, at, alpha, in_focus, look);
                }
                continue;
            }
            for line in 0..row.lines() {
                let y = top + line as f32 * m.line_h;
                let fade = fade_at(y);
                let visible = y + m.title_h < m.h && fade > 0.0;
                if !visible && (y > m.h + m.line_h || y < m.rows_top - 1.5 * m.line_h) {
                    continue;
                }
                let cards = row.line(line);
                let first = ((sx - m.margin_x - m.card_w) / m.step()).floor().max(0.0) as usize;
                let last = (((sx + m.w) / m.step()).ceil().max(0.0) as usize).min(cards.len());
                for column in first.saturating_sub(3)..(last + 3).min(cards.len()) {
                    let i = cards.start + column;
                    let tile = &row.tiles[i];
                    let shown = visible && (first..last).contains(&column);
                    if let Some(t) = art.get_mut(&tile.id) {
                        t.seen = t.seen.max(if shown { *frames } else { *frames - 1 });
                    } else if !asked.contains(&tile.id) {
                        match source_of(tile) {
                            // Nothing to fetch; the card shows its name.
                            None => {
                                asked.insert(tile.id);
                            }
                            Some(source) if shown => {
                                asked.insert(tile.id);
                                let (stamp, kind) = (tile.stamp, ArtKind::Card);
                                let need = Effect::NeedArt { tile: tile.id, stamp, source, kind };
                                ink.effects.push(need);
                            }
                            Some(source) => near.push((tile.id, tile.stamp, source, ArtKind::Card)),
                        }
                    }
                    if !shown {
                        continue;
                    }
                    let x = m.margin_x + column as f32 * m.step() - sx;
                    let focused = in_focus && i == row.focus;
                    let place = Self::place(row.uid, tile.id);
                    let pop = pops.iter().find(|p| p.place == place).map_or(0.0, |p| p.s.value(now));
                    let texture = art.get(&tile.id);
                    let ring = ring(&cfg.look, pen, texture.map(|t| t.tint));
                    let card = Card {
                        tile,
                        rect: Rect::new(x, y + m.title_h, m.card_w, m.card_h),
                        pop: pop.clamp(0.0, 1.0),
                        focused,
                        fade,
                        art: texture,
                        art_w: m.art_w as f32,
                        radius: m.radius as f32,
                        ring,
                        pen,
                        locked: tile.app_key().is_some_and(|k| cfg.locked.contains(k)),
                        label: (focused && moving).then_some(hint),
                        labels: cfg.look.labels,
                        named: true,
                    };
                    card.paint(&mut ink, &m, now);
                }
            }
        }
        // Fetch what is just out of sight, but only into spare room: evicting art to make
        // space for guesses would have it loading in circles.
        let mut room = limit.saturating_sub(asked.len());
        for (tile, stamp, source, kind) in near {
            if room == 0 {
                break;
            }
            if asked.insert(tile) {
                ink.effects.push(Effect::NeedArt { tile, stamp, source, kind });
                room -= 1;
            }
        }
    }

    fn paint_bar(&mut self, now: Time) {
        let m = self.m;
        let clock = m.style(Weight::Bold, 42.0);
        let small = m.style(Weight::Regular, 25.0);
        let centers: [(f32, f32); BAR.len()] = std::array::from_fn(|i| self.bar_center(i));
        let names = [self.s.get("bar.search"), self.s.get("bar.settings")];
        let offline = (!self.online).then(|| self.s.get("bar.offline"));
        let tip = (!self.cfg.menu_found && matches!(self.at, At::Row(_)) && !self.rows.is_empty())
            .then(|| self.s.get("bar.tip"));
        let accent = self.cfg.look.accent;
        let pen = self.wall_pen();
        let Self { p, texts, effects, pops, clock: time, date, .. } = self;
        let mut ink = Ink { p, texts, effects };
        let base = m.margin_y + m.px(41.0);
        let w = ink.text(Layer::Base, time, clock, (m.margin_x, base), 0.0, m.w, pen.a(pen.em(0.95)));
        let after = m.margin_x + w + m.px(20.0);
        ink.text(Layer::Base, date, small, (after, base), 0.0, m.w * 0.4, pen.a(pen.em(0.55)));
        for (i, (&(cx, cy), key)) in centers.iter().zip(BAR).enumerate() {
            let place = Self::bar_place(i);
            let pop = pops.iter().find(|p| p.place == place).map_or(0.0, |p| p.s.value(now)).clamp(0.0, 1.0);
            let r = m.px(28.0) * (1.0 + 0.14 * pop);
            let disc = Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r);
            let radius = m.px(28.0) as u16;
            ink.p.round(Layer::Base, disc, radius, pen.a(0.09 * (1.0 - pop)));
            ink.p.round(Layer::Base, disc, radius, accent.a(pop));
            let icon = if key == crate::launcher::Key::Search { Icon::Search } else { Icon::Settings };
            ink.p.icon(Layer::Base, icon, cx, cy, m.px(30.0), pen.ink.mix(m.on_accent, pop).a(0.95));
            if pop > 0.0 {
                let at = (m.w - m.margin_x, cy + m.px(68.0));
                ink.text(Layer::Base, names[i], small, at, 1.0, m.w, pen.a(pen.em(0.8) * pop));
            }
        }
        let right = centers[0].0 - m.px(56.0);
        if let Some(text) = offline {
            let mark = pen.mark(accent).a(1.0);
            let w = ink.text(Layer::Base, text, small, (right, base - m.px(6.0)), 1.0, m.w, mark);
            let at = (right - w - m.px(26.0), centers[0].1);
            ink.p.icon(Layer::Base, Icon::Offline, at.0, at.1, m.px(30.0), mark);
        } else if let Some(text) = tip {
            ink.text(Layer::Base, text, small, (right, base - m.px(6.0)), 1.0, m.w, pen.a(pen.em(0.55)));
        }
    }

    fn paint_overlays(&mut self, now: Time) {
        let m = self.m;
        let slide = self.slide.value(now).clamp(0.0, 1.0);
        let accent = self.cfg.look.accent;
        let bind_hint = self.s.get("bind.hint");
        let wait = self.pin_wait(now);
        let open = self.overlays.iter().rposition(|o| matches!(o, Overlay::Panel(_)));
        let pin_title = match self.overlays.last() {
            Some(Overlay::Pin(p)) => self.pin_title(p, wait),
            _ => String::new(),
        };
        let Self { p, texts, effects, overlays, leaving, toast, cfg, .. } = self;
        let mut ink = Ink { p, texts, effects };
        let panel = match open.map(|i| &overlays[i]) {
            Some(Overlay::Panel(p)) => Some(p),
            _ => leaving.as_ref(),
        };
        if let Some(panel) = panel.filter(|_| slide > 0.0) {
            ink.p.rect(Layer::Panel, m.screen(), m.shade.a(0.5 * slide));
            panel.paint(&mut ink, &m, now, slide, accent);
        }
        match overlays.last() {
            Some(Overlay::Pin(pad)) => pad.paint(&mut ink, &m, now, accent, &pin_title),
            Some(Overlay::Pattern(i)) => {
                crate::patterns::draw(ink.p, &m, crate::patterns::ALL[*i]);
            }
            Some(Overlay::Bind { label, .. }) => {
                ink.p.rect(Layer::Panel, m.screen(), m.shade.a(0.5));
                let title = m.style(Weight::Bold, 40.0);
                let body = m.style(Weight::Regular, 27.0);
                let (cx, cy) = ((m.w * 0.5).round(), (m.h * 0.5).round());
                let text = ink.width(label, title, m.w * 0.7).max(ink.width(bind_hint, body, m.w * 0.8));
                let half = (text * 0.5).round() + m.px(64.0);
                let sheet = Rect::new(cx - half, cy - m.px(170.0), 2.0 * half, m.px(274.0));
                ink.p.round(Layer::Panel, sheet, m.px(30.0) as u16, m.sheet.a(1.0));
                ink.p.icon(
                    Layer::Panel,
                    Icon::Key,
                    cx,
                    cy - m.px(90.0),
                    m.px(72.0),
                    m.pen.mark(accent).a(1.0),
                );
                ink.text(Layer::Panel, label, title, (cx, cy), 0.5, m.w * 0.7, m.pen.a(1.0));
                let at = (cx, cy + m.px(48.0));
                ink.text(Layer::Panel, bind_hint, body, at, 0.5, m.w * 0.8, m.pen.a(m.pen.em(0.7)));
            }
            _ => {}
        }
        // Calibration pictures must stay clean.
        let pattern = matches!(overlays.last(), Some(Overlay::Pattern(_)));
        let elsewhere = cfg.look.layout == Layout::Halo;
        if let Some((text, _)) = toast.as_ref().filter(|_| !pattern && !elsewhere) {
            let style = m.style(Weight::Regular, 26.0);
            let w = (ink.width(text, style, m.w * 0.8) + m.px(72.0)).round();
            let r = Rect::new(((m.w - w) * 0.5).round(), m.h - m.margin_y - m.px(76.0), w, m.px(68.0));
            ink.p.round(Layer::Panel, r, m.px(34.0) as u16, m.sheet.a(0.97));
            let at = (m.w * 0.5, r.cy() + m.px(9.0));
            ink.text(Layer::Panel, text, style, at, 0.5, m.w * 0.8, m.pen.a(m.pen.em(0.95)));
        }
        if self.hud {
            self.paint_hud();
        }
    }

    fn pin_title(&self, p: &PinPad, wait: Option<u32>) -> String {
        if let Some(left) = wait {
            return self.s.with("pin.wait", &left.to_string());
        }
        let key = match (&p.after, p.wrong) {
            (After::Choose, true) => "pin.mismatch",
            (_, true) => "pin.wrong",
            (After::Choose, _) => "pin.choose",
            (After::Confirm(_), _) => "pin.again",
            _ => "pin.enter",
        };
        self.s.get(key).into()
    }

    fn paint_hud(&mut self) {
        let m = self.m;
        let s = self.stats;
        let style = m.style(Weight::Regular, 20.0);
        let text = format!(
            "{:.2} ms/frame  worst {:.2}  frames {}  missed {}  quads {}  draws {}  art {}",
            s.cpu_ms,
            s.worst_ms,
            s.frames,
            s.missed,
            self.frame.quads.len(),
            self.frame.batches() + 1,
            self.art.len(),
        );
        let run = self.p.line(&text, style, m.w);
        let r = Rect::new(m.margin_x, m.h - m.px(42.0), run.width + m.px(24.0), m.px(32.0));
        self.p.rect(Layer::Panel, r, m.shade.a(0.75));
        self.p.stamp(Layer::Panel, &run, r.x + m.px(12.0), r.y + m.px(23.0), Rgb(140, 230, 160).a(1.0));
    }
}

/// On a light wall, adding light would only burn out to white. The colour in focus filters
/// the wall instead, like light through a coloured shade, and faintly, so dark text anywhere
/// on the wall keeps its contrast: at most this much of the wall is taken away.
pub(crate) const STAIN: f32 = 0.16;

/// Fills the backdrop grid with light falling off from `center`.
fn light(mesh: &mut [[u16; 3]; MESH_POINTS], m: &Metrics, center: (f32, f32), rgb: [f32; 3]) {
    const STRENGTH: f32 = 0.30;
    let (rx, ry) = (m.w * 0.62, m.h * 0.95);
    let base = [m.base.0, m.base.1, m.base.2].map(|c| c as f32 * 257.0);
    let (tint, filter) = if m.pen.paper {
        ([0.0; 3], rgb.map(|c| STAIN * (1.0 - c / 255.0)))
    } else {
        (rgb.map(|c| c * 257.0 * STRENGTH), [0.0; 3])
    };
    for (j, row) in mesh.chunks_exact_mut(MESH_COLS + 1).enumerate() {
        let dy = (j as f32 * m.h / MESH_ROWS as f32 - center.1) / ry;
        for (i, out) in row.iter_mut().enumerate() {
            let dx = (i as f32 * m.w / MESH_COLS as f32 - center.0) / rx;
            let k = (1.0 - dx * dx - dy * dy).max(0.0);
            let k = k * k;
            for c in 0..3 {
                out[c] = (base[c] * (1.0 - filter[c] * k) + tint[c] * k) as u16;
            }
        }
    }
}

impl Card<'_> {
    fn paint(&self, ink: &mut Ink, m: &Metrics, now: Time) {
        let r = self.rect.scale(1.0 + (POP - 1.0) * self.pop);
        let grown = r.w / self.rect.w;
        let radius = (self.radius * grown).round() as u16;
        // A card stays above its own glow until it has finished shrinking, or the glow would
        // shine on its face. A blank has no layer of its own there, so it goes in with the glow.
        let (image, marks, blank) = if self.focused || self.pop > 0.0 {
            (Layer::FocusCard, Layer::Top, Layer::Glow)
        } else {
            (Layer::Cards, Layer::Glow, Layer::Base)
        };
        if self.pop > 0.0 {
            let blur = m.px(44.0) as u16;
            let color = self.ring.a(0.34 * self.pop * self.fade);
            ink.p.glow(Layer::Glow, r, radius, blur, color);
        }
        let shown = self.art.map_or(0.0, |t| ((now - t.born) / FADE_IN).clamp(0.0, 1.0) as f32);
        if shown < 1.0 {
            self.paint_blank(ink, m, r, radius, blank);
        }
        if let Some(t) = self.art {
            let rim = RIM as f32 * r.w / self.art_w;
            ink.p.image(image, r.grow(rim), t.tex, self.fade * shown);
        }
        if let Some(done) = self.tile.progress {
            let pad = m.px(12.0) * grown;
            let bar = Rect::new(r.x + pad, r.bottom() - pad - m.px(6.0), r.w - 2.0 * pad, m.px(6.0));
            let round = m.px(3.0) as u16;
            // On the artwork, so dark and white whatever the palette.
            ink.p.round(marks, bar, round, m.shade.a(0.6 * self.fade));
            let fill = Rect { w: (bar.w * done).max(bar.h), ..bar };
            ink.p.round(marks, fill, round, Pen::NIGHT.a(self.fade));
        }
        if self.locked {
            let (cx, cy) = (r.right() - m.px(26.0), r.y + m.px(26.0));
            let s = m.px(17.0);
            ink.p.round(
                marks,
                Rect::new(cx - s, cy - s, 2.0 * s, 2.0 * s),
                s as u16,
                m.shade.a(0.65 * self.fade),
            );
            ink.p.icon(marks, Icon::Lock, cx, cy, m.px(20.0), Pen::NIGHT.a(self.fade));
        }
        if self.pop > 0.0 {
            let gap = m.px(6.0);
            let color = self.ring.a(self.pop * self.fade);
            ink.p.ring(Layer::Top, r.grow(gap), radius + gap as u16, m.px(4.0).max(1.0), color);
        }
        if self.named {
            self.paint_label(ink, m);
        }
    }

    fn paint_blank(&self, ink: &mut Ink, m: &Metrics, r: Rect, radius: u16, layer: Layer) {
        ink.p.round(layer, r, radius, m.blank.a(self.fade));
        let style = m.style(Weight::Bold, 25.0);
        let color = m.pen.a(m.pen.em(0.88) * self.fade);
        let mut y = r.cy() + m.px(9.0);
        if matches!(self.tile.what, What::Input(_)) {
            ink.p.icon(layer, Icon::Input, r.cx(), r.cy() - m.px(20.0), m.px(48.0), color);
            y = r.cy() + m.px(40.0);
        }
        ink.text(layer, &self.tile.label, style, (r.cx(), y), 0.5, r.w - m.px(28.0), color);
    }

    fn paint_label(&self, ink: &mut Ink, m: &Metrics) {
        let y = self.rect.bottom() + m.px(43.0);
        let strong = m.style(Weight::Bold, 26.0);
        let quiet = m.style(Weight::Regular, 23.0);
        let resting = 1.0 - self.pop;
        if self.labels == Labels::Always && resting > 0.0 {
            let color = self.pen.a(self.pen.em(0.6) * resting * self.fade);
            let at = (self.rect.x, y);
            ink.text(Layer::Base, &self.tile.label, quiet, at, 0.0, self.rect.w, color);
        }
        // An input's name is already on its card.
        if self.pop <= 0.0 || matches!(self.tile.what, What::Input(_)) {
            return;
        }
        let alpha = self.pop * self.fade;
        let detail = self.label.unwrap_or(&self.tile.detail);
        // With every card named, the neighbours' names are in the way: keep to this card.
        let own = self.labels == Labels::Always;
        let max = if own { self.rect.scale(POP).w } else { m.w * 0.42 };
        let gap = m.px(14.0);
        let name_w = ink.width(&self.tile.label, strong, max);
        let detail_w = if detail.is_empty() { 0.0 } else { gap + ink.width(detail, quiet, max) };
        let detail = if own && name_w + detail_w > max { "" } else { detail };
        // Starts under the card, but shifts left rather than run off the screen.
        let left = match own {
            true => self.rect.scale(POP).x,
            false => self.rect.scale(POP).x.min(m.w - m.margin_x - name_w - detail_w).max(m.margin_x * 0.5),
        };
        let pen = self.pen;
        ink.text(Layer::Top, &self.tile.label, strong, (left, y), 0.0, max, pen.a(pen.em(0.97) * alpha));
        if !detail.is_empty() {
            let at = (left + name_w + gap, y);
            ink.text(Layer::Top, detail, quiet, at, 0.0, max, pen.a(pen.em(0.62) * alpha));
        }
    }
}

/// The focus ring for a card whose art has this tint, if any, standing out from the wall.
fn ring(look: &Look, pen: Pen, tint: Option<Rgb>) -> Rgb {
    match look.ring {
        RingColor::App => pen.strong(tint.unwrap_or(look.accent)),
        RingColor::Accent => pen.mark(look.accent),
    }
}

/// What to fetch for a card's art, if anything.
fn source_of(tile: &Tile) -> Option<Source> {
    match &tile.what {
        What::App(k) => Some(Source::App(k.clone())),
        What::Program { poster, .. } if !poster.is_empty() => Some(Source::Poster(poster.clone())),
        _ => None,
    }
}

/// Beside a spotlight's front card: where it is in the row, its name, details, summary, how
/// much has been watched, and what OK does.
#[allow(clippy::too_many_arguments)]
fn paint_details(
    ink: &mut Ink,
    wraps: &mut HashMap<u64, Vec<String>>,
    m: &Metrics,
    tile: &Tile,
    front: Rect,
    (n, of): (usize, usize),
    alpha: f32,
    in_focus: bool,
    (accent, pen, [play, resume, watched]): (Rgb, Pen, [&str; 3]),
) {
    if alpha <= 0.0 {
        return;
    }
    const L: Layer = Layer::Top;
    let x = front.right() + m.px(FAN) * FAN_AHEAD + m.px(40.0);
    let w = (m.w - m.margin_x - x).max(m.px(200.0));
    let mut y = front.y + m.px(26.0);
    let kicker = m.style(Weight::Bold, 22.0);
    let mut buf = [0u8; 160];
    let count = on_stack(&mut buf, format_args!("{n} / {of}"));
    ink.text(L, count, kicker, (x, y), 0.0, w, pen.strong(accent).a(0.95 * alpha));
    y += m.px(58.0);
    let title = m.style(Weight::Bold, 48.0);
    for line in wrapped(ink, wraps, &tile.label, title, w).iter().take(2) {
        ink.text(L, line, title, (x, y), 0.0, w, pen.a(pen.em(0.97) * alpha));
        y += m.px(54.0);
    }
    if !tile.detail.is_empty() {
        let style = m.style(Weight::Regular, 26.0);
        ink.text(L, &tile.detail, style, (x, y), 0.0, w, pen.a(pen.em(0.7) * alpha));
        y += m.px(42.0);
    }
    let bottom = front.bottom();
    // As much of the summary as fits above the progress and the button.
    let limit = bottom - m.px(if tile.progress.is_some() { 134.0 } else { 90.0 });
    if !tile.summary.is_empty() {
        let style = m.style(Weight::Regular, 24.0);
        y += m.px(4.0);
        let lines = wrapped(ink, wraps, &tile.summary, style, w);
        let room = ((limit - y) / m.px(34.0)).floor().max(0.0) as usize + 1;
        let room = if y > limit { 0 } else { room.min(3) };
        for (i, line) in lines.iter().take(room).enumerate() {
            let cut = i + 1 == room && lines.len() > room;
            let mut buf = [0u8; 400];
            let line = if cut {
                on_stack(&mut buf, format_args!("{}…", line.trim_end_matches(['.', ',', ' '])))
            } else {
                line.as_str()
            };
            ink.text(L, line, style, (x, y), 0.0, w, pen.a(pen.em(0.6) * alpha));
            y += m.px(34.0);
        }
    }
    if let Some(done) = tile.progress {
        let small = m.style(Weight::Regular, 22.0);
        let (before, after) = watched.split_once("{}").unwrap_or(("", watched));
        let text = on_stack(&mut buf, format_args!("{before}{:.0}%{after}", done * 100.0));
        ink.text(L, text, small, (x, bottom - m.px(98.0)), 0.0, w, pen.a(pen.em(0.6) * alpha));
        let bar = Rect::new(x, bottom - m.px(84.0), w.min(m.px(420.0)), m.px(8.0));
        let round = m.px(4.0) as u16;
        ink.p.round(L, bar, round, pen.a(0.14 * alpha));
        ink.p.round(L, Rect { w: (bar.w * done).max(bar.h), ..bar }, round, pen.strong(accent).a(alpha));
    }
    // What OK does, as a button: lit while the row has focus.
    let label = if tile.progress.is_some_and(|p| p > 0.0) { resume } else { play };
    let style = m.style(Weight::Bold, 26.0);
    let text_w = ink.width(label, style, w);
    let pill = Rect::new(x, bottom - m.px(62.0), text_w + m.px(98.0), m.px(62.0));
    let (fill, ink_color) =
        if in_focus { (accent.a(alpha), m.on_accent) } else { (pen.a(0.1 * alpha), pen.ink) };
    ink.p.round(L, pill, (pill.h / 2.0) as u16, fill);
    ink.p.icon(L, Icon::Play, pill.x + m.px(38.0), pill.cy(), m.px(26.0), ink_color.a(0.95 * alpha));
    ink.text(
        L,
        label,
        style,
        (pill.x + m.px(66.0), pill.cy() + m.px(9.0)),
        0.0,
        w,
        ink_color.a(0.95 * alpha),
    );
}

/// Formats into a buffer on the stack, so a frame allocates nothing. Whatever does not fit
/// is left off.
pub(crate) fn on_stack<'a>(buf: &'a mut [u8], args: std::fmt::Arguments) -> &'a str {
    use std::io::Write;
    let mut at = std::io::Cursor::new(&mut buf[..]);
    let _ = at.write_fmt(args);
    let n = at.position() as usize;
    match std::str::from_utf8(&buf[..n]) {
        Ok(s) => s,
        Err(e) => std::str::from_utf8(&buf[..e.valid_up_to()]).unwrap_or_default(),
    }
}

/// [`wrap`], remembered. Text the built-in fonts cannot draw stays on one line: measuring
/// every way of breaking it would ask the host to draw each one.
pub(crate) fn wrapped<'w>(
    ink: &mut Ink,
    wraps: &'w mut HashMap<u64, Vec<String>>,
    text: &str,
    style: Style,
    max: f32,
) -> &'w [String] {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (text, style, max.to_bits()).hash(&mut h);
    wraps.entry(h.finish()).or_insert_with(|| match ink.p.fonts.covers(text, style.weight) {
        true if style.weight.whole() => even(ink, text, style, max),
        true => wrap(ink, text, style, max),
        false => vec![text.to_string()],
    })
}

/// Breaks text where its lines come out most alike in length, as Android does, rather than
/// filling each in turn. For the Halo layout, whose lines should end where Halo's do.
fn even(ink: &mut Ink, text: &str, style: Style, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let space = ink.width("n n", style, f32::MAX) - ink.width("nn", style, f32::MAX);
    for para in text.lines() {
        let words: Vec<&str> = para.split(' ').collect();
        let widths: Vec<f32> = words.iter().map(|w| ink.width(w, style, f32::MAX)).collect();
        // The least unevenness from each word to the end, and where its line then stops. The
        // last line may be as short as it likes.
        let mut best = vec![(0.0f32, words.len()); words.len() + 1];
        for from in (0..words.len()).rev() {
            let mut found = (f32::INFINITY, from + 1);
            let mut used = -space;
            for to in from + 1..=words.len() {
                used += space + widths[to - 1];
                if used > max && to > from + 1 {
                    break;
                }
                let slack = if to == words.len() { 0.0 } else { (max - used).max(0.0) };
                let cost = slack * slack + best[to].0;
                if cost <= found.0 {
                    found = (cost, to);
                }
            }
            best[from] = found;
        }
        let mut from = 0;
        while from < words.len() {
            let to = best[from].1;
            lines.push(words[from..to].join(" "));
            from = to;
        }
    }
    lines
}

/// Breaks text into lines no wider than `max`, honouring existing line breaks.
fn wrap(ink: &mut Ink, text: &str, style: Style, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split(' ') {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || ink.width(&longer, style, f32::MAX) <= max {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        lines.push(line);
    }
    lines
}

impl Panel {
    fn paint(&self, ink: &mut Ink, m: &Metrics, now: Time, slide: f32, accent: Rgb) {
        const L: Layer = Layer::Panel;
        let rows = Launcher::PANEL_ROWS;
        let inset = m.px(28.0);
        let w = m.px(PANEL_W);
        let away = (1.0 - slide) * (w + inset);
        let sheet = Rect::new(m.w - w - inset + away, inset, w, m.h - 2.0 * inset);
        ink.p.round(L, sheet, m.px(30.0) as u16, m.sheet.a(1.0));
        let left = sheet.x + m.px(48.0);
        let inner = w - m.px(96.0);
        let title = m.style(Weight::Bold, 38.0);
        let body = m.style(Weight::Regular, NOTE_PX);
        let label = m.style(Weight::Regular, 28.0);
        let mut y = sheet.y + m.px(78.0);
        let pen = m.pen;
        ink.text(L, &self.title, title, (left, y), 0.0, inner, pen.a(1.0));
        y += m.px(18.0);
        for line in &self.note {
            y += m.px(32.0);
            ink.text(L, line, body, (left, y), 0.0, inner, pen.a(pen.em(0.62)));
        }
        y += m.px(24.0);
        let pitch = m.px(76.0);
        // A long note leaves less room, so count what actually fits.
        let room = ((sheet.bottom() - m.px(20.0) - y) / pitch).floor().max(1.0);
        let fit = room.min(rows as f32);
        let mut first = self.scroll.value(now);
        if fit < rows as f32 {
            let most = (self.items.len() as f32 - fit).max(0.0);
            first = first.max(self.focus as f32 + 1.0 - fit).min(most);
        }
        for (i, item) in self.items.iter().enumerate() {
            let slot = i as f32 - first;
            // Items part way in or out of the list are faded, which avoids clipping.
            let show = (slot + 1.0).min(fit - slot).clamp(0.0, 1.0);
            if show <= 0.0 {
                continue;
            }
            let focused = i == self.focus;
            let r = Rect::new(sheet.x + m.px(20.0), y + slot * pitch, w - m.px(40.0), pitch - m.px(6.0));
            if focused {
                ink.p.round(L, r, m.px(20.0) as u16, accent.a(show));
            }
            let ink_color = if focused { m.on_accent } else { pen.ink };
            let strong = ink_color.a(show * if focused { 1.0 } else { pen.em(0.9) });
            let quiet = ink_color.a(show * if focused { 0.8 } else { pen.em(0.55) });
            let base = r.cy() + m.px(10.0);
            let mut x = left;
            if let Some(icon) = item.icon {
                ink.p.icon(L, icon, x + m.px(15.0), r.cy(), m.px(32.0), strong);
                x += m.px(50.0);
            }
            let mut right = r.right() - m.px(28.0);
            let stepper = matches!(item.act, Act::Step(_));
            let arrow = m.px(26.0);
            if stepper {
                ink.p.icon(L, Icon::Right, right - arrow * 0.5, r.cy(), arrow, quiet);
                right -= arrow + m.px(6.0);
            }
            let value_w = ink.text(L, &item.value, label, (right, base), 1.0, inner * 0.6, quiet);
            right -= value_w;
            if stepper {
                right -= m.px(6.0) + arrow;
                ink.p.icon(L, Icon::Left, right + arrow * 0.5, r.cy(), arrow, quiet);
            }
            let max = (right - x - m.px(16.0)).max(1.0);
            ink.text(L, &item.label, label, (x, base), 0.0, max, strong);
        }
        let end = y + fit * pitch - m.px(2.0);
        if first + fit < self.items.len() as f32 - 0.01 {
            ink.p.icon(L, Icon::Down, sheet.cx(), end, m.px(26.0), pen.a(pen.em(0.5)));
        }
    }
}

impl PinPad {
    fn paint(&self, ink: &mut Ink, m: &Metrics, now: Time, accent: Rgb, title: &str) {
        const L: Layer = Layer::Panel;
        ink.p.rect(L, m.screen(), m.shade.a(0.5));
        let pen = m.pen;
        let cx = m.w * 0.5;
        let top = m.h * 0.5 - m.px(290.0);
        let sheet = Rect::new(cx - m.px(330.0), top - m.px(80.0), m.px(660.0), m.px(740.0));
        ink.p.round(L, sheet, m.px(30.0) as u16, m.sheet.a(1.0));
        let head = m.style(Weight::Bold, 36.0);
        ink.text(L, title, head, (cx, top), 0.5, sheet.w - m.px(48.0), pen.a(1.0));
        let dx = self.shake.value(now);
        for i in 0..crate::config::Pin::LEN {
            let x = cx + (i as f32 - 1.5) * m.px(44.0) + dx;
            let r = m.px(11.0);
            let dot = Rect::new(x - r, top + m.px(46.0), 2.0 * r, 2.0 * r);
            let filled = i < self.digits.len();
            ink.p.round(L, dot, r as u16, if filled { pen.mark(accent).a(1.0) } else { pen.a(0.25) });
        }
        let digit = m.style(Weight::Bold, 40.0);
        for (j, row) in PAD.iter().enumerate() {
            for (i, d) in row.iter().enumerate() {
                let Some(d) = d else { continue };
                let (x, y) =
                    (cx + (i as f32 - 1.0) * m.px(120.0), top + m.px(160.0) + j as f32 * m.px(120.0));
                let r = m.px(50.0);
                let focused = self.at == (i, j);
                let color = if focused { accent.a(1.0) } else { pen.a(0.10) };
                ink.p.round(L, Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r as u16, color);
                let ink_color = if focused { m.on_accent.a(0.95) } else { pen.a(pen.em(0.95)) };
                let base = y + m.px(14.0);
                ink.text(L, &d.to_string(), digit, (x, base), 0.5, m.w, ink_color);
            }
        }
    }
}

/// Rows whose cards the user arranges by hand; used by the state dump.
pub(crate) fn kind_name(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Favourites => "favourites",
        RowKind::Continue => "continue",
        RowKind::Apps => "apps",
        RowKind::Phone => "phone",
        RowKind::Inputs => "inputs",
        RowKind::Custom => "custom",
        RowKind::Plugin => "plugin",
    }
}
