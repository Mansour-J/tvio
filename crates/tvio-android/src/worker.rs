//! Slow work, kept off the drawing thread: making and caching artwork, and saving files.

use crate::engine::{Msg, post};
use crate::java::{Env, Java, Load};
use crate::ndk;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use tvio_core::Source;
use tvio_core::art::{self, Art, Pixels, RIM};
use tvio_core::metrics::Metrics;

pub enum Job {
    Art {
        stage: u32,
        tile: u64,
        stamp: u64,
        source: Source,
        metrics: Metrics,
    },
    /// The same, for made-up apps during a test.
    #[cfg(feature = "devlink")]
    DemoArt {
        stage: u32,
        tile: u64,
        source: Source,
        metrics: Metrics,
    },
    Text {
        stage: u32,
        id: u64,
        text: String,
        px: u16,
        bold: bool,
        max_width: u32,
    },
    Wallpaper {
        stage: u32,
        w: u32,
        h: u32,
    },
    Save {
        path: PathBuf,
        data: Vec<u8>,
    },
    ClearArt,
    /// Forgets cached cards that nothing has asked for lately.
    Tidy,
}

/// Cached cards to keep. Enough for a large library at one size, about 10 MB.
const KEEP: usize = 300;

/// Two threads: loading artwork is mostly waiting for storage, and even the smallest
/// televisions have four cores.
pub fn start(java: Java, cache: PathBuf) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    let _ = std::fs::create_dir_all(&cache);
    for name in [c"tvio-work-1", c"tvio-work-2"] {
        let (rx, cache) = (rx.clone(), cache.clone());
        std::thread::spawn(move || {
            let Some(env) = java.attach(name) else {
                return ndk::log_error("cannot attach a worker to Java");
            };
            while let Some(job) = next(&rx) {
                run(&env, &cache, job);
            }
        });
    }
    tx
}

fn next(rx: &Mutex<Receiver<Job>>) -> Option<Job> {
    rx.lock().ok()?.recv().ok()
}

fn run(env: &Env, cache: &Path, job: Job) {
    match job {
        Job::Art { stage, tile, stamp, source, metrics } => {
            let art = card(env, cache, tile, stamp, &source, &metrics);
            post(Msg::Art { stage, tile, art });
        }
        #[cfg(feature = "devlink")]
        Job::DemoArt { stage, tile, source, metrics } => {
            let (Source::App(s) | Source::Poster(s)) = source;
            let mut fonts = tvio_core::text::Fonts::new();
            let art = Some(tvio_testkit::demo::art(&mut fonts, &s, &metrics));
            post(Msg::Art { stage, tile, art });
        }
        Job::Text { stage, id, text, px, bold, max_width } => {
            let what = if bold { Load::BoldText } else { Load::Text };
            let made = env.load(what, &text, (px as u32, max_width), |w, h, stride, data| {
                Some((w, h, pack(w, h, stride, data)?))
            });
            // Java leaves this much room above the baseline; see `Pictures.text`.
            post(Msg::Text { stage, id, ascent: (px as u32 * 6 / 5) as f32, made });
        }
        Job::Wallpaper { stage, w, h } => {
            let rgba = env.load(Load::Wallpaper, "", (w, h), |sw, sh, stride, data| {
                Some(art::wallpaper(Pixels::new(sw, sh, stride, data)?, w, h))
            });
            post(Msg::Wallpaper { stage, rgba });
        }
        Job::Save { path, data } => {
            if let Err(e) = save(&path, &data) {
                ndk::log_error(&format!("cannot save {}: {e}", path.display()));
            }
        }
        Job::ClearArt => drop(std::fs::remove_dir_all(cache).and_then(|()| std::fs::create_dir_all(cache))),
        Job::Tidy => tidy(cache),
    }
}

/// Copies pixels out, without any padding at the end of each row.
fn pack(w: u32, h: u32, stride: usize, data: &[u8]) -> Option<Vec<u8>> {
    let row = w as usize * 4;
    let rows = data.chunks(stride.max(1)).take(h as usize);
    let out: Vec<u8> = rows.flat_map(|r| r.get(..row).unwrap_or_default().iter().copied()).collect();
    (out.len() == row * h as usize).then_some(out)
}

/// Writes a file so that a power cut leaves either the old version or the new one.
fn save(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // Two threads may be saving different versions, so each needs its own scratch file.
    let id = std::thread::current().id();
    let temp = path.with_extension(format!("{id:?}.tmp").replace(['(', ')'], ""));
    let mut f = std::fs::File::create(&temp)?;
    f.write_all(data)?;
    f.sync_data()?;
    std::fs::rename(&temp, path)
}

fn card(env: &Env, cache: &Path, tile: u64, stamp: u64, source: &Source, m: &Metrics) -> Option<Art> {
    let (w, h) = (m.art_w + 2 * RIM, m.art_h + 2 * RIM);
    // The size is part of the name so that switching card size and back costs nothing.
    let path = cache.join(format!("{tile:016x}-{w}x{h}-{}", m.art_radius));
    if let Some(a) = std::fs::read(&path).ok().and_then(|d| Art::unpack(&d, stamp, w, h, m.art_radius)) {
        return Some(a);
    }
    let size = (m.art_w, m.art_h);
    let banner = |w, h, stride, data: &[u8]| Some(art::from_picture(Pixels::new(w, h, stride, data)?, m));
    let icon = |w, h, stride, data: &[u8]| Some(art::from_icon(Pixels::new(w, h, stride, data)?, m));
    let made = match source {
        Source::Poster(address) => env.load(Load::Poster, address, size, banner),
        Source::App(key) if m.art_kind.wide() => {
            env.load(Load::Banner, key, size, banner).or_else(|| env.load(Load::Icon, key, size, icon))
        }
        Source::App(key) => env.load(Load::Icon, key, size, icon),
    }?;
    // Losing a cached card costs nothing but time, so there is no need to wait for storage.
    let _ = std::fs::write(&path, made.pack(stamp));
    Some(made)
}

fn tidy(cache: &Path) {
    let Ok(dir) = std::fs::read_dir(cache) else { return };
    let mut files: Vec<_> =
        dir.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    files.sort();
    let extra = files.len().saturating_sub(KEEP);
    files.into_iter().take(extra).for_each(|(_, p)| drop(std::fs::remove_file(p)));
}
