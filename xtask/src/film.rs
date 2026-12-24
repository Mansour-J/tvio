//! Makes the product page's film: Tvio's own reference renderer plays each scene below, one
//! picture per refresh, with made-up apps and films anyone may show. ffmpeg keeps the scenes, and `film.py` puts
//! them on a television with their captions. Run it after a visible change: `cargo xtask film`.

use crate::films::catalogue;
use crate::pictures::{look, themed};
use crate::tools::{Res, root};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tvio_core::config::{Config, Spotlight};
use tvio_core::{Key, Next, Phase};
use tvio_soft::Soft;
use tvio_testkit::{Catalogue, Driver, Headless, demo};

/// What happens in a scene, in order.
enum Do {
    Wait(f64),
    Press(Key),
    Hold(Key),
}

struct Scene {
    name: &'static str,
    title: &'static str,
    detail: &'static str,
    cfg: Config,
    /// Pressed before the film starts.
    before: Vec<Key>,
    script: Vec<Do>,
}

/// `keys`, one every `gap` seconds, with time to look around at the start and the end.
fn paced(start: f64, gap: f64, keys: &[Key], end: f64) -> Vec<Do> {
    let mut all = vec![Do::Wait(start)];
    for &k in keys {
        all.extend([Do::Press(k), Do::Wait(gap)]);
    }
    all.push(Do::Wait(end));
    all
}

fn scenes() -> Vec<Scene> {
    use Key::*;
    let mut watched = look(|l| l.spotlight = Spotlight::On);
    watched.plugins.clear();
    watched.plugins.insert(demo::WATCHED.into());

    let mut all = vec![
        Scene {
            name: "home",
            title: "Your apps and your shows. No ads.",
            detail: "Tvio takes the place of your TV's home screen",
            cfg: themed("theme.lamp"),
            before: vec![],
            script: paced(1.4, 0.55, &[Right, Right, Down, Right, Down, Down, Down, Right], 1.0),
        },
        Scene {
            name: "watched",
            title: "Pick up where you left off",
            detail: "With the free Watched Lately plugin for Plex, Jellyfin, Emby, Kodi and Stremio",
            cfg: watched,
            before: vec![Down],
            script: paced(1.6, 1.3, &[Right, Right, Right], 0.6),
        },
        Scene {
            name: "switch",
            title: "Change the whole design with one button",
            detail: "Seven themes to choose from",
            cfg: themed("theme.lamp"),
            before: vec![],
            script: paced(0.6, 0.9, &[Settings, Ok, Right, Right, Right], 0.5),
        },
    ];
    let themes = [
        ("theme.midnight", "Midnight", "Deep blue, with rounder corners"),
        ("theme.forest", "Forest", "Smaller pictures, with every name showing"),
        ("theme.cinema", "Cinema", "Plain and dark, with large pictures"),
        ("theme.playroom", "Playroom", "Bright and round"),
        ("theme.linen", "Linen", "A light theme"),
    ];
    all.extend(themes.map(|(key, title, detail)| Scene {
        name: key.trim_start_matches("theme."),
        title,
        detail,
        cfg: themed(key),
        before: vec![],
        script: paced(0.9, 0.6, &[Right, Down], 0.4),
    }));
    all.extend([
        Scene {
            name: "halo",
            title: "Halo",
            detail: "A different layout: your shows in a ring, and your apps in a dock below",
            cfg: themed("theme.halo"),
            before: vec![],
            script: paced(1.2, 0.9, &[Right, Right, Right, Down, Right, Right], 0.4),
        },
        Scene {
            name: "options",
            title: "Hold OK to move, hide or lock an app",
            detail: "Put your favourites first, or give one a button on your remote",
            cfg: themed("theme.midnight"),
            before: vec![Down, Down, Down, Down, Right],
            script: [
                vec![Do::Wait(0.8), Do::Hold(Ok), Do::Wait(1.4)],
                paced(0.0, 0.6, &[Down, Down, Ok, Right, Right, Right, Ok], 1.0),
            ]
            .into_iter()
            .flatten()
            .collect(),
        },
        Scene {
            name: "own",
            title: "Make it your own",
            detail: "Change the colours, sizes and background, or use your own photo",
            cfg: themed("theme.lamp"),
            before: vec![Settings, Ok, Down, Down, Down, Down],
            script: paced(
                0.8,
                0.6,
                &[Right, Down, Right, Down, Down, Right, Down, Right, Right, Back, Back],
                1.2,
            ),
        },
    ]);
    all
}

/// Plays a scene into `film`, `fps` pictures a second. Returns how many there were.
fn play(
    scene: Scene,
    titles: Arc<Catalogue>,
    (w, h): (u32, u32),
    fps: u32,
    film: &mut impl Write,
) -> Res<u32> {
    let mut d = Headless::showing(titles, Box::new(Soft::new(w, h)), w, h, scene.cfg);
    for key in scene.before {
        d.press(key, false)?;
    }
    d.show();
    let mut picture = d.canvas.read();
    let mut drawn = 0;
    // Counted from the start of the scene, so that rounding never adds up.
    let mut until = 0.0;
    for step in scene.script {
        match step {
            Do::Press(key) => {
                d.launcher.key(d.now, key, Phase::Down);
                d.launcher.key(d.now, key, Phase::Up);
            }
            Do::Hold(key) => {
                d.launcher.key(d.now, key, Phase::Down);
                d.launcher.key(d.now, key, Phase::Repeat);
                d.launcher.key(d.now, key, Phase::Up);
            }
            Do::Wait(seconds) => {
                until += seconds;
                while f64::from(drawn) < (until * f64::from(fps)).round() {
                    d.now += 1.0 / f64::from(fps);
                    d.serve();
                    let due = match d.launcher.next_frame(d.now) {
                        Next::Now => true,
                        Next::At(t) => t <= d.now,
                        Next::Idle => false,
                    };
                    if due {
                        d.launcher.frame(d.now);
                        d.show();
                        picture = d.canvas.read();
                    }
                    film.write_all(&picture).map_err(|e| format!("ffmpeg stopped listening: {e}"))?;
                    drawn += 1;
                }
            }
        }
    }
    Ok(drawn)
}

/// Films a scene without losing anything; the finished film is only squeezed once.
fn record(scene: Scene, titles: Arc<Catalogue>, size: (u32, u32), fps: u32, raw: &Path) -> Res<String> {
    let path = raw.join(format!("{}.mkv", scene.name));
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", size.0, size.1), "-r", &fps.to_string(), "-i", "-"])
        .args(["-c:v", "libx264rgb", "-qp", "0", "-preset", "ultrafast", "-threads", "2"])
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run ffmpeg, which keeps the film: {e}"))?;
    let (name, title, detail) = (scene.name, scene.title, scene.detail);
    let mut pipe = ffmpeg.stdin.take().expect("asked for above");
    let played = play(scene, titles, size, fps, &mut pipe);
    drop(pipe);
    if !ffmpeg.wait().map_err(|e| e.to_string())?.success() {
        return Err(format!("ffmpeg could not keep the scene {name:?}"));
    }
    println!("filmed {name}");
    Ok(format!("{name}|{}|{title}|{detail}\n", played?))
}

/// With `draft`, a small and jerky film into target/film, to see quickly what happens in it.
pub fn run(draft: bool) -> Res {
    let raw = root().join("target/film");
    std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;
    let (size, fps) = if draft { ((320, 180), 6) } else { ((1600, 900), 60) };
    let titles = Arc::new(catalogue()?);
    // The scenes don't depend on each other, so they are played side by side.
    let list = std::thread::scope(|s| {
        let film = |scene| {
            let (titles, raw) = (titles.clone(), &raw);
            s.spawn(move || record(scene, titles, size, fps, raw))
        };
        let all: Vec<_> = scenes().into_iter().map(film).collect();
        all.into_iter().map(|t| t.join().expect("a scene plays")).collect::<Res<String>>()
    })?;
    let out = if draft { raw.clone() } else { root().join("site") };
    let status = Command::new("python")
        .arg(root().join("xtask/film.py"))
        .args([&raw, &out, &root().join("assets/fonts")])
        .arg(fps.to_string())
        .arg(list)
        .status()
        .map_err(|e| format!("cannot run Python, which puts the film together: {e}"))?;
    if !status.success() {
        return Err("Python could not make the film; `pip install pillow` if it is missing".into());
    }
    Ok(())
}
