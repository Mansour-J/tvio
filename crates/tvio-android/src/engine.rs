//! The drawing thread. It owns the launcher and the GPU, sleeps whenever nothing is moving,
//! and is told about everything else through messages.

use crate::java::{Env, Java, Tell};
use crate::ndk::{self, Looper, Vsync, Window};
use crate::worker::{self, Job};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use tvio_core::art::Art;
use tvio_core::config::Config;
use tvio_core::meter::Meter;
use tvio_core::model::{App, Input, Plugin, PluginRow, Program};
use tvio_core::{Effect, HostInfo, Key, Launcher, Next, Phase, System, WatchAccess};
use tvio_gl::Renderer;
use tvio_gl::egl::{Egl, Lost};

pub enum Msg {
    Key(Key, Phase),
    /// A window to draw in, or `None` to stop using the current one.
    Window {
        window: Option<Window>,
        hz: f32,
        done: Sender<()>,
    },
    /// The system wants a picture before it goes on.
    Redraw {
        done: Sender<()>,
    },
    Visible(bool),
    Online(bool),
    Accessible(bool),
    Apps(String),
    Inputs(String),
    Programs(String),
    /// Installed plugins, and the rows of those switched on; see model.rs.
    Plugins(String),
    PluginRows(String),
    Clock(String, String),
    Locale(String),
    Device {
        home: bool,
        caught: bool,
        watch: WatchAccess,
        picture_path: String,
    },
    /// The user has given us a new picture to use.
    NewPicture,
    Trim,
    Saved(Option<String>),
    Restore(Option<String>),
    Failed,
    Unreadable,
    Art {
        stage: u32,
        tile: u64,
        art: Option<Art>,
    },
    /// Width, height and pixels, unless the system could not draw it either.
    Text {
        stage: u32,
        id: u64,
        ascent: f32,
        made: Option<(u32, u32, Vec<u8>)>,
    },
    Wallpaper {
        stage: u32,
        rgba: Option<Vec<u8>>,
    },
    #[cfg(feature = "devlink")]
    Link(crate::devlink::Ask),
}

/// What the app knows about itself when it starts.
pub struct Setup {
    pub java: Java,
    pub files: PathBuf,
    pub cache: PathBuf,
    pub locale: String,
    pub version: String,
    pub device: String,
    /// Changes each time the television is switched on.
    pub boot: i64,
    /// Whether the last run ended in a crash, or might have.
    pub crashed: bool,
    pub art_bytes: usize,
    pub size: (u32, u32),
}

static INBOX: Mutex<Vec<Msg>> = Mutex::new(Vec::new());
static LOOPER: Looper = Looper::new();
static STARTED: OnceLock<()> = OnceLock::new();

pub fn post(msg: Msg) {
    if let Ok(mut inbox) = INBOX.lock() {
        inbox.push(msg);
    }
    LOOPER.wake();
}

/// Starts the drawing thread, once. Called before any window exists, so that the slow parts
/// are already under way while the system is still putting the window together.
pub fn start(setup: Setup) {
    if STARTED.set(()).is_err() {
        return;
    }
    // Before Android 11 the next start cannot ask the system how this one ended, so a crash
    // leaves a note. App.java reads it, and writes the same one for crashes in Java.
    let note = setup.files.join("crashed");
    std::panic::set_hook(Box::new(move |info| {
        ndk::log_error(&format!("Tvio crashed: {info}"));
        let _ = std::fs::write(&note, b"");
    }));
    std::thread::spawn(move || {
        let Some(env) = setup.java.attach(c"tvio-draw") else {
            return ndk::log_error("cannot attach the drawing thread to Java");
        };
        LOOPER.adopt_this_thread();
        ndk::prefer_this_thread();
        Engine::new(setup, env).run();
    });
}

/// Files that let the first picture appear before the system has been asked anything.
struct Files {
    config: PathBuf,
    apps: PathBuf,
    inputs: PathBuf,
    programs: PathBuf,
    plugins: PathBuf,
    plugin_rows: PathBuf,
    /// How many starts in a row did not end well, counting this one until it proves itself.
    starts: PathBuf,
    boot: PathBuf,
}

impl Files {
    fn new(dir: &Path) -> Self {
        let f = |name| dir.join(name);
        Self {
            config: f("config.json"),
            apps: f("apps.tsv"),
            inputs: f("inputs.tsv"),
            programs: f("programs.tsv"),
            plugins: f("plugins.tsv"),
            plugin_rows: f("plugin-rows.tsv"),
            starts: f("starts"),
            boot: f("boot"),
        }
    }
}

/// A launcher that crashes at every start leaves the television without a home screen, so
/// after this many crashes in a row it does without what it saved. First the artwork and
/// the lists of apps, all of which the system can give us again.
const SUSPECT_CACHE: u32 = 2;
/// The user's settings are the last thing to give up.
const SUSPECT_SETTINGS: u32 = 4;
/// Lasting this long after the first picture counts as a good start.
const HEALTHY: f64 = 5.0;

/// One launcher and the GPU objects that belong to it. There is a second one only while a
/// test is running, so that tests never touch the user's own.
pub struct Stage {
    pub launcher: Launcher,
    renderer: Option<Renderer>,
    /// Finished art waiting its turn to go to the GPU.
    arts: VecDeque<(u64, Option<Art>)>,
    pub id: u32,
    /// Pictures and text the workers still owe us.
    pub outstanding: u32,
    pub demo: bool,
    /// The last thing a test asked the system to do, in words.
    #[cfg(feature = "devlink")]
    pub asked: Option<String>,
    #[cfg(feature = "devlink")]
    pub backup: Option<String>,
}

impl Stage {
    pub fn new(launcher: Launcher, id: u32, demo: bool) -> Self {
        Self {
            launcher,
            renderer: None,
            arts: VecDeque::new(),
            id,
            outstanding: 0,
            demo,
            #[cfg(feature = "devlink")]
            asked: None,
            #[cfg(feature = "devlink")]
            backup: None,
        }
    }

    /// Whether everything that was asked for has arrived and been handed to the launcher.
    #[cfg(feature = "devlink")]
    pub fn settled(&self) -> bool {
        self.outstanding == 0 && self.arts.is_empty()
    }
}

pub struct Engine {
    env: Env,
    files: Files,
    jobs: Sender<Job>,
    vsync: Vsync,
    egl: Option<Egl>,
    window: Option<Window>,
    pub stage: Stage,
    /// The user's own launcher, set aside while a test runs.
    pub aside: Option<Stage>,
    pub host: HostInfo,
    pub meter: Meter,
    visible: bool,
    /// Whether the last frame promised another, and when it was due.
    running: bool,
    drawn: f64,
    /// When the first picture was shown.
    ready: Option<f64>,
    healthy: bool,
    /// Opened once the first picture is up, if this is the first start since power-on.
    start_app: Option<String>,
    #[cfg(feature = "devlink")]
    pub waiting: Vec<crate::devlink::Ask>,
}

impl Engine {
    fn new(s: Setup, env: Env) -> Self {
        let started = ndk::now();
        let files = Files::new(&s.files);
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        let jobs = worker::start(s.java, s.cache.join("art"));
        let failed: u32 = if s.crashed { read(&files.starts).trim().parse().unwrap_or(0) } else { 0 };
        // Written here and now: if the next line crashes, this has to have happened.
        let _ = std::fs::write(&files.starts, (failed + 1).to_string());
        let fresh = failed >= SUSPECT_CACHE;
        if fresh {
            ndk::log_error("several crashes in a row: starting without saved artwork and lists");
            let _ = jobs.send(Job::ClearArt);
        }
        if failed >= SUSPECT_SETTINGS {
            ndk::log_error("it kept crashing: using default settings");
            let _ = std::fs::rename(&files.config, files.config.with_extension("bad.json"));
        }
        let cfg = Config::load(&read(&files.config));
        let first_since_boot = read(&files.boot).trim() != s.boot.to_string();
        if first_since_boot {
            let _ = std::fs::write(&files.boot, s.boot.to_string());
        }
        let start_app = cfg.start_app.clone().filter(|k| first_since_boot && !cfg.locked.contains(k));

        let host =
            HostInfo { version: s.version, device: s.device, art_bytes: s.art_bytes, ..HostInfo::default() };
        let mut launcher = Launcher::new(cfg, &s.locale, s.size.0, s.size.1);
        launcher.set_host(host.clone());
        if !fresh {
            launcher.set_apps(started, App::parse(&read(&files.apps)));
            launcher.set_inputs(started, Input::parse(&read(&files.inputs)));
            launcher.set_programs(started, Program::parse(&read(&files.programs)));
            launcher.set_plugins(Plugin::parse(&read(&files.plugins)));
            launcher.set_plugin_rows(started, PluginRow::parse(&read(&files.plugin_rows)));
        }
        let mut e = Self {
            env,
            files,
            jobs,
            vsync: Vsync::new(),
            egl: None,
            window: None,
            stage: Stage::new(launcher, 0, false),
            aside: None,
            host,
            meter: Meter::default(),
            visible: true,
            running: false,
            drawn: 0.0,
            ready: None,
            healthy: false,
            start_app,
            #[cfg(feature = "devlink")]
            waiting: Vec::new(),
        };
        // Lay out the first picture now: this is what sends the workers off to fetch the art
        // it needs from the cache.
        e.stage.launcher.frame(started);
        e.serve();
        e.open_gpu();
        ndk::log(&format!("ready for a window after {:.0} ms", (ndk::now() - started) * 1000.0));
        e
    }

    /// Makes the context and everything in it, for the first time or after a driver reset.
    fn open_gpu(&mut self) {
        self.stage.renderer = None;
        if let Some(a) = &mut self.aside {
            a.renderer = None;
        }
        self.egl = None;
        match Egl::new() {
            Ok(egl) => self.egl = Some(egl),
            Err(e) => return ndk::log_error(&format!("no graphics: {e}")),
        }
        self.open_renderer();
    }

    /// Makes the current stage's renderer if it has none.
    pub fn open_renderer(&mut self) {
        let Some(egl) = self.egl.as_ref().filter(|_| self.stage.renderer.is_none()) else { return };
        // Safety: the context stays current on this thread for as long as `egl` lives, and
        // `open_gpu` drops the renderers first.
        match egl.gl().and_then(|gl| unsafe { Renderer::new(gl) }) {
            Ok(r) => {
                self.host.gpu = r.describe();
                if !self.stage.demo {
                    self.stage.launcher.set_host(self.host.clone());
                }
                self.stage.renderer = Some(r);
            }
            Err(e) => ndk::log_error(&format!("cannot draw: {e}")),
        }
    }

    fn run(mut self) {
        loop {
            let inbox = INBOX.lock().map(|mut i| std::mem::take(&mut *i)).unwrap_or_default();
            for msg in inbox {
                self.receive(msg);
            }
            self.serve();
            #[cfg(feature = "devlink")]
            self.answer();
            if let Some(due) = self.vsync.take() {
                self.draw(due);
                continue;
            }
            self.preload();
            let limit = self.plan();
            if limit != Some(0.0) {
                Looper::wait(limit);
            }
        }
    }

    /// Decides how long to sleep. Zero means there is already more to do.
    fn plan(&mut self) -> Option<f64> {
        let now = ndk::now();
        let checkup = self.ready.filter(|_| !self.healthy).map(|t| (t + HEALTHY - now).max(0.001));
        if !self.can_draw() {
            return checkup;
        }
        let soonest = |t: f64| Some(checkup.map_or(t, |c| c.min(t)));
        match self.stage.launcher.next_frame(now) {
            Next::Now => {
                // When something starts moving, draw at once instead of waiting for the next
                // refresh: the picture is then ready in time for it, not one later.
                let fresh = !self.running && now - self.drawn > self.meter.period();
                if fresh || !self.vsync.request() {
                    self.draw(now);
                    return Some(0.0);
                }
                checkup
            }
            Next::At(t) => soonest((t - now).max(0.001)),
            Next::Idle => checkup,
        }
    }

    fn can_draw(&self) -> bool {
        self.on_screen() && self.stage.renderer.is_some()
    }

    pub fn on_screen(&self) -> bool {
        self.visible && self.egl.as_ref().is_some_and(Egl::attached)
    }

    fn receive(&mut self, msg: Msg) {
        let now = ndk::now();
        // News about the device is for the user's own launcher, even during a test.
        let mine = self.aside.as_mut().unwrap_or(&mut self.stage);
        match msg {
            Msg::Key(k, phase) => {
                self.stage.launcher.key(now, k, phase);
            }
            Msg::Window { window, hz, done } => {
                self.set_window(window, hz);
                let _ = done.send(());
            }
            Msg::Redraw { done } => {
                self.preload();
                if self.can_draw() {
                    self.draw(now);
                }
                let _ = done.send(());
            }
            Msg::Visible(v) => {
                self.visible = v;
                self.running = false;
                if v {
                    mine.launcher.resumed();
                } else {
                    mine.launcher.paused(now);
                    // It got as far as somebody using it to go somewhere else.
                    self.prove_healthy();
                }
            }
            Msg::Online(v) => mine.launcher.set_online(v),
            Msg::Accessible(v) => mine.launcher.set_accessible(v),
            Msg::Apps(tsv) => {
                mine.launcher.set_apps(now, App::parse(&tsv));
                self.remember(self.files.apps.clone(), tsv);
            }
            Msg::Inputs(tsv) => {
                mine.launcher.set_inputs(now, Input::parse(&tsv));
                self.remember(self.files.inputs.clone(), tsv);
            }
            Msg::Programs(tsv) => {
                mine.launcher.set_programs(now, Program::parse(&tsv));
                self.remember(self.files.programs.clone(), tsv);
            }
            Msg::Plugins(tsv) => {
                mine.launcher.set_plugins(Plugin::parse(&tsv));
                self.remember(self.files.plugins.clone(), tsv);
            }
            Msg::PluginRows(tsv) => {
                mine.launcher.set_plugin_rows(now, PluginRow::parse(&tsv));
                self.remember(self.files.plugin_rows.clone(), tsv);
            }
            Msg::Clock(time, date) => mine.launcher.set_clock(&time, &date),
            Msg::Locale(tag) => mine.launcher.set_locale(now, &tag),
            Msg::Device { home, caught, watch, picture_path } => {
                self.host = HostInfo {
                    is_home: home,
                    home_button_caught: caught,
                    watch,
                    picture_path,
                    ..self.host.clone()
                };
                mine.launcher.set_host(self.host.clone());
                mine.launcher.check_home_button(now);
            }
            Msg::NewPicture => mine.launcher.use_picture(now),
            Msg::Trim => mine.launcher.trim(),
            Msg::Saved(path) => mine.launcher.backup_saved(now, path.as_deref()),
            Msg::Restore(json) => mine.launcher.restore(now, json.as_deref()),
            Msg::Failed => mine.launcher.failed(now),
            Msg::Unreadable => mine.launcher.unreadable(now),
            Msg::Art { stage, tile, art } => {
                if let Some(s) = self.delivery(stage) {
                    s.arts.push_back((tile, art));
                }
            }
            Msg::Text { stage, id, ascent, made } => {
                if let (Some(s), Some((w, h, rgba))) = (self.delivery(stage), made) {
                    s.launcher.set_text(id, w, h, ascent, rgba);
                }
            }
            Msg::Wallpaper { stage, rgba } => {
                if let Some(s) = self.delivery(stage) {
                    s.launcher.set_wallpaper(now, rgba);
                }
            }
            #[cfg(feature = "devlink")]
            Msg::Link(ask) => self.link(ask),
        }
    }

    /// Finds who a finished job was for, if they are still around.
    fn delivery(&mut self, id: u32) -> Option<&mut Stage> {
        let s = [Some(&mut self.stage), self.aside.as_mut()].into_iter().flatten().find(|s| s.id == id)?;
        s.outstanding = s.outstanding.saturating_sub(1);
        Some(s)
    }

    fn remember(&self, path: PathBuf, text: String) {
        let _ = self.jobs.send(Job::Save { path, data: text.into_bytes() });
    }

    fn set_window(&mut self, window: Option<Window>, hz: f32) {
        self.running = false;
        if window.is_some() && self.egl.is_none() {
            self.open_gpu();
        }
        let Some(egl) = &mut self.egl else { return };
        // The old window is released only once the GPU has let go of it.
        egl.detach();
        self.window = window;
        let Some(w) = &self.window else { return };
        self.meter.set_refresh_rate(hz);
        // Safety: `self.window` keeps it valid until the next `detach`.
        match unsafe { egl.attach(w.raw()) } {
            Ok((w, h)) => {
                let now = ndk::now();
                self.stage.launcher.resize(now, w, h);
                self.stage.launcher.resumed();
                if let Some(a) = &mut self.aside {
                    a.launcher.resize(now, w, h);
                }
            }
            Err(e) => ndk::log_error(&format!("cannot use the window: {e}")),
        }
    }

    /// Moves finished art to the GPU. While something is moving only a little goes at a
    /// time, so that a burst of new cards never holds up the animation.
    fn preload(&mut self) {
        let now = ndk::now();
        let s = &mut self.stage;
        let Some(r) = &mut s.renderer else { return };
        let count = if s.launcher.moving() { 2 } else { usize::MAX };
        for _ in 0..count {
            let Some((tile, art)) = s.arts.pop_front() else { break };
            s.launcher.set_art(now, tile, art);
        }
        r.apply(s.launcher.take_uploads());
    }

    fn draw(&mut self, due: f64) {
        // Never step back in time: a refresh may be a little older than a frame we drew
        // early.
        let due = due.max(self.drawn);
        if !self.can_draw() {
            self.running = false;
            return;
        }
        let began = ndk::now();
        self.preload();
        let s = &mut self.stage;
        let (Some(r), Some(egl)) = (&mut s.renderer, &self.egl) else { return };
        s.launcher.set_stats(self.meter.stats());
        s.launcher.frame(due);
        r.apply(s.launcher.take_uploads());
        r.draw(s.launcher.current());
        let busy = (ndk::now() - began) as f32 * 1000.0;
        let shown = egl.swap();
        self.running = s.launcher.next_frame(due) == Next::Now;
        self.meter.frame(due, busy, self.running);
        self.drawn = due;
        match shown {
            Ok(()) => self.after_first_frame(),
            Err(Lost::Window) => ndk::log("the window went away"),
            Err(Lost::Context) => {
                ndk::log_error("the graphics driver restarted");
                for s in [Some(&mut self.stage), self.aside.as_mut()].into_iter().flatten() {
                    s.launcher.context_lost();
                }
                self.open_gpu();
                let (window, hz) = (self.window.take(), (1.0 / self.meter.period()) as f32);
                self.set_window(window, hz);
            }
        }
        // Ask for the art and text this frame turned out to need.
        self.serve();
    }

    fn after_first_frame(&mut self) {
        if self.ready.is_none() && !self.stage.demo {
            self.ready = Some(ndk::now());
            self.env.tell(Tell::Ready, "");
            if let Some(app) = self.start_app.take() {
                self.env.tell(Tell::Launch, &app);
            }
        }
    }

    /// This start was a good one, so any crashes before it no longer count.
    fn prove_healthy(&mut self) {
        if self.ready.is_some() && !std::mem::replace(&mut self.healthy, true) {
            let _ = self.jobs.send(Job::Save { path: self.files.starts.clone(), data: b"0".to_vec() });
            let _ = self.jobs.send(Job::Tidy);
        }
    }

    /// Does what the launcher asked for.
    fn serve(&mut self) {
        if self.ready.is_some_and(|t| ndk::now() - t > HEALTHY) {
            self.prove_healthy();
        }
        self.serve_stage();
        // The user's own launcher may still have settings to save while a test runs.
        if let Some(real) = self.aside.take() {
            let test = std::mem::replace(&mut self.stage, real);
            self.serve_stage();
            self.aside = Some(std::mem::replace(&mut self.stage, test));
        }
    }

    fn serve_stage(&mut self) {
        let stage = self.stage.id;
        for e in self.stage.launcher.take_effects() {
            #[cfg(feature = "devlink")]
            let Some(e) = self.pretend(e) else { continue };
            if matches!(e, Effect::NeedArt { .. } | Effect::NeedText { .. } | Effect::NeedWallpaper { .. }) {
                self.stage.outstanding += 1;
            }
            let job = |j| drop(self.jobs.send(j));
            match e {
                Effect::NeedArt { tile, stamp, source, big } => {
                    let metrics = *self.stage.launcher.metrics();
                    let metrics = if big { metrics.for_spotlight() } else { metrics };
                    job(Job::Art { stage, tile, stamp, source, metrics });
                }
                Effect::Plugins(on) => self.env.tell(Tell::Plugins, &on.join("\n")),
                Effect::PluginSetup(package) => self.env.tell(Tell::PluginSetup, &package),
                Effect::NeedText { id, text, px, bold, max_width } => {
                    job(Job::Text { stage, id, text, px, bold, max_width });
                }
                Effect::NeedWallpaper { w, h } => job(Job::Wallpaper { stage, w, h }),
                Effect::Save(json) => {
                    job(Job::Save { path: self.files.config.clone(), data: json.into_bytes() });
                }
                Effect::ClearArt => job(Job::ClearArt),
                Effect::Launch { key } => self.env.tell(Tell::Launch, &key),
                Effect::OpenInput { id } => self.env.tell(Tell::OpenInput, &id),
                Effect::OpenProgram { intent } => self.env.tell(Tell::OpenProgram, &intent),
                Effect::AppInfo { key } => self.env.tell(Tell::AppInfo, &key),
                Effect::Uninstall { key } => self.env.tell(Tell::Uninstall, &key),
                Effect::Backup(json) => self.env.tell(Tell::Backup, &json),
                Effect::Restore => self.env.tell(Tell::Restore, ""),
                Effect::Announce(text) => self.env.tell(Tell::Announce, &text),
                Effect::Open(what) => self.env.tell(
                    match what {
                        System::Settings => Tell::OpenSettings,
                        System::Search => Tell::OpenSearch,
                        System::HomePicker => Tell::OpenHomePicker,
                        System::Accessibility => Tell::OpenAccessibility,
                        System::WatchAccess => Tell::AskWatchAccess,
                    },
                    "",
                ),
            }
        }
    }

    #[cfg(feature = "devlink")]
    pub fn send_job(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Draws the current picture again and reads it back.
    #[cfg(feature = "devlink")]
    pub fn read_screen(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let s = &mut self.stage;
        let r = s.renderer.as_mut()?;
        s.launcher.frame(self.drawn);
        r.apply(s.launcher.take_uploads());
        let (w, h) = (s.launcher.current().width, s.launcher.current().height);
        r.draw(s.launcher.current());
        let px = r.read(w, h);
        // The buffer just used was never shown, so show it: the picture is the same.
        let _ = self.egl.as_ref()?.swap();
        Some((w, h, px))
    }
}
