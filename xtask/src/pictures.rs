//! Makes the product page's pictures: Tvio's own reference renderer draws the apps and films in
//! `films.rs` at 1920 x 1080, then Pillow turns each picture into the WebP files in site/img. Run
//! it after a visible change: `cargo xtask pictures`, which needs ffmpeg too.

use crate::films::{self, catalogue};
use crate::tools::{Res, root};
use std::process::Command;
use std::sync::Arc;
use tvio_core::Key;
use tvio_core::config::{CardSize, Config, Look, RowConfig, Spotlight, THEMES, Wall};
use tvio_soft::Soft;
use tvio_testkit::{Driver, Headless, demo};

/// One picture: how Tvio is set up, what is pressed, and which widths the page uses.
struct Shot {
    name: &'static str,
    cfg: Config,
    keys: Vec<(Key, bool)>,
    widths: &'static [u32],
}

const BOTH: &[u32] = &[1600, 960];
const SMALL: &[u32] = &[960];

pub fn themed(key: &str) -> Config {
    let theme = THEMES.iter().find(|t| t.key == key).expect("a theme of that name");
    let cfg = Config { look: theme.applied(&Look::default()), ..Config::default() };
    plugin_on(cfg, demo::PLUGIN, [("up-next", "Up next"), ("list", "My list")])
}

/// Shows first, then the favourite apps, then what the plugin offers.
fn plugin_on(mut cfg: Config, package: &str, rows: [(&str, &str); 2]) -> Config {
    *cfg.favourites() = films::favourites();
    cfg.rows.swap(0, 1);
    let rows = rows.map(|(id, title)| RowConfig::plugin(&format!("{package}/{id}"), title));
    cfg.rows.splice(2..2, rows);
    cfg.plugins.insert(package.into());
    cfg
}

/// Watched Lately on its own, as most people would have it: what was being watched, large.
pub fn watched() -> Config {
    let look = Look { spotlight: Spotlight::On, ..themed("theme.lamp").look };
    let rows = [("lately", "Watched Lately"), ("next", "Next up")];
    plugin_on(Config { look, ..Config::default() }, demo::WATCHED, rows)
}

pub fn look(f: impl FnOnce(&mut Look)) -> Config {
    let mut cfg = themed("theme.lamp");
    f(&mut cfg.look);
    cfg
}

fn press(keys: &[Key]) -> Vec<(Key, bool)> {
    keys.iter().map(|&k| (k, false)).collect()
}

fn shots() -> Vec<Shot> {
    use Key::*;
    let mut all: Vec<Shot> = THEMES
        .iter()
        .map(|t| Shot {
            name: t.key.trim_start_matches("theme."),
            cfg: themed(t.key),
            keys: vec![],
            widths: BOTH,
        })
        .collect();
    let spotlight = |on| look(|l| l.spotlight = if on { Spotlight::On } else { Spotlight::Off });
    all.extend([
        Shot { name: "watched-lately", cfg: watched(), keys: press(&[Down, Down]), widths: BOTH },
        Shot { name: "spotlight-off", cfg: spotlight(false), keys: press(&[Down, Down]), widths: SMALL },
        Shot { name: "spotlight-on", cfg: spotlight(true), keys: press(&[Down, Down, Right]), widths: SMALL },
        Shot { name: "cards-small", cfg: look(|l| l.cards = CardSize::Small), keys: vec![], widths: SMALL },
        Shot { name: "cards-large", cfg: look(|l| l.cards = CardSize::Large), keys: vec![], widths: SMALL },
        Shot { name: "wall-picture", cfg: look(|l| l.wall = Wall::Picture), keys: vec![], widths: SMALL },
        Shot { name: "wall-plain", cfg: look(|l| l.wall = Wall::Solid), keys: vec![], widths: SMALL },
        Shot {
            name: "plugins",
            cfg: themed("theme.forest"),
            keys: press(&[Settings, Down, Down, Ok]),
            widths: BOTH,
        },
        Shot { name: "appearance", cfg: themed("theme.lamp"), keys: press(&[Settings, Ok]), widths: BOTH },
        Shot {
            name: "options",
            cfg: themed("theme.midnight"),
            keys: [press(&[Down; 5]), vec![(Ok, true)]].concat(),
            widths: BOTH,
        },
    ]);
    all
}

pub fn run() -> Res {
    let raw = root().join("target/pictures");
    std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;
    let titles = Arc::new(catalogue()?);
    let mut list = String::new();
    for shot in shots() {
        let canvas = Box::new(Soft::new(1920, 1080));
        let mut d = Headless::showing(titles.clone(), canvas, 1920, 1080, shot.cfg);
        d.settle();
        for (key, hold) in &shot.keys {
            d.press(*key, *hold)?;
        }
        let path = raw.join(format!("{}.png", shot.name));
        d.picture()?.save(&path)?;
        let widths: Vec<String> = shot.widths.iter().map(|w| w.to_string()).collect();
        list += &format!("{} {}\n", shot.name, widths.join(","));
        println!("drew {}", shot.name);
    }
    let script = root().join("xtask/pictures.py");
    let out = root().join("site/img");
    let status = Command::new("python")
        .arg(&script)
        .arg(&raw)
        .arg(&out)
        .arg(list)
        .status()
        .map_err(|e| format!("cannot run Python, which makes the WebP files with Pillow: {e}"))?;
    if !status.success() {
        return Err("Python could not make the pictures; `pip install pillow` if it is missing".into());
    }
    // The pages name each picture by its contents.
    crate::site::run(false)
}
