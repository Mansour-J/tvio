//! The Halo layout, as Halo Launcher has it: a ring of posters turned away on either side of
//! the one in front, that title's details beside it, a dock of apps below, and the whole
//! room lit by its artwork.
//!
//! It is another way to draw and to move through the same rows: `rows[0]` is the ring and
//! `rows[1]`, if there is one, the dock. So locks, menus, shortcuts and screen readers work
//! as they do in rows of cards.
//!
//! Sizes and times are Halo's own, on a canvas 1920 across, so the two can be compared.

use crate::anim::{Glide, Time, ease};
use crate::art::{Art, ArtKind, RIM};
use crate::atlas::Shape;
use crate::color::Rgb;
use crate::config::{Layout, Motion, RowKind, Wall};
use crate::draw::{Ink, on_stack, wrapped};
use crate::frame::{Backdrop, LUMA, MESH_COLS, MESH_POINTS, MESH_ROWS};
use crate::geom::Rect;
use crate::icons::Icon;
use crate::launcher::{At, Effect, FADE_IN, Launcher, Overlay, Source, Texture};
use crate::metrics::Metrics;
use crate::model::{Tile, What, hash};
use crate::paint::{Layer, Turn};
use crate::strings::Strings;
use crate::text::{Style, Weight};
use std::collections::{HashMap, HashSet};

const VOID: Rgb = Rgb(4, 6, 12);
const TEXT: Rgb = Rgb(234, 242, 255);
/// Text and lines at less than full strength.
const MIST: Rgb = Rgb(214, 228, 255);
const DIM: f32 = 0.56;
const FAINT: f32 = 0.28;
const HUD: Rgb = Rgb(143, 232, 255);
const AMBER: Rgb = Rgb(255, 181, 71);
/// The accent with no network, when the screen goes grey-blue.
const OFFLINE: Rgb = Rgb(150, 165, 190);

/// A side poster loses some of its colour; with no network they all lose most of it, and
/// some light. How much of each is left.
const SIDE: (f32, f32) = (0.8, 1.0);
const OFF_FOCUS: (f32, f32) = (0.35, 0.82);
const OFF_SIDE: (f32, f32) = (0.1, 0.6);

/// The poster in front, before it is scaled up a little.
const POSTER: Rect = Rect::new(400.0, 230.0, 300.0, 450.0);
const FRONT: f32 = 1.05;
/// Posters drawn on either side of the front one.
const SIDES: usize = 3;
/// Apps in the dock at once. With more, it slides.
const DOCK: usize = 4;
const CAPSULE: (f32, f32) = (250.0, 92.0);
const PITCH: f32 = 272.0;

/// The launch picture is up this long before the app opens, and at most this long after, if
/// the app never covers it.
const LAUNCH: Time = 0.42;
const LINGER: Time = 2.0;

type Mesh = Box<[[f32; 3]; MESH_POINTS]>;

/// A title on its way to opening, shown large.
struct Leaving {
    tile: Tile,
    effect: Option<Effect>,
    start: Time,
    open: Time,
}

pub(crate) struct Halo {
    /// Which poster is in front, in posters.
    ring: Glide,
    /// The posters come out from the middle when they first appear.
    enter: Glide,
    /// Everything but the dock, darker while the dock has focus.
    dim: Glide,
    info: Glide,
    slide: Glide,
    gauge: Glide,
    dock: Glide,
    /// First app in the dock.
    window: Glide,
    gear: Glide,
    /// Apps lifting out of the dock, or settling back.
    lit: Vec<(u64, Glide)>,
    /// The title whose details are up.
    shown: Option<u64>,
    /// The room's colour, changing from one to the other.
    tint: [Rgb; 2],
    shift: Glide,
    /// The room's blurred artwork, likewise.
    wash: [Mesh; 2],
    hung: Option<u64>,
    wash_in: Glide,
    grey: Glide,
    /// The backdrop has to be worked out again.
    stale: bool,
    washes: HashMap<u64, (Vec<[u8; 3]>, Rgb)>,
    leaving: Option<Leaving>,
    toast: Glide,
    said: String,
}

impl Halo {
    pub fn new() -> Self {
        let bare = || Box::new([[VOID.0, VOID.1, VOID.2].map(|c| c as f32 / 255.0 / 0.42); MESH_POINTS]);
        Self {
            ring: Glide::new(0.0),
            enter: Glide::new(0.0),
            dim: Glide::new(1.0),
            info: Glide::new(1.0),
            slide: Glide::new(0.0),
            gauge: Glide::new(0.0),
            dock: Glide::new(0.0),
            window: Glide::new(0.0),
            gear: Glide::new(0.0),
            lit: Vec::new(),
            shown: None,
            tint: [HUD; 2],
            shift: Glide::new(1.0),
            wash: [bare(), bare()],
            hung: None,
            wash_in: Glide::new(1.0),
            grey: Glide::new(0.0),
            stale: true,
            washes: HashMap::new(),
            leaving: None,
            toast: Glide::new(0.0),
            said: String::new(),
        }
    }

    fn glides(&mut self) -> impl Iterator<Item = &mut Glide> {
        [
            &mut self.ring,
            &mut self.enter,
            &mut self.dim,
            &mut self.info,
            &mut self.slide,
            &mut self.gauge,
            &mut self.dock,
            &mut self.window,
            &mut self.gear,
            &mut self.shift,
            &mut self.wash_in,
            &mut self.grey,
            &mut self.toast,
        ]
        .into_iter()
        .chain(self.lit.iter_mut().map(|l| &mut l.1))
    }

    pub fn moving(&self) -> bool {
        let all = [
            &self.ring,
            &self.enter,
            &self.dim,
            &self.info,
            &self.slide,
            &self.gauge,
            &self.dock,
            &self.window,
            &self.gear,
            &self.shift,
            &self.wash_in,
            &self.grey,
            &self.toast,
        ];
        self.leaving.is_some() || all.into_iter().chain(self.lit.iter().map(|l| &l.1)).any(Glide::moving)
    }

    /// Something about the light has changed.
    pub fn stale(&mut self) {
        self.stale = true;
    }

    /// Whether something is opening, when buttons do nothing.
    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }

    pub fn stay(&mut self) {
        self.leaving = None;
    }

    /// The graphics chip forgot everything; blurred artwork is asked for again with the rest.
    pub fn forget(&mut self) {
        self.washes.clear();
        self.hung = None;
        self.stale = true;
    }
}

/// The three-dimensional place of a poster: how far across, its size, how far it is turned,
/// and how visible it is.
fn pose(from_front: i32) -> [f32; 4] {
    let (a, s) = (from_front.abs() as f32, from_front.signum() as f32);
    let depth = 1700.0 / (1700.0 + 190.0 * a);
    if from_front == 0 {
        return [0.0, FRONT, 0.0, 1.0];
    }
    let alpha = if a > SIDES as f32 { 0.0 } else { 1.0 - 0.16 * a };
    [s * (200.0 + (a - 1.0) * 150.0) * depth, depth, -s * 38f32.to_radians(), alpha]
}

fn between<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Writing on the screen at Halo's sizes.
struct Desk<'a, 'b> {
    ink: &'a mut Ink<'b>,
    m: &'a Metrics,
    layer: Layer,
    alpha: f32,
}

/// Typeface, size, and space between letters.
type Face = (Weight, f32, f32);

impl Desk<'_, '_> {
    fn style(&self, (weight, size, track): Face) -> Style {
        self.m.style(weight, size).spaced(track)
    }

    /// How far a line of text reaches above and below its baseline.
    fn reach(&self, face: Face) -> (f32, f32) {
        let (up, down) = self.ink.p.fonts.reach(self.style(face));
        (up.round(), down.round())
    }

    fn height(&self, face: Face) -> f32 {
        let (up, down) = self.reach(face);
        up + down
    }

    /// One line with its top at `y`; returns its width.
    fn text(&mut self, text: &str, face: Face, (x, y): (f32, f32), max: f32, color: Rgb, a: f32) -> f32 {
        let base = y + self.reach(face).0;
        let color = color.a(a * self.alpha);
        self.ink.text(self.layer, text, self.style(face), (x, base), 0.0, max, color)
    }
}

/// `1:06:44`, or `46:37` under an hour.
fn clock_text(buf: &mut [u8], s: u32) -> &str {
    let (h, m, x) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        on_stack(buf, format_args!("{h}:{m:02}:{x:02}"))
    } else {
        on_stack(buf, format_args!("{m:02}:{x:02}"))
    }
}

/// What to fetch for this kind of a card's art, if anything.
fn source_of(tile: &Tile, kind: ArtKind) -> Option<Source> {
    let first = |all: [&String; 3]| all.into_iter().find(|s| !s.is_empty()).cloned();
    match &tile.what {
        What::App(k) => Some(Source::App(k.clone())),
        What::Program { poster, .. } => match kind {
            ArtKind::Wash => first([&tile.more.art, poster, &tile.more.tall]),
            _ => first([&tile.more.tall, poster, &tile.more.art]),
        }
        .map(Source::Poster),
        What::Input(_) => None,
    }
}

/// A row before it is laid out: its place in the settings, identity, kind, title and cards.
pub(crate) type Draft = (usize, u64, RowKind, String, Vec<Tile>);

impl Launcher {
    pub(crate) fn halo_on(&self) -> bool {
        self.cfg.look.layout == Layout::Halo
    }

    /// Every title in the ring, and every app in the dock. What a plugin says about a title
    /// is fuller than what the system knows, so plugins' go first and a title shown by both
    /// is shown once. With no titles, the apps take their place.
    pub(crate) fn halo_rows(&self) -> Vec<Draft> {
        let shown = || self.cfg.rows.iter().enumerate().filter(|(_, rc)| rc.shown);
        let gather = |wanted: &dyn Fn(RowKind) -> bool, same: &dyn Fn(&Tile) -> u64| {
            let (mut seen, mut tiles, mut cfg) = (HashSet::new(), Vec::new(), None);
            for (i, rc) in shown().filter(|(_, rc)| wanted(rc.kind)) {
                let new = self.tiles_for(rc).into_iter().filter(|t| seen.insert(same(t)));
                tiles.extend(new);
                if !tiles.is_empty() {
                    cfg = cfg.or(Some(i));
                }
            }
            (cfg.unwrap_or(0), tiles)
        };
        let name = |t: &Tile| hash(&[&t.label.to_lowercase()]);
        let (cfg, mut titles) = gather(&|k| k == RowKind::Plugin, &name);
        let (cont, more) = gather(&|k| k == RowKind::Continue, &name);
        let known: HashSet<u64> = titles.iter().map(name).collect();
        let cfg = if titles.is_empty() { cont } else { cfg };
        titles.extend(more.into_iter().filter(|t| !known.contains(&name(t))));
        let (apps_cfg, apps) = gather(&|k| !matches!(k, RowKind::Plugin | RowKind::Continue), &|t| t.id);
        let ring = hash(&["row", "halo", "ring"]);
        let dock = hash(&["row", "halo", "dock"]);
        let title = |key| self.s.get(key).to_string();
        let mut out = Vec::new();
        if !titles.is_empty() {
            out.push((cfg, ring, RowKind::Continue, title("row.continue"), titles));
            if !apps.is_empty() {
                out.push((apps_cfg, dock, RowKind::Apps, title("row.apps"), apps));
            }
        } else if !apps.is_empty() {
            out.push((apps_cfg, dock, RowKind::Apps, title("row.apps"), apps));
        }
        out
    }

    /// Left edge of the 1920-wide canvas, on a screen that is wider than it is.
    fn halo_x(&self) -> f32 {
        ((self.m.w - 1920.0 * self.m.k) * 0.5).max(0.0)
    }

    fn halo_dock(&self, apps: usize) -> Rect {
        let m = &self.m;
        let n = apps.min(DOCK) as f32;
        let w = m.px(36.0 + n * CAPSULE.0 + (n - 1.0) * (PITCH - CAPSULE.0));
        Rect::new(((m.w - w) * 0.5).round(), m.h - m.px(186.0), w, m.px(128.0))
    }

    /// Where the focused poster or app comes to rest.
    pub(crate) fn halo_focus(&self) -> Option<Rect> {
        let m = &self.m;
        let At::Row(r) = self.at else { return None };
        let row = self.rows.get(r)?;
        if r == 0 {
            let p = Rect::new(self.halo_x() + m.px(POSTER.x), m.px(POSTER.y), m.px(POSTER.w), m.px(POSTER.h));
            return Some(p.scale(FRONT));
        }
        let dock = self.halo_dock(row.tiles.len());
        let i = row.focus as f32 - self.halo.window.target();
        let r = Rect::new(
            dock.x + m.px(18.0 + i * PITCH),
            dock.y + m.px(18.0 - 16.0),
            m.px(CAPSULE.0),
            m.px(CAPSULE.1),
        );
        Some(r.scale(FRONT))
    }

    /// Sets everything off towards the new focus. `snap` skips the travel.
    pub(crate) fn aim_halo(&mut self, now: Time, snap: bool) {
        let still = self.cfg.look.motion == Motion::Reduced;
        let grey = !self.online;
        let h = &mut self.halo;
        let go = |g: &mut Glide, to: f32, time: f32, snap: bool| {
            if snap || still { g.jump(to) } else { g.go(now, to, time) }
        };
        let on_dock = self.at == At::Row(1);
        let lift = if on_dock { 1.0 } else { 0.0 };
        let light = if on_dock { 0.45 } else { 1.0 };
        go(&mut h.enter, if self.rows.is_empty() { 0.0 } else { 1.0 }, 0.5, false);
        go(&mut h.dim, light, 0.6, false);
        go(&mut h.dock, lift, 0.5, false);
        go(&mut h.gear, if matches!(self.at, At::Bar(_)) { 1.0 } else { 0.0 }, 0.35, false);
        let mut lit = None;
        if let Some(dock) = self.rows.get(1) {
            let last = dock.tiles.len().saturating_sub(DOCK);
            let first =
                (h.window.target() as usize).min(dock.focus).max((dock.focus + 1).saturating_sub(DOCK));
            go(&mut h.window, first.min(last) as f32, 0.45, snap);
            lit = on_dock.then(|| dock.tiles[dock.focus].id);
        }
        if let Some(id) = lit.filter(|id| h.lit.iter().all(|l| l.0 != *id)) {
            h.lit.push((id, Glide::new(0.0)));
        }
        for (id, g) in &mut h.lit {
            go(g, if Some(*id) == lit { 1.0 } else { 0.0 }, 0.45, false);
        }
        let front = self.rows.first().and_then(|r| r.tiles.get(r.focus).map(|t| (r.focus, t)));
        if let Some((focus, tile)) = front {
            go(&mut h.ring, focus as f32, 0.65, snap);
            let watched = tile.progress.unwrap_or(0.0);
            if h.shown.replace(tile.id) != Some(tile.id) && !still {
                // The new details at once, sliding in: quick presses never leave them blank.
                let from = h.info.value(now).min(light * 0.3);
                h.info = Glide::new(from);
                h.info.go(now, light, 0.38);
                h.slide = Glide::new(14.0);
                h.slide.go(now, 0.0, 0.38);
            }
            go(&mut h.info, light, 0.45, false);
            go(&mut h.gauge, watched, 1.0, false);
        }
        go(&mut h.grey, if grey { 1.0 } else { 0.0 }, 0.9, false);
        self.light_halo(now);
        self.dirty = true;
    }

    /// Whether the ring holds titles, rather than apps for want of any.
    fn halo_titles(&self) -> bool {
        self.rows.first().is_some_and(|r| r.kind == RowKind::Continue)
    }

    /// Turns the room's light to the title in front, once its artwork is here.
    fn light_halo(&mut self, now: Time) {
        let grey = !self.online && self.halo_titles();
        let Some(tile) = self.rows.first().and_then(|r| r.tiles.get(r.focus)) else { return };
        let key = ArtKind::Wash.key(tile.id);
        let still = self.cfg.look.motion == Motion::Reduced;
        let h = &mut self.halo;
        let found = h.washes.get(&key);
        let bare = found.is_none() && source_of(tile, ArtKind::Wash).is_none();
        if found.is_none() && !bare {
            return;
        }
        let tint = if grey { OFFLINE } else { found.map_or(HUD, |w| w.1) };
        let start = |g: &mut Glide, time: f32| {
            g.jump(0.0);
            if still { g.jump(1.0) } else { g.go(now, 1.0, time) }
        };
        if h.tint[1] != tint {
            h.tint[0] = h.tint[0].mix(h.tint[1], h.shift.value(now));
            h.tint[1] = tint;
            start(&mut h.shift, 1.4);
            h.stale = true;
        }
        if let Some((wash, _)) = found.filter(|_| h.hung != Some(key)) {
            let t = h.wash_in.value(now);
            let [from, to] = &mut h.wash;
            for ((from, to), new) in from.iter_mut().zip(to.iter_mut()).zip(wash) {
                *from = between(*from, *to, t);
                *to = new.map(|c| c as f32 / 255.0);
            }
            h.hung = Some(key);
            start(&mut h.wash_in, 1.2);
            h.stale = true;
        }
        self.dirty = true;
    }

    /// Takes blurred artwork that has arrived. Returns whether that is what it was.
    pub(crate) fn take_wash(&mut self, now: Time, key: u64, art: &Art) -> bool {
        let (w, h) = (MESH_COLS as u32 + 1, MESH_ROWS as u32 + 1);
        if (art.w, art.h) != (w + 2 * RIM, h + 2 * RIM) {
            return false;
        }
        let at = |i: u32| (((i / w + RIM) * art.w + i % w + RIM) * 4) as usize;
        let points = (0..w * h).map(|i| [0, 1, 2].map(|c| art.rgba[at(i) + c])).collect();
        self.halo.washes.insert(key, (points, art.tint));
        self.asked.insert(key);
        if self.halo_on() {
            self.light_halo(now);
        }
        true
    }

    /// Opens something the way Halo does: its picture first, then the app.
    pub(crate) fn depart(&mut self, now: Time, tile: Tile, effect: Effect) {
        let kind = if matches!(tile.what, What::App(_)) { ArtKind::Icon } else { ArtKind::Poster };
        self.want(&tile, kind);
        self.halo.leaving = Some(Leaving { tile, effect: Some(effect), start: now, open: now + LAUNCH });
        self.dirty = true;
    }

    pub(crate) fn tick_halo(&mut self, now: Time) {
        let toast = self.toast.as_ref().map(|t| t.0.as_str());
        let h = &mut self.halo;
        let still = self.cfg.look.motion == Motion::Reduced;
        if let Some(text) = toast.filter(|t| *t != h.said) {
            h.said.clear();
            h.said.push_str(text);
        }
        let up = if toast.is_some() { 1.0 } else { 0.0 };
        if still {
            h.toast.jump(up);
        } else {
            h.toast.go(now, up, 0.45);
        }
        h.stale |= h.shift.moving() || h.wash_in.moving() || h.grey.moving();
        for g in h.glides() {
            g.tick(now);
        }
        h.lit.retain(|l| l.1.moving() || l.1.target() > 0.0);
        let mut opened = None;
        if let Some(l) = &mut h.leaving {
            if now >= l.open {
                opened = l.effect.take();
            }
            if now >= l.open + LINGER {
                h.leaving = None;
            }
        }
        if let Some(e) = opened {
            self.emit(e);
        }
    }

    /// Asks for a card's art, unless that has been done.
    fn want(&mut self, tile: &Tile, kind: ArtKind) {
        let key = kind.key(tile.id);
        if self.asked.contains(&key) || self.art.contains_key(&key) {
            return;
        }
        self.asked.insert(key);
        if let Some(source) = source_of(tile, kind) {
            self.emit(Effect::NeedArt { tile: key, stamp: tile.stamp, source, kind });
        }
    }

    /// Asks for the art of what is on screen, and one step beyond it.
    fn fetch_halo(&mut self) {
        let frames = self.frames;
        let window = self.halo.window.target() as usize;
        for r in 0..self.rows.len() {
            let row = &self.rows[r];
            let (from, to) = match r {
                0 => (row.focus.saturating_sub(SIDES + 1), row.focus + SIDES + 2),
                _ => (window.saturating_sub(1), window + DOCK + 1),
            };
            let kinds: &[ArtKind] =
                if r == 0 { &[ArtKind::Poster, ArtKind::Wash] } else { &[ArtKind::Badge] };
            for i in from..to.min(row.tiles.len()) {
                for &kind in kinds {
                    let key = kind.key(self.rows[r].tiles[i].id);
                    if let Some(t) = self.art.get_mut(&key) {
                        t.seen = t.seen.max(frames.saturating_sub(1));
                    } else if !self.asked.contains(&key) {
                        let tile = self.rows[r].tiles[i].clone();
                        self.want(&tile, kind);
                    }
                }
            }
        }
    }

    pub(crate) fn paint_halo(&mut self, now: Time) {
        self.fetch_halo();
        let m = self.m;
        let ox = self.halo_x();
        let titles = self.halo_titles();
        let grey = !self.online && titles;
        let dock_at = self.rows.get(1).map(|r| self.halo_dock(r.tiles.len()));
        let moving = matches!(self.overlays.last(), Some(Overlay::Moving { .. }));
        let frames = self.frames;
        if self.wraps.len() > 64 {
            self.wraps.clear();
        }
        let Self {
            rows,
            p,
            texts,
            effects,
            art,
            halo: h,
            at,
            wraps,
            s,
            halo_clock: clock,
            halo_date,
            cfg,
            ..
        } = self;
        let mut ink = Ink { p, texts, effects };
        let ink = &mut ink;
        let accent_of = |tile: &Tile| match grey {
            true => OFFLINE,
            false => h.washes.get(&ArtKind::Wash.key(tile.id)).map_or(HUD, |w| w.1),
        };

        if let Some(row) = rows.first() {
            let dim = h.dim.value(now);
            let enter = h.enter.value(now);
            let ring = h.ring.value(now);
            // Back to front, by where they are going: Halo changes their order at once.
            let first = (ring - SIDES as f32 - 1.0).ceil().max(0.0) as usize;
            let mut order = [0usize; 2 * SIDES + 3];
            let mut n = 0;
            for i in first..row.tiles.len().min(first + order.len()) {
                order[n] = i;
                n += 1;
            }
            order[..n].sort_unstable_by_key(|&i| std::cmp::Reverse(i.abs_diff(row.focus)));
            for &i in &order[..n] {
                let rel = i as f32 - ring;
                let near = rel.floor();
                let place = between(pose(near as i32), pose(near as i32 + 1), rel - near);
                let [x, scale, angle, alpha] = between([0.0, 1.0, 0.0, 0.0], place, enter);
                if alpha <= 0.0 {
                    continue;
                }
                let bright = |d: f32| if d == 0.0 { 1.0 } else { (0.75 - 0.1 * d.abs()).max(0.3) };
                let shade = bright(near) + (bright(near + 1.0) - bright(near)) * (rel - near);
                let rect = Rect::new(ox + POSTER.x * m.k, POSTER.y * m.k, POSTER.w * m.k, POSTER.h * m.k);
                let turn = Turn {
                    about: (rect.cx(), rect.cy()),
                    by: (x * m.k, 0.0),
                    scale,
                    angle,
                    // Android's camera, 6800 pixels off by its own reckoning, on a TV.
                    eye: 1530.0 * m.k,
                };
                let tile = &row.tiles[i];
                let front = i == row.focus;
                let poster = Poster {
                    tile,
                    rect,
                    accent: accent_of(tile),
                    alpha,
                    shade: shade * dim,
                    front,
                    lit: front && *at == At::Row(0),
                    grey,
                    locked: tile.app_key().is_some_and(|k| cfg.locked.contains(k)),
                };
                ink.p.turn = Some(turn);
                poster.paint(ink, &m, s, art.get_mut(&ArtKind::Poster.key(tile.id)), (now, frames));
                ink.p.turn = None;
            }
            if let Some(tile) = row.tiles.get(row.focus) {
                let alpha = h.info.value(now) * enter;
                let mut d = Desk { ink, m: &m, layer: Layer::Base, alpha };
                let x = ox + m.px(1140.0) + h.slide.value(now) * m.k;
                let count = (row.focus + 1, row.tiles.len());
                details(
                    &mut d,
                    wraps,
                    s,
                    tile,
                    x,
                    count,
                    accent_of(tile),
                    h.gauge.value(now),
                    (titles, grey),
                );
            }
        }

        if let (Some(row), Some(rect)) = (rows.get(1), dock_at) {
            let lift = -m.px(10.0) * h.dock.value(now);
            let rect = Rect { y: rect.y + lift, ..rect };
            ink.p.faded(Layer::Base, rect, m.px(40.0) as u16, 0.025 / 0.07, MIST.a(0.07));
            ink.p.ring(Layer::Base, rect, m.px(40.0) as u16, m.k.max(1.0), MIST.a(0.1));
            let window = h.window.value(now);
            let first = (window - 1.0).ceil().max(0.0) as usize;
            for (i, tile) in row.tiles.iter().enumerate().skip(first).take(DOCK + 2) {
                let slot = i as f32 - window;
                // Half gone by the time it reaches the dock's edge.
                let beyond = (-slot).max(slot - (DOCK - 1) as f32).max(0.0);
                let alpha = 1.0 - 2.5 * beyond;
                if alpha <= 0.0 {
                    continue;
                }
                let lift = h.lit.iter().find(|l| l.0 == tile.id).map_or(0.0, |l| l.1.value(now));
                let r = Rect::new(
                    rect.x + m.px(18.0) + slot * PITCH * m.k,
                    rect.y + m.px(18.0),
                    m.px(CAPSULE.0),
                    m.px(CAPSULE.1),
                );
                let texture = art.get_mut(&ArtKind::Badge.key(tile.id));
                if let Some(t) = texture {
                    t.seen = frames;
                }
                let texture = art.get(&ArtKind::Badge.key(tile.id));
                let focused = *at == At::Row(1) && i == row.focus;
                let locked = tile.app_key().is_some_and(|k| cfg.locked.contains(k));
                capsule(ink, &m, tile, r, (lift, alpha, focused, locked), texture, now);
            }
        }

        // The gear and the clock, top right.
        let mut d = Desk { ink, m: &m, layer: Layer::Base, alpha: 1.0 };
        let right = m.w - ox - m.px(80.0);
        let top = m.px(46.0);
        let small = (Weight::Mono, 12.0, 0.28);
        let date_w = d.ink.width(halo_date, d.style(small), m.w);
        let column = m.px(172.0).max(date_w);
        let time = Style { tabular: true, ..d.style((Weight::Light, 44.0, 0.02)) };
        let base = top + d.reach((Weight::Light, 44.0, 0.02)).0;
        // Halo's clock has no room for "pm", and says it with a 24-hour clock instead.
        let digits = clock.trim_start_matches(|c: char| !c.is_ascii_digit());
        let digits =
            digits.split(|c: char| c.is_whitespace() || c.is_alphabetic()).next().unwrap_or_default();
        d.ink.text(Layer::Base, digits, time, (right, base), 1.0, m.w, TEXT.a(1.0));
        let under = top + m.px(58.0) + m.px(6.0);
        d.text(halo_date, small, (right - date_w, under), m.w, MIST, FAINT);
        let cy = top + (m.px(64.0) + d.height(small)) * 0.5;
        gear(
            ink,
            &m,
            (right - column - m.px(28.0) - m.px(23.0), cy.round()),
            h.gear.value(now),
            matches!(at, At::Bar(_)),
        );
        if moving {
            pill(ink, &m, s.get("move.hint"), 1.0);
        }
    }

    pub(crate) fn paint_halo_over(&mut self, now: Time) {
        let m = self.m;
        let frames = self.frames;
        let grey = !self.online;
        let clean = matches!(self.overlays.last(), Some(Overlay::Pattern(_)));
        let Self { p, texts, effects, art, halo: h, s, .. } = self;
        let mut ink = Ink { p, texts, effects };
        let up = h.toast.value(now);
        if up > 0.0 && !clean {
            pill(&mut ink, &m, &h.said, up);
        }
        let Some(l) = &h.leaving else { return };
        let accent = match grey {
            true => OFFLINE,
            false => h
                .washes
                .get(&ArtKind::Wash.key(l.tile.id))
                .map(|w| w.1)
                .unwrap_or_else(|| art.get(&ArtKind::Badge.key(l.tile.id)).map_or(HUD, |t| t.tint)),
        };
        let t = (now - l.start) as f32;
        let alpha = ease(t / 0.3);
        const L: Layer = Layer::Panel;
        ink.p.rect(L, m.screen(), VOID.a(0.9 * alpha));
        let mut d = Desk { ink: &mut ink, m: &m, layer: L, alpha };
        let (kick, name) = ((Weight::Mono, 14.0, 0.4), (Weight::Semi, 52.0, 0.0));
        let whole = m.px(340.0) + m.px(30.0) + d.height(kick) + m.px(12.0) + d.height(name);
        let y = ((m.h - whole) * 0.5).round();
        let (cx, cy) = ((m.w * 0.5).round(), y + m.px(170.0));
        for i in 0..3 {
            let e = ease((t / 2.0 + i as f32 / 3.0).fract());
            let r = 170.0 * m.k * (0.55 + 0.95 * e);
            d.ink.p.circle(L, (cx, cy), r, (1.5 * m.k).max(1.0), accent.a(0.6 * (1.0 - e) * alpha));
        }
        let grow = 0.9 + 0.1 * ease(t / 0.6);
        d.ink.p.turn = Some(Turn { about: (cx, cy), by: (0.0, 0.0), scale: grow, angle: 0.0, eye: 1.0 });
        if matches!(l.tile.what, What::App(_)) {
            let half = m.px(90.0);
            let r = Rect::new(cx - half, cy - half, 2.0 * half, 2.0 * half);
            d.ink.p.round(L, r, m.px(50.0) as u16, accent.a(0.16 * alpha));
            d.ink.p.ring(L, r, m.px(50.0) as u16, m.k.max(1.0), accent.a(0.5 * alpha));
            if let Some(t) = art.get_mut(&ArtKind::Icon.key(l.tile.id)) {
                t.seen = frames;
                let seen = ((now - t.born) / FADE_IN).clamp(0.0, 1.0) as f32;
                let r = r.grow(-m.px(38.0)).grow(RIM as f32);
                d.ink.p.image(L, r, t.tex, alpha * seen);
            }
        } else if let Some(t) = art.get_mut(&ArtKind::Poster.key(l.tile.id)) {
            t.seen = frames;
            let r = Rect::new(cx - m.px(100.0), cy - m.px(150.0), m.px(200.0), m.px(300.0));
            d.ink.p.image(L, r.grow(RIM as f32 * 200.0 / 360.0), t.tex, alpha);
        }
        d.ink.p.turn = None;
        let mut centred = |text: &str, face: Face, y: f32, color: Rgb| {
            let max = m.w * 0.8;
            let w = d.ink.width(text, d.style(face), max);
            d.text(text, face, ((cx - w * 0.5).round(), y), max, color, 1.0);
        };
        let below = y + m.px(370.0);
        let (mut buf, mut time) = ([0u8; 120], [0u8; 24]);
        let kicker = match l.tile.more.at {
            0 => s.get("halo.launching"),
            at => {
                let time = clock_text(&mut time, at);
                on_stack(&mut buf, format_args!("{}  ·  {time}", s.get("halo.resuming")))
            }
        };
        centred(kicker, kick, below, accent);
        centred(&l.tile.label, name, below + m.px(12.0) + (m.px(18.0)), TEXT);
    }

    /// Lights the room. Returns false when the user has put up a picture instead.
    pub(crate) fn light_room(&mut self, now: Time) -> bool {
        match (self.cfg.look.wall, self.wall) {
            (Wall::Picture, Some(_)) => return false,
            (Wall::Solid, _) => {
                self.frame.backdrop = Backdrop::Solid([VOID.0, VOID.1, VOID.2]);
                return true;
            }
            _ => {}
        }
        let (m, h) = (&self.m, &mut self.halo);
        if !matches!(self.frame.backdrop, Backdrop::Light(_)) {
            self.frame.backdrop = Backdrop::Light(Box::new([[0; 3]; MESH_POINTS]));
            h.stale = true;
        }
        let Backdrop::Light(mesh) = &mut self.frame.backdrop else { return true };
        if !std::mem::take(&mut h.stale) {
            return true;
        }
        let tint = h.tint[0].mix(h.tint[1], h.shift.value(now));
        let tint = [tint.0, tint.1, tint.2].map(|c| c as f32 / 255.0);
        let grey = h.grey.value(now);
        let hang = h.wash_in.value(now);
        let (color, light) = if self.online { (1.3, 0.42) } else { (0.15, 0.32) };
        let fields = [0.5 + (0.12 - 0.5) * grey, 0.32 + (0.12 - 0.32) * grey];
        let void = [VOID.0, VOID.1, VOID.2].map(|c| c as f32 / 255.0);
        let hud = [HUD.0, HUD.1, HUD.2].map(|c| c as f32 / 255.0);
        for (i, out) in mesh.iter_mut().enumerate() {
            let x = (i % (MESH_COLS + 1)) as f32 / MESH_COLS as f32 * m.w / m.k;
            let y = (i / (MESH_COLS + 1)) as f32 / MESH_ROWS as f32 * m.h / m.k;
            let c = between(h.wash[0][i], h.wash[1][i], hang);
            let luma = c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2];
            let mut c = c.map(|v| ((luma + (v - luma) * color) * light).clamp(0.0, 1.0));
            // Two soft lights in the title's colour.
            let a = (1.0 - (x - 400.0).hypot(y - 140.0) / 620.0).max(0.0) * 0.9 * fields[0];
            c = between(c, tint, a);
            let d = (x - 1640.0).hypot(y - 1100.0) / 620.0;
            let (own, sky) = match d {
                _ if d < 0.5 => (0.8 * (1.0 - 2.0 * d), 0.2 * 2.0 * d),
                _ => (0.0, 0.2 * (2.0 - 2.0 * d).max(0.0)),
            };
            for k in 0..3 {
                c[k] = c[k] * (1.0 - (own + sky) * fields[1]) + (tint[k] * own + hud[k] * sky) * fields[1];
            }
            // Darker towards the edges, so that writing can be read over any artwork.
            let far = ((x - 960.0) / 1400.0).hypot((y - 453.6) / 900.0).min(1.0);
            let v = if far < 0.6 { 0.55 * far / 0.6 } else { 0.55 + 0.39 * (far - 0.6) / 0.4 };
            *out = between(c, void, v).map(|v| (v * 65535.0) as u16);
        }
        true
    }
}

struct Poster<'a> {
    tile: &'a Tile,
    rect: Rect,
    accent: Rgb,
    alpha: f32,
    /// 1 at full light.
    shade: f32,
    /// It is the one in front, and it has focus.
    front: bool,
    lit: bool,
    grey: bool,
    locked: bool,
}

/// The light around what is in focus. The margins are wide enough for it to fade out
/// completely: cut short, its edge shows as a box.
pub(crate) const POSTER_GLOW: Shape = Shape::Soft { w: 300, h: 450, margin: 100, r: 18, blur: 70 };
pub(crate) const ICON_GLOW: Shape = Shape::Soft { w: 64, h: 64, margin: 52, r: 20, blur: 36 };

impl Poster<'_> {
    fn paint(
        &self,
        ink: &mut Ink,
        m: &Metrics,
        s: &Strings,
        art: Option<&mut Texture>,
        (now, frame): (Time, u64),
    ) {
        const L: Layer = Layer::Base;
        let Poster { tile, rect: r, accent, alpha, grey, .. } = *self;
        let radius = m.px(18.0) as u16;
        if self.lit && !grey {
            ink.p.whole(L, r.grow(100.0 * m.k), POSTER_GLOW, accent.a(150.0 / 255.0 * alpha));
        }
        let app = !matches!(tile.what, What::Program { .. });
        let shown = art.as_ref().map_or(0.0, |t| ((now - t.born) / FADE_IN).clamp(0.0, 1.0) as f32);
        if shown < 1.0 {
            ink.p.round(L, r, radius, Rgb(11, 16, 32).a(alpha));
        }
        if let Some(t) = art {
            t.seen = frame;
            let full = r.grow(RIM as f32 * 300.0 / 360.0);
            match (grey, self.front) {
                (false, true) => ink.p.image(L, full, t.tex, alpha * shown),
                (false, false) => ink.p.toned(L, full, t.tex, alpha * shown, SIDE),
                (true, true) => ink.p.toned(L, full, t.tex, alpha * shown, OFF_FOCUS),
                (true, false) => ink.p.toned(L, full, t.tex, alpha * shown, OFF_SIDE),
            }
        }
        let middle = |ink: &mut Ink, text: &str, (weight, size, track): Face, y: f32, c: Rgb, a: f32| {
            let style = m.style(weight, size).spaced(track);
            ink.text(L, text, style, (r.cx(), r.y + y * m.k), 0.5, r.w - m.px(28.0), c.a(a));
        };
        if app {
            if matches!(tile.what, What::Input(_)) {
                ink.p.icon(L, Icon::Input, r.cx(), r.y + 180.0 * m.k, m.px(110.0), TEXT.a(alpha));
            }
            middle(ink, &tile.label, (Weight::Semi, 34.0, 0.0), 325.0, TEXT, alpha);
            middle(ink, s.get("halo.open"), (Weight::Mono, 13.0, 0.3), 359.0, accent, alpha);
        } else if shown < 1.0 {
            middle(ink, &tile.label, (Weight::Semi, 26.0, 0.0), 234.0, TEXT, alpha * (1.0 - shown));
        }
        if self.locked {
            let (x, y) = (r.right() - 30.0 * m.k, r.y + 30.0 * m.k);
            ink.p.icon(L, Icon::Lock, x, y, m.px(24.0), TEXT.a(alpha));
        }
        if let Some(done) = tile.progress.filter(|p| *p > 0.0) {
            let (thin, end) = (r.bottom() - 6.0 * m.k, r.x + r.w * done);
            ink.p.foot(L, r, radius, thin, r.right() + 9.0, Rgb::BLACK.a(0.55 * alpha));
            if !grey {
                ink.p.foot(L, r, radius, r.bottom() - 12.0 * m.k, end, accent.a(0.35 * alpha));
            }
            let fill = if grey { MIST.a(0.45 * alpha) } else { accent.a(alpha) };
            ink.p.foot(L, r, radius, thin, end, fill);
        }
        if self.shade < 0.999 {
            ink.p.round(L, r, radius, Rgb::BLACK.a((1.0 - self.shade) * alpha));
        }
        if self.lit {
            let color = if grey { MIST.a(0.5 * alpha) } else { Rgb::WHITE.a(0.92 * alpha) };
            ink.p.ring(L, r.grow(3.0 * m.k), radius + m.px(3.0) as u16, 3.0 * m.k, color);
        }
    }
}

/// Beside the poster in front: where it is in the ring, its name, which episode, what kind of
/// thing it is, what it is about, and how much is left.
#[allow(clippy::too_many_arguments)]
fn details(
    d: &mut Desk,
    wraps: &mut HashMap<u64, Vec<String>>,
    s: &Strings,
    tile: &Tile,
    x: f32,
    (n, of): (usize, usize),
    accent: Rgb,
    gauge: f32,
    (titles, grey): (bool, bool),
) {
    let m = d.m;
    let width = m.px(700.0);
    let mut y = m.px(230.0);
    let mut buf = [0u8; 120];
    let index = (Weight::Mono, 14.0, 0.3);
    let word = s.get(match (titles, grey) {
        (true, true) => "halo.saved",
        (true, false) => "halo.resume",
        _ => "halo.apps",
    });
    let w = d.text(on_stack(&mut buf, format_args!("{word} {n:02}")), index, (x, y), width, HUD, 1.0);
    d.text(on_stack(&mut buf, format_args!("  /  {of:02}")), index, (x + w, y), width, MIST, FAINT);
    y += d.height(index) + m.px(18.0);

    let long = titles && tile.label.chars().count() > 20;
    let (face, step) =
        if long { ((Weight::Heavy, 58.0, -0.02), 60.0) } else { ((Weight::Heavy, 74.0, -0.02), 76.0) };
    let lines = paragraph(d, wraps, &tile.label, face, (x, y), (width, m.px(step)), 2, (TEXT, 1.0));
    y += (lines - 1.0).max(0.0) * m.px(step) + d.height(face);

    let more = &tile.more;
    // Without anything better, the line a card would have under it.
    let episode = match more.tags.is_empty() && more.code.is_empty() && more.episode.is_empty() {
        true => &tile.detail,
        false => &more.episode,
    };
    if titles && (!more.code.is_empty() || !episode.is_empty()) {
        y += m.px(14.0);
        let (code, name) = ((Weight::MonoMid, 18.0, 0.1), (Weight::Light, 30.0, 0.0));
        let mut at = x;
        if !more.code.is_empty() {
            let drop = d.reach(name).0 - d.reach(code).0;
            at += d.text(&more.code, code, (x, y + drop), width, accent, 1.0) + m.px(14.0);
        }
        d.text(episode, name, (at, y), x + width - at, TEXT, 0.85);
        y += d.height(name);
    }

    if titles && !more.tags.is_empty() {
        y += m.px(24.0);
        let face = (Weight::Mono, 14.0, 0.12);
        let h = d.height(face) + m.px(14.0);
        let mut at = x;
        for tag in &more.tags {
            let w = d.ink.width(tag, d.style(face), width) + m.px(28.0);
            if at + w > x + width {
                break;
            }
            let r = Rect::new(at, y, w.round(), h);
            d.ink.p.round(d.layer, r, m.px(8.0) as u16, MIST.a(0.05 * d.alpha));
            d.ink.p.ring(d.layer, r, m.px(8.0) as u16, m.k.max(1.0), MIST.a(0.12 * d.alpha));
            d.text(tag, face, (at + m.px(14.0), y + m.px(7.0)), width, MIST, DIM);
            at += w.round() + m.px(10.0);
        }
        y += h;
    }

    let about = match (titles, grey) {
        // Plugins often put an episode's name before its summary, for places without a line
        // of its own for it. Here it has one.
        (true, _) => {
            let s = tile.summary.as_str();
            let rest = s.strip_prefix(more.episode.as_str()).filter(|_| !more.episode.is_empty());
            rest.map_or(s, |r| r.strip_prefix(':').map_or(s, str::trim_start))
        }
        _ => s.get("halo.nothing"),
    };
    if !about.is_empty() {
        y += m.px(22.0);
        let face = (Weight::Light, 19.0, 0.0);
        let lines = paragraph(d, wraps, about, face, (x, y), (width, m.px(30.0)), 3, (MIST, DIM));
        y += (lines - 1.0).max(0.0) * m.px(30.0) + d.height(face);
    }

    if !titles || (tile.progress.is_none() && more.length == 0) {
        return;
    }
    y += m.px(30.0);
    let (l, a) = (d.layer, d.alpha);
    let (cx, cy) = (x + m.px(56.0), y + m.px(56.0));
    let r = m.px(48.0);
    d.ink.p.arc(l, (cx, cy), r, m.px(6.0), 1.0, MIST.a(0.1 * a));
    let sweep = gauge.max(0.005);
    d.ink.p.arc(l, (cx, cy), r, m.px(14.0), sweep, accent.a(0.18 * a));
    d.ink.p.arc(l, (cx, cy), r, m.px(6.0), sweep, accent.a(a));
    let face = d.style((Weight::MonoMid, 22.0, 0.0));
    let (up, down) = d.ink.p.fonts.reach(face);
    let text = on_stack(&mut buf, format_args!("{:.0}%", gauge * 100.0));
    d.ink.text(l, text, face, (cx, cy + (up - down) * 0.5), 0.5, width, TEXT.a(a));

    let left = x + m.px(142.0);
    let room = width - m.px(142.0);
    let (label, big, small) =
        ((Weight::Mono, 12.0, 0.3), (Weight::Mono, 26.0, 0.04), (Weight::Mono, 16.0, 0.04));
    let bar = m.px(14.0);
    if more.length > 0 {
        let tall = d.height(label) + m.px(6.0) + d.height(big) + m.px(11.0) + bar;
        y += ((m.px(112.0) - tall) * 0.5).round();
        d.text(s.get("halo.remaining"), label, (left, y), room, MIST, FAINT);
        y += d.height(label) + m.px(6.0);
        let rest = clock_text(&mut buf, more.length.saturating_sub(more.at));
        let w = d.text(rest, big, (left, y), room, TEXT, 1.0);
        let mut time = [0u8; 24];
        let whole = clock_text(&mut time, more.length);
        let drop = d.reach(big).0 - d.reach(small).0;
        let whole = on_stack(&mut buf, format_args!("  /  {whole}"));
        d.text(whole, small, (left + w, y + drop), room, MIST, FAINT);
        y += d.height(big) + m.px(11.0);
    } else {
        y += ((m.px(112.0) - bar) * 0.5).round();
    }
    let gap = 4.0 * m.k;
    let w = (room - 39.0 * gap) / 40.0;
    let on = (tile.progress.unwrap_or(0.0) * 40.0).round() as usize;
    if on > 0 {
        let halo = Rect::new(left, y, (on - 1) as f32 * (w + gap) + w + 2.0 * m.k, bar);
        d.ink.p.round(l, halo, m.px(4.0) as u16, accent.a(0.22 * a));
    }
    for i in 0..40 {
        let r = Rect::new(left + i as f32 * (w + gap), y + m.px(3.0), w, bar - m.px(6.0));
        let color = if i < on { accent.a(a) } else { MIST.a(0.09 * a) };
        d.ink.p.pill(l, r, 2.0 * m.k, color);
    }
}

/// Up to `most` lines of text, the last cut short if there is more. Returns how many.
#[allow(clippy::too_many_arguments)]
fn paragraph(
    d: &mut Desk,
    wraps: &mut HashMap<u64, Vec<String>>,
    text: &str,
    face: Face,
    (x, y): (f32, f32),
    (width, step): (f32, f32),
    most: usize,
    (color, a): (Rgb, f32),
) -> f32 {
    let style = d.style(face);
    let lines = wrapped(d.ink, wraps, text, style, width);
    let n = lines.len().min(most);
    for (i, line) in lines.iter().take(n).enumerate() {
        let mut buf = [0u8; 400];
        let line = if i + 1 == most && lines.len() > most {
            on_stack(&mut buf, format_args!("{}…", line.trim_end_matches(['.', ',', ' '])))
        } else {
            line.as_str()
        };
        d.text(line, face, (x, y + i as f32 * step), width, color, a);
    }
    n as f32
}

/// One app in the dock. In focus it is lifted and brighter, and its icon glows.
fn capsule(
    ink: &mut Ink,
    m: &Metrics,
    tile: &Tile,
    r: Rect,
    (lift, alpha, focused, locked): (f32, f32, bool, bool),
    icon: Option<&Texture>,
    now: Time,
) {
    const L: Layer = Layer::Base;
    let scale = 1.0 + (FRONT - 1.0) * lift;
    let turn = Turn { about: (r.cx(), r.cy()), by: (0.0, -6.0 * m.k * lift), scale, angle: 0.0, eye: 1.0 };
    ink.p.turn = (lift > 0.0).then_some(turn);
    let fill = VOID.mix(Rgb(10, 14, 26), lift).a((0.55 + 0.27 * lift) * alpha);
    ink.p.round(L, r, m.px(26.0) as u16, fill);
    let well = Rect::new(r.x + m.px(14.0), r.y + (r.h - m.px(64.0)) * 0.5, m.px(64.0), m.px(64.0));
    let accent = icon.map_or(HUD, |t| t.tint);
    if lift > 0.0 {
        ink.p.whole(L, well.grow(52.0 * m.k), ICON_GLOW, accent.a(115.0 / 255.0 * lift * alpha));
    }
    let radius = m.px(20.0) as u16;
    ink.p.round(L, well, radius, MIST.mix(accent, lift).a((0.06 + 0.12 * lift) * alpha));
    let ink_color = MIST.mix(TEXT, lift).a((DIM + (1.0 - DIM) * lift) * alpha);
    if matches!(tile.what, What::Input(_)) {
        ink.p.icon(L, Icon::Input, well.cx(), well.cy(), m.px(34.0), ink_color);
    } else if let Some(t) = icon {
        let half = 22.0 * m.k * (1.0 + 0.12 * lift);
        let rim = RIM as f32 * half * 2.0 / m.px(49.28);
        let seen = ((now - t.born) / FADE_IN).clamp(0.0, 1.0) as f32;
        let at = Rect::new(well.cx() - half, well.cy() - half, 2.0 * half, 2.0 * half);
        ink.p.image(L, at.grow(rim), t.tex, alpha * seen);
    }
    if locked {
        ink.p.icon(L, Icon::Lock, well.right() - m.px(4.0), well.y + m.px(6.0), m.px(18.0), TEXT.a(alpha));
    }
    // Letters are made at the size they come to rest at, so that they are sharp there.
    let rest = if focused { FRONT } else { 1.0 };
    let style = m.style(Weight::Semi, 20.0 * rest).spaced(0.02);
    let (up, down) = ink.p.fonts.reach(style);
    if let Some(t) = &mut ink.p.turn {
        t.scale = scale / rest;
        // The name keeps its place in the capsule whichever size its letters are.
        let from = (well.right() + m.px(18.0) - r.cx()) * (scale - t.scale);
        t.by.0 = from;
    }
    let at = (well.right() + m.px(18.0), r.cy() + (up - down) * 0.5);
    ink.text(L, &tile.label, style, at, 0.0, m.px(136.0) * rest, ink_color);
    ink.p.turn = None;
}

/// The button to Tvio's settings.
fn gear(ink: &mut Ink, m: &Metrics, (cx, cy): (f32, f32), grown: f32, focused: bool) {
    const L: Layer = Layer::Base;
    let scale = 1.0 + 0.12 * grown;
    ink.p.turn =
        (grown > 0.0).then_some(Turn { about: (cx, cy), by: (0.0, 0.0), scale, angle: 0.0, eye: 1.0 });
    let r = m.px(21.0);
    let disc = Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r);
    ink.p.round(L, disc, r as u16, HUD.a(if focused { 0.16 } else { 0.06 }));
    if focused {
        ink.p.arc(L, (cx, cy), r, 8.0 * m.k, 1.0, HUD.a(0.2));
        ink.p.arc(L, (cx, cy), r, 2.5 * m.k, 1.0, TEXT.a(1.0));
    } else {
        ink.p.arc(L, (cx, cy), r, m.k.max(1.0), 1.0, HUD.a(0.16));
    }
    let half = m.px(46.0) * 0.5;
    let at = Rect::new(cx - half, cy - half, 2.0 * half, 2.0 * half);
    let color = if focused { TEXT.a(1.0) } else { MIST.a(DIM) };
    ink.p.whole(L, at, Shape::Cog { px: (2.0 * half) as u16 }, color);
    ink.p.turn = None;
}

/// A message at the top of the screen, `up` of the way into place.
fn pill(ink: &mut Ink, m: &Metrics, text: &str, up: f32) {
    const L: Layer = Layer::Panel;
    let face = (Weight::Book, 18.0, 0.0);
    let mut d = Desk { ink, m, layer: L, alpha: up };
    let text_w = d.ink.width(text, d.style(face), m.w * 0.8).ceil();
    let (dot, h) = (m.px(9.0), d.height(face) + m.px(28.0));
    let w = m.px(26.0) * 2.0 + dot + m.px(14.0) + text_w;
    let r = Rect::new(((m.w - w) * 0.5).round(), m.px(60.0) - (1.0 - up) * m.px(10.0), w, h);
    let radius = m.px(30.0).min((h * 0.5).floor()) as u16;
    d.ink.p.round(L, r, radius, Rgb(22, 17, 8).a(0.92 * up));
    d.ink.p.ring(L, r, radius, m.k.max(1.0), AMBER.a(0.45 * up));
    let mark = Rect::new(r.x + m.px(26.0), (r.cy() - dot * 0.5).round(), dot, dot);
    d.ink.p.round(L, mark, (dot * 0.5) as u16, AMBER.a(up));
    d.text(text, face, (mark.right() + m.px(14.0), r.y + m.px(14.0)), m.w * 0.8, TEXT, 1.0);
}
