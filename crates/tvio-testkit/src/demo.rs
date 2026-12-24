//! A made-up catalogue, so tests, screenshots and demos never depend on what is installed
//! and never use anyone's trademarks. All artwork is generated.

use crate::picture::Picture;
use tvio_core::art::{self, Art, ArtKind, Pixels};
use tvio_core::color::Rgb;
use tvio_core::config::{Config, RowKind, Shape};
use tvio_core::metrics::Metrics;
use tvio_core::model::{App, AppKind, Input, More, Plugin, PluginRow, Program, hash};
use tvio_core::text::{Fonts, Style, Weight};
use tvio_core::{HostInfo, Launcher, WatchAccess};

const TV: &[(&str, Rgb)] = &[
    ("Lantern", Rgb(230, 120, 40)),
    ("Orbital", Rgb(50, 70, 190)),
    ("Tidepool", Rgb(20, 150, 160)),
    ("Matinee", Rgb(170, 30, 50)),
    ("Halfback", Rgb(40, 130, 60)),
    ("Nightjar", Rgb(70, 50, 110)),
    ("Sprout", Rgb(150, 190, 40)),
    ("Static FM", Rgb(220, 70, 120)),
    ("Cartridge", Rgb(200, 60, 40)),
    ("Meridian News", Rgb(25, 60, 110)),
    ("Fieldnotes", Rgb(120, 100, 60)),
    ("Paper Kite", Rgb(90, 170, 230)),
    ("Longshore", Rgb(20, 80, 100)),
    ("Overtone", Rgb(140, 60, 170)),
    ("Cabin", Rgb(110, 60, 35)),
    ("Quarry", Rgb(100, 105, 115)),
    ("Rooftop", Rgb(210, 150, 50)),
    ("Saltbox", Rgb(60, 110, 140)),
    ("Tandem", Rgb(30, 160, 110)),
    ("Velvet Hour", Rgb(130, 20, 70)),
    ("Weathervane", Rgb(70, 140, 200)),
    ("Zenith", Rgb(240, 200, 60)),
];

const PHONE: &[(&str, Rgb)] =
    &[("Ledger", Rgb(50, 120, 90)), ("Pocket Atlas", Rgb(200, 90, 60)), ("Scribble", Rgb(80, 90, 200))];

pub fn apps() -> Vec<App> {
    let make = |list: &[(&str, Rgb)], kind| -> Vec<App> {
        list.iter()
            .map(|(name, _)| App {
                key: format!("demo.{}/.Main", name.to_lowercase().replace(' ', "")),
                label: name.to_string(),
                kind,
                stamp: 1,
                builtin: *name == "Cabin",
            })
            .collect()
    };
    [make(TV, AppKind::Tv), make(PHONE, AppKind::Phone)].concat()
}

pub fn inputs() -> Vec<Input> {
    ["HDMI 1", "HDMI 2", "Antenna"].map(|n| Input { id: format!("demo/{n}"), label: n.into() }).to_vec()
}

pub fn programs() -> Vec<Program> {
    let list = [
        (
            "The Lighthouse Keepers",
            "S2 E4 · Matinee",
            0.62,
            "demo.matinee",
            "Two sisters keep a light that no ship has needed for forty years, until one does.",
        ),
        (
            "Slow Rivers",
            "42 min left · Fieldnotes",
            0.35,
            "demo.fieldnotes",
            "A year on the rivers of three continents, filmed from the water.",
        ),
        (
            "Harbour Nights",
            "S1 E1 · Lantern",
            0.08,
            "demo.lantern",
            "A night-shift harbour pilot and the ships that come in after dark.",
        ),
    ];
    list.iter()
        .map(|(title, detail, done, package, summary)| Program {
            id: format!("demo/{title}"),
            package: package.to_string(),
            title: title.to_string(),
            detail: detail.to_string(),
            progress: Some(*done),
            poster: format!("demo:{title}"),
            intent: format!("demo-intent:{title}"),
            summary: summary.to_string(),
            more: More::default(),
        })
        .collect()
}

/// What a plugin that knows its titles well would say about one, made up from its detail:
/// `S1 E3 · Mystery` or `2024 · Drama`.
fn more(title: &str, detail: &str, progress: Option<f32>) -> More {
    let (first, rest) = detail.split_once(" · ").unwrap_or((detail, ""));
    let episode = first.strip_prefix('S').and_then(|e| e.split_once(" E"));
    let number = |s: &str| s.parse::<u32>().ok();
    let code = episode.and_then(|(s, e)| Some(format!("S{:02}·E{:02}", number(s)?, number(e)?)));
    let length = 60 * if code.is_some() { 47 } else { 104 };
    More {
        tall: format!("demo-tall:{title}"),
        art: format!("demo:{title}"),
        episode: if code.is_some() { "The One Before".into() } else { String::new() },
        tags: [if code.is_some() { "Series" } else { first }, rest, "PG"]
            .into_iter()
            .filter(|t| !t.is_empty())
            .map(str::to_uppercase)
            .collect(),
        code: code.unwrap_or_default(),
        length,
        at: (length as f32 * progress.unwrap_or(0.0)) as u32,
    }
}

/// The made-up plugin's package, as `plugins/sample` is called.
pub const PLUGIN: &str = "app.tvio.sample";
/// Watched Lately's package, as `plugins/watched-lately` is called. Here it offers made-up
/// titles as if from the services it reads.
pub const WATCHED: &str = "app.tvio.watchedlately";

pub fn plugins() -> Vec<Plugin> {
    vec![
        Plugin {
            package: PLUGIN.into(),
            label: "Sample library".into(),
            about: "Made-up titles, for trying plugins out".into(),
            setup: false,
        },
        Plugin {
            package: WATCHED.into(),
            label: "Watched Lately".into(),
            about: "What you were watching on Plex, Jellyfin, Emby, Kodi and Stremio".into(),
            setup: true,
        },
    ]
}

/// What the made-up plugins offer. The sample: a row that would like a spotlight, and one
/// that would not. Watched Lately: what was being watched, and what comes next.
pub fn plugin_rows() -> Vec<PluginRow> {
    let titles = |list: &[(&str, &str, Option<f32>, &str)]| -> Vec<Program> {
        list.iter()
            .map(|&(title, detail, progress, summary)| Program {
                id: title.to_lowercase().replace(' ', "-"),
                package: "demo.matinee".into(),
                title: title.into(),
                detail: detail.into(),
                progress,
                poster: format!("demo:{title}"),
                intent: format!("demo-intent:{title}"),
                summary: summary.into(),
                more: more(title, detail, progress),
            })
            .collect()
    };
    let up_next = titles(&[
        (
            "Low Tide Radio",
            "2024 · Drama",
            Some(0.37),
            "A late-night presenter takes a call from someone who swears it is still 1987.",
        ),
        (
            "The Glass Orchard",
            "S1 E3 · Mystery",
            Some(0.71),
            "Every spring a new tree grows in the orchard, and every spring someone in the village forgets a name.",
        ),
        (
            "Copper Coast",
            "2023 · Documentary",
            Some(0.12),
            "Miners, surfers and a cliff that is slowly falling into the sea.",
        ),
        (
            "Night Ferry",
            "S2 E1 · Thriller",
            Some(0.54),
            "Seven passengers, one crossing, and a cabin nobody booked.",
        ),
        (
            "Paper Moons",
            "2022 · Animation",
            None,
            "A girl who folds paper builds a moon for the town that lost its own.",
        ),
        (
            "Signal Fires",
            "2021 · Adventure",
            None,
            "Two hikers follow a line of lights across a mountain range.",
        ),
    ]);
    let new = titles(&[
        ("Saltmarsh", "New · Nature", None, ""),
        ("Kettle Hill", "New · Comedy", None, ""),
        ("The Long Shift", "New · Drama", None, ""),
        ("Blue Hour", "New · Music", None, ""),
        ("Small Engines", "New · Documentary", None, ""),
    ]);
    let lately = titles(&[
        (
            "Harbour Lights",
            "S2 E5 · 18 min left · Jellyfin",
            Some(0.62),
            "A harbour master keeps a ledger of every boat that never came back, and one of them just did.",
        ),
        (
            "The Quiet Planet",
            "2023 · 41 min left · Plex",
            Some(0.34),
            "A sound engineer travels the world recording places with no human noise at all.",
        ),
        (
            "Cold Kitchen",
            "S1 E8 · 9 min left · Kodi",
            Some(0.81),
            "Six chefs, one winter, and a restaurant with no heating.",
        ),
        (
            "Marlow Street",
            "S4 E2 · 32 min left · Emby",
            Some(0.27),
            "Neighbours on a single street in a northern town, over forty years.",
        ),
        (
            "Last Train North",
            "2019 · 1 h 5 min left · Stremio",
            Some(0.22),
            "Strangers stranded at a mountain station wait out a storm that will not stop.",
        ),
    ]);
    let next = titles(&[
        ("Two Rivers", "S3 E1 · Plex", None, ""),
        ("The Night Desk", "S1 E5 · Jellyfin", None, ""),
        ("Glasshouse", "S2 E3 · Kodi", None, ""),
        ("Ninth Floor", "S1 E2 · Stremio", None, ""),
    ]);
    let row = |plugin: &str, id: &str, title: &str, spotlight, items: Vec<Program>| PluginRow {
        source: format!("{plugin}/{id}"),
        title: title.into(),
        spotlight,
        items: items.into_iter().map(|p| Program { id: format!("{plugin}/{id}/{}", p.id), ..p }).collect(),
    };
    vec![
        row(PLUGIN, "up-next", "Up next", true, up_next),
        row(PLUGIN, "new", "New this week", false, new),
        row(WATCHED, "lately", "Watched Lately", true, lately),
        row(WATCHED, "next", "Next up", false, next),
    ]
}

/// Gives a new launcher everything a scenario expects to find.
pub fn fill(l: &mut Launcher, now: f64) {
    l.set_host(HostInfo {
        version: "Tvio (test)".into(),
        device: "Test device".into(),
        gpu: "Test renderer".into(),
        picture_path: "wallpaper.png".into(),
        art_bytes: 14 << 20,
        watch: WatchAccess::Granted,
        ..HostInfo::default()
    });
    l.set_clock("19:30", "Thu 4 June\tThu, 4 Jun 2026");
    l.set_apps(now, apps());
    l.set_programs(now, programs());
    l.set_inputs(now, inputs());
    l.set_plugins(plugins());
}

/// Settings with all the apps on one long line, for measuring sideways scrolling.
pub fn one_line() -> Config {
    let mut cfg = Config::default();
    cfg.rows.iter_mut().filter(|r| r.kind == RowKind::Apps).for_each(|r| r.shape = Some(Shape::Strip));
    cfg
}

/// Many apps, to check that memory and frame time do not grow with the size of a library.
pub fn crowd(count: usize) -> Vec<App> {
    (0..count)
        .map(|i| App {
            key: format!("demo.crowd{i}/.Main"),
            label: format!("Channel {:03}", i + 1),
            kind: AppKind::Tv,
            stamp: 1,
            builtin: false,
        })
        .collect()
}

/// Generated art for an app key or poster address.
pub fn art(fonts: &mut Fonts, source: &str, m: &Metrics) -> Art {
    if let Some(title) = source.strip_prefix("demo:") {
        // Drawn at the size it is shown when that is larger, so a spotlight stays sharp.
        let big = matches!(m.art_kind, ArtKind::Spotlight | ArtKind::Poster) && m.art_w > 320;
        let (w, h) = if big { (m.art_w, m.art_h) } else { (320, 180) };
        return art::from_picture(pixels(w, h, &poster(title, w, h)), m);
    }
    if let Some(title) = source.strip_prefix("demo-tall:") {
        let (w, h) = (300, 450);
        let mut px = poster(title, w, h);
        let style = Style::new(Weight::Bold, 40.min(500 / title.chars().count().max(1)) as u16);
        write(&mut px, w, fonts, title, style, (24, 60), Rgb::WHITE);
        return art::from_picture(pixels(w, h, &px), m);
    }
    let known = |list: &'static [(&str, Rgb)]| {
        list.iter().find(|(n, _)| source.starts_with(&format!("demo.{}/", n.to_lowercase().replace(' ', ""))))
    };
    if let Some((name, color)) = known(PHONE) {
        let px = badge(144, *color, name, fonts);
        return art::from_icon(pixels(144, 144, &px), m);
    }
    let (name, color) = match known(TV) {
        Some((n, c)) => (n.to_string(), *c),
        None => {
            let n = source.split('/').next().unwrap_or(source).trim_start_matches("demo.").to_string();
            let c = color_of(&n);
            (n, c)
        }
    };
    if !m.art_kind.wide() {
        let px = badge(144, color, &name, fonts);
        return art::from_icon(pixels(144, 144, &px), m);
    }
    let px = titled(fonts, &name, color);
    art::from_picture(pixels(320, 180, &px), m)
}

/// A made-up programme still: a landscape in the title's own colour, four bytes a pixel.
pub fn poster(title: &str, w: u32, h: u32) -> Vec<u8> {
    scene(w, h, color_of(title), hash(&[title]))
}

/// A banner for a made-up app: 320 by 180 pixels, four bytes each. The benchmark installs
/// apps with these, so that every launcher it measures has the same library to show.
pub fn banner(fonts: &mut Fonts, name: &str) -> Vec<u8> {
    titled(fonts, name, color_of(name))
}

fn titled(fonts: &mut Fonts, name: &str, color: Rgb) -> Vec<u8> {
    let mut px = motif(320, 180, color, hash(&[name]));
    // Long names get smaller letters, as a designer would do.
    let size = 46.min(490 / name.chars().count().max(1)) as u16;
    let style = Style::new(Weight::Bold, size);
    write(&mut px, 320, fonts, name, style, (24, 116), Rgb::WHITE);
    px
}

/// A real app's name in plain letters on a plain card, for one whose logo is not ours to show:
/// its banner and its square icon.
pub fn lettered(fonts: &mut Fonts, name: &str) -> (Picture, Picture) {
    let (w, h) = (640, 360);
    let (top, bottom) = (Rgb(72, 78, 90), Rgb(48, 52, 62));
    let mut rgba = vec![0; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        put(&mut rgba, i, top.mix(bottom, i as f32 / (w * h) as f32));
    }
    let style = Style::new(Weight::Bold, 84.min(960 / name.chars().count().max(1)) as u16);
    let wide = fonts.bitmap(name, style).0;
    write(&mut rgba, w, fonts, name, style, (w.saturating_sub(wide) / 2, 208), Rgb::WHITE);
    (Picture { w, h, rgba }, Picture { w: 144, h: 144, rgba: badge(144, bottom, name, fonts) })
}

/// A generated landscape for trying out picture backgrounds.
pub fn wallpaper(w: u32, h: u32) -> Vec<u8> {
    let px = scene(960, 540, Rgb(120, 90, 160), 7);
    art::wallpaper(pixels(960, 540, &px), w, h)
}

fn pixels(w: u32, h: u32, data: &[u8]) -> Pixels<'_> {
    Pixels::new(w, h, w as usize * 4, data).expect("buffer matches its size")
}

fn color_of(name: &str) -> Rgb {
    let h = hash(&[name]);
    let part = |s: u32| 50 + ((h >> s) % 170) as u8;
    Rgb(part(0), part(16), part(32))
}

fn put(px: &mut [u8], at: usize, c: Rgb) {
    px[at * 4..at * 4 + 4].copy_from_slice(&[c.0, c.1, c.2, 255]);
}

/// Flat shapes on a gradient. The seed picks the arrangement.
fn motif(w: u32, h: u32, color: Rgb, seed: u64) -> Vec<u8> {
    let mut px = vec![0; (w * h * 4) as usize];
    let light = color.mix(Rgb::WHITE, 0.28);
    let dark = color.mix(Rgb::BLACK, 0.35);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / h as f32, y as f32 / h as f32);
            let mut c = color.mix(dark, v * 0.8);
            let hit = match seed % 5 {
                0 => (u - 1.45).hypot(v - 0.35) < 0.42,
                1 => (u + v * 0.6) % 0.36 < 0.12,
                2 => v > 0.62 + 0.1 * (u * 5.0).sin(),
                3 => (u - 1.4).abs() + (v - 0.4).abs() < 0.42,
                _ => (u - 1.4).hypot(v - 0.5) % 0.22 < 0.10,
            };
            if hit {
                c = c.mix(light, 0.75 * ((u - 0.55) / 0.8).clamp(0.0, 1.0));
            }
            put(&mut px, (y * w + x) as usize, c);
        }
    }
    px
}

/// Layered hills under a sky, standing in for a programme still.
fn scene(w: u32, h: u32, color: Rgb, seed: u64) -> Vec<u8> {
    let mut px = vec![0; (w * h * 4) as usize];
    let phase = (seed % 628) as f32 / 100.0;
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = color.mix(Rgb::WHITE, 0.55 - v * 0.6);
            let sun = (0.07 - (u - 0.72).hypot((v - 0.3) * 0.56)) * w as f32 + 0.5;
            c = c.mix(Rgb(255, 244, 220), sun);
            for i in 0..4 {
                let k = i as f32;
                let ridge = 0.48 + 0.13 * k + 0.06 * ((u * (5.0 + 2.0 * k) + phase + k * 1.7).sin());
                if v > ridge {
                    c = color.mix(Rgb::BLACK, 0.25 + 0.17 * k);
                }
            }
            put(&mut px, (y * w + x) as usize, c);
        }
    }
    px
}

/// A rounded square icon with a transparent surround and an initial.
fn badge(size: u32, color: Rgb, name: &str, fonts: &mut Fonts) -> Vec<u8> {
    let mut px = vec![0; (size * size * 4) as usize];
    let half = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let r = half * 0.44;
            let q = ((dx - half + r).max(0.0)).hypot((dy - half + r).max(0.0));
            if q <= r {
                put(
                    &mut px,
                    (y * size + x) as usize,
                    color.mix(Rgb::WHITE, 0.2 - y as f32 / size as f32 * 0.2),
                );
            }
        }
    }
    let style = Style::new(Weight::Bold, 92);
    let initial: String = name.chars().take(1).collect();
    let w = fonts.bitmap(&initial, style).0;
    write(&mut px, size, fonts, &initial, style, ((size - w) / 2, 104), Rgb::WHITE);
    px
}

fn write(px: &mut [u8], w: u32, fonts: &mut Fonts, text: &str, style: Style, at: (u32, u32), c: Rgb) {
    let (tw, th, base, cover) = fonts.bitmap(text, style);
    let h = px.len() as u32 / 4 / w;
    for y in 0..th {
        for x in 0..tw {
            let (dx, dy) = (at.0 + x, (at.1 + y).saturating_sub(base as u32));
            let a = cover[(y * tw + x) as usize] as f32 / 255.0;
            if a > 0.0 && dx < w && dy < h {
                let i = (dy * w + dx) as usize;
                let under = Rgb(px[i * 4], px[i * 4 + 1], px[i * 4 + 2]);
                put(px, i, under.mix(c, a));
            }
        }
    }
}
