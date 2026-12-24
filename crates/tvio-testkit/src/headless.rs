//! Runs the launcher with no window, no GPU and no waiting: time is just a number that
//! moves forward 1/60 s per frame.

use crate::demo;
use crate::picture::Picture;
use crate::scenario::Driver;
use std::collections::HashMap;
use std::sync::Arc;
use tvio_core::art::{self, Pixels};
use tvio_core::config::Config;
use tvio_core::frame::{Frame, Upload};
use tvio_core::model::{App, PluginRow, Program};
use tvio_core::text::Fonts;
use tvio_core::{Effect, Key, Launcher, Next, Phase, Source, View};
use tvio_soft::Soft;

/// Somewhere to draw: the reference renderer, or a GPU.
pub trait Canvas {
    fn apply(&mut self, uploads: Vec<Upload>);
    fn draw(&mut self, frame: &Frame);
    /// Waits until everything drawn so far is really finished.
    fn finish(&mut self) {}
    /// The last frame drawn, RGBA8, top row first.
    fn read(&mut self) -> Vec<u8>;
    fn error(&self) -> Option<String> {
        None
    }
}

impl Canvas for Soft {
    fn apply(&mut self, uploads: Vec<Upload>) {
        Soft::apply(self, uploads);
    }
    fn draw(&mut self, frame: &Frame) {
        Soft::draw(self, frame);
    }
    fn read(&mut self) -> Vec<u8> {
        self.pixels().to_vec()
    }
}

/// The apps and shows on offer. Made up, unless someone brings their own.
pub struct Catalogue {
    pub apps: Vec<App>,
    pub programs: Vec<Program>,
    pub rows: Vec<PluginRow>,
    /// Pictures by the address the titles above give, and by app key; an app's square icon is
    /// under its key and `#icon`. Anything else is drawn.
    pub pictures: HashMap<String, Picture>,
}

impl Default for Catalogue {
    fn default() -> Self {
        Self {
            apps: demo::apps(),
            programs: demo::programs(),
            rows: demo::plugin_rows(),
            pictures: HashMap::new(),
        }
    }
}

pub struct Headless {
    pub launcher: Launcher,
    pub canvas: Box<dyn Canvas>,
    fonts: Fonts,
    titles: Arc<Catalogue>,
    pub now: f64,
    size: (u32, u32),
    /// The last thing the launcher asked the system to do, in words.
    launched: Option<String>,
    backup: Option<String>,
    pub saved: Option<String>,
    /// Frames drawn since the last button press.
    pub frames: u32,
}

const FRAME: f64 = 1.0 / 60.0;

impl Headless {
    pub fn new(w: u32, h: u32) -> Self {
        Self::with(w, h, Config::default())
    }

    pub fn with(w: u32, h: u32, cfg: Config) -> Self {
        Self::on(Box::new(Soft::new(w, h)), w, h, cfg)
    }

    /// Runs on a particular renderer, whose output must be `w` by `h` pixels.
    pub fn on(canvas: Box<dyn Canvas>, w: u32, h: u32, cfg: Config) -> Self {
        Self::showing(Arc::default(), canvas, w, h, cfg)
    }

    /// The same, with these apps and shows instead of the made-up ones.
    pub fn showing(titles: Arc<Catalogue>, canvas: Box<dyn Canvas>, w: u32, h: u32, cfg: Config) -> Self {
        let mut h_ = Self {
            launcher: Launcher::new(cfg, "en", w, h),
            canvas,
            fonts: Fonts::new(),
            titles,
            now: 0.0,
            size: (w, h),
            launched: None,
            backup: None,
            saved: None,
            frames: 0,
        };
        demo::fill(&mut h_.launcher, 0.0);
        h_.launcher.set_apps(0.0, h_.titles.apps.clone());
        h_.launcher.set_programs(0.0, h_.titles.programs.clone());
        h_.settle();
        h_
    }

    /// Draws frames until nothing is moving. Panics if that never happens, because a
    /// launcher that never goes idle drains power all day.
    pub fn settle(&mut self) {
        self.frames = 0;
        loop {
            self.serve();
            match self.launcher.next_frame(self.now) {
                Next::Now => self.step(),
                // Messages that time out on their own are left on screen to be looked at.
                Next::At(_) | Next::Idle => break,
            }
            assert!(self.frames < 240, "still animating after four seconds");
        }
    }

    /// Draws one frame.
    pub fn step(&mut self) {
        self.now += FRAME;
        self.frames += 1;
        self.launcher.frame(self.now);
        self.canvas.apply(self.launcher.take_uploads());
    }

    /// Lets time pass without drawing, as when nobody touches the remote.
    pub fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.settle();
    }

    /// Lets time pass the way a host does: asleep until the launcher asks for a frame, then
    /// drawing for as long as it wants them. Returns how many frames were drawn.
    pub fn idle(&mut self, seconds: f64) -> u32 {
        let end = self.now + seconds;
        let mut drawn = 0;
        loop {
            self.serve();
            match self.launcher.next_frame(self.now) {
                Next::Now if self.now + FRAME <= end => {}
                // Woken at the time asked for, drawing on the refresh that follows.
                Next::At(t) if t <= end => self.now = self.now.max(t - FRAME),
                _ => break,
            }
            self.step();
            drawn += 1;
        }
        self.now = self.now.max(end);
        drawn
    }

    /// Draws the frame the launcher built last.
    pub fn show(&mut self) {
        self.canvas.apply(self.launcher.take_uploads());
        self.canvas.draw(self.launcher.current());
    }

    /// Presses a button and waits for things to settle.
    pub fn press_quietly(&mut self, key: Key) {
        self.launcher.key(self.now, key, Phase::Down);
        self.launcher.key(self.now, key, Phase::Up);
        self.settle();
    }

    /// Does what the launcher has asked for.
    pub fn serve(&mut self) {
        for e in self.launcher.take_effects() {
            let m = *self.launcher.metrics();
            match e {
                Effect::NeedArt { tile, source, kind, .. } => {
                    let m = m.for_art(kind);
                    let square = matches!(source, Source::App(_)) && !kind.wide();
                    let (Source::App(s) | Source::Poster(s)) = source;
                    let picture = |key: &str| {
                        let p = self.titles.pictures.get(key)?;
                        Some(Pixels::new(p.w, p.h, p.w as usize * 4, &p.rgba).expect("a whole picture"))
                    };
                    let art = if square {
                        picture(&format!("{s}#icon")).map(|px| art::from_icon(px, &m))
                    } else {
                        picture(&s).map(|px| art::from_picture(px, &m))
                    };
                    let art = art.unwrap_or_else(|| demo::art(&mut self.fonts, &s, &m));
                    self.launcher.set_art(self.now, tile, Some(art));
                }
                // The made-up plugin answers at once, as a fast one would.
                Effect::Plugins(on) => {
                    let wanted = |r: &&PluginRow| on.iter().any(|p| r.source.starts_with(&format!("{p}/")));
                    let rows = self.titles.rows.iter().filter(wanted).cloned().collect();
                    self.launcher.set_plugin_rows(self.now, rows);
                }
                Effect::NeedText { id, px, max_width, .. } => {
                    // Stands in for the system text stack: a plain bar of the right height.
                    let (w, h) = (max_width.min(px as u32 * 5), px as u32);
                    let rgba = vec![200; (w * h * 4) as usize];
                    self.launcher.set_text(id, w, h, px as f32 * 0.8, rgba);
                }
                Effect::NeedWallpaper { w, h } => {
                    self.launcher.set_wallpaper(self.now, Some(demo::wallpaper(w, h)));
                }
                Effect::Save(json) => self.saved = Some(json),
                Effect::Backup(json) => {
                    self.backup = Some(json);
                    self.launcher.backup_saved(self.now, Some("tvio-backup.json"));
                }
                Effect::Restore => {
                    let json = self.backup.clone();
                    self.launcher.restore(self.now, json.as_deref());
                }
                Effect::Announce(_) | Effect::ClearArt => {}
                other => self.launched = Some(describe(&other)),
            }
        }
    }
}

/// Names an effect the way scenario files refer to it.
pub fn describe(e: &Effect) -> String {
    let short = |key: &str| key.split('/').next().unwrap_or(key).trim_start_matches("demo.").to_string();
    match e {
        Effect::Launch { key } => format!("launch {}", short(key)),
        Effect::OpenInput { id } => format!("input {}", id.trim_start_matches("demo/")),
        Effect::OpenProgram { intent } => format!("program {}", intent.trim_start_matches("demo-intent:")),
        Effect::AppInfo { key } => format!("info {}", short(key)),
        Effect::Uninstall { key } => format!("uninstall {}", short(key)),
        Effect::Open(s) => format!("open {}", format!("{s:?}").to_lowercase()),
        Effect::PluginSetup(package) => format!("setup {package}"),
        other => format!("{other:?}"),
    }
}

impl Driver for Headless {
    fn press(&mut self, key: Key, hold: bool) -> Result<(), String> {
        self.launcher.key(self.now, key, Phase::Down);
        if hold {
            self.launcher.key(self.now, key, Phase::Repeat);
        }
        self.launcher.key(self.now, key, Phase::Up);
        self.settle();
        Ok(())
    }

    fn tap(&mut self, key: Key) -> Result<(), String> {
        self.launcher.key(self.now, key, Phase::Down);
        self.launcher.key(self.now, key, Phase::Up);
        for _ in 0..4 {
            self.serve();
            self.step();
        }
        Ok(())
    }

    fn wait(&mut self, seconds: f64) -> Result<u32, String> {
        Ok(self.idle(seconds))
    }

    fn view(&mut self) -> Result<View, String> {
        Ok(self.launcher.view(self.now))
    }

    fn launched(&mut self) -> Result<Option<String>, String> {
        Ok(self.launched.take())
    }

    fn picture(&mut self) -> Result<Picture, String> {
        // Draw afresh rather than reuse the last frame, so a snapshot shows settled state.
        self.launcher.frame(self.now);
        self.show();
        let rgba = self.canvas.read();
        match self.canvas.error() {
            Some(e) => Err(e),
            None => Ok(Picture { w: self.size.0, h: self.size.1, rgba }),
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}
