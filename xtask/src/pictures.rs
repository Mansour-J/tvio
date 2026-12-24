//! Makes the product page's pictures: Tvio's own reference renderer draws the demo catalogue
//! (and the plugins' made-up titles) at 1920 x 1080, then Pillow turns each picture
//! into the WebP files in site/img. Run it after a visible change: `cargo xtask pictures`.

use crate::tools::{Res, root};
use std::process::Command;
use tvio_core::Key;
use tvio_core::config::{CardSize, Config, Look, Spotlight, THEMES, Wall};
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
    plugin_on(Config { look: theme.applied(&Look::default()), ..Config::default() })
}

fn plugin_on(mut cfg: Config) -> Config {
    cfg.plugins.insert(demo::PLUGIN.into());
    cfg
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
    // Watched Lately on its own, as most people would have it: what was being watched, large.
    let mut watched = look(|l| l.spotlight = Spotlight::On);
    watched.plugins.clear();
    watched.plugins.insert(demo::WATCHED.into());
    all.extend([
        Shot { name: "watched-lately", cfg: watched, keys: press(&[Down]), widths: BOTH },
        Shot { name: "spotlight-off", cfg: spotlight(false), keys: press(&[Down]), widths: SMALL },
        Shot { name: "spotlight-on", cfg: spotlight(true), keys: press(&[Down, Right]), widths: SMALL },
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
            keys: vec![
                (Down, false),
                (Down, false),
                (Down, false),
                (Down, false),
                (Right, false),
                (Ok, true),
            ],
            widths: BOTH,
        },
    ]);
    all
}

pub fn run() -> Res {
    let raw = root().join("target/pictures");
    std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;
    let mut list = String::new();
    for shot in shots() {
        let mut d = Headless::with(1920, 1080, shot.cfg);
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
    Ok(())
}
