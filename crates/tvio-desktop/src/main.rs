//! Tvio in a window, with the keyboard as the remote. Same core and same renderer as on a
//! television; only this file is different.

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use std::ffi::CString;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use tvio_core::art::Art;
use tvio_core::config::Config;
use tvio_core::meter::Meter;
use tvio_core::metrics::Metrics;
use tvio_core::text::Fonts;
use tvio_core::{Effect, HostInfo, Key, Launcher, Next, Phase, Source, WatchAccess};
use tvio_gl::{Gl, Renderer};
use tvio_testkit::headless::describe;
use tvio_testkit::{Picture, demo};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as K, KeyCode, NamedKey, PhysicalKey};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Fullscreen, Window, WindowId};

const HELP: &str = "\
Tvio desktop simulator

  --size WxH      window size in pixels (default 1280x720; try 1920x1080 or 3840x2160)
  --apps N        show N made-up apps instead of the usual handful
  --empty         no apps, inputs or programmes at all
  --locale TAG    interface language, such as en-US
  --slow MS       make each card's art take this long to arrive
  --config FILE   load settings from FILE and save changes to it
  --smoke FILE    press a few buttons, save a screenshot to FILE and quit

  Arrows  move             Enter  OK, hold for options     Esc, Backspace  back
  H       home             M      menu                     PgUp, PgDn      two rows
  S       search           O      settings                 0-9 R G Y B     remote buttons
  F3      performance      F5     simulate a GPU reset     F11 full screen, F12 screenshot
";

struct Args {
    size: (u32, u32),
    apps: Option<usize>,
    locale: String,
    slow: Duration,
    config: Option<PathBuf>,
    smoke: Option<PathBuf>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        size: (1280, 720),
        apps: None,
        locale: "en".into(),
        slow: Duration::ZERO,
        config: None,
        smoke: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let number = |v: String| v.parse::<usize>().map_err(|_| format!("{v:?} is not a number"));
        match arg.as_str() {
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("sizes look like 1920x1080")?;
                a.size = (number(w.into())? as u32, number(h.into())? as u32);
            }
            "--apps" => a.apps = Some(number(value()?)?),
            "--empty" => a.apps = Some(0),
            "--locale" => a.locale = value()?,
            "--slow" => a.slow = Duration::from_millis(number(value()?)? as u64),
            "--config" => a.config = Some(value()?.into()),
            "--smoke" => a.smoke = Some(value()?.into()),
            "--help" | "-h" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("did not expect {other:?}\n\n{HELP}")),
        }
    }
    Ok(a)
}

/// Everything that belongs to the window.
struct Screen {
    // Dropped in this order: the renderer needs the context, which needs the window.
    renderer: Renderer,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
}

type Any = Box<dyn std::error::Error>;

impl Screen {
    fn open(el: &ActiveEventLoop, args: &Args) -> Result<Self, Any> {
        let attribs = Window::default_attributes()
            .with_title("Tvio")
            .with_active(args.smoke.is_none())
            .with_inner_size(PhysicalSize::new(args.size.0, args.size.1));
        let (window, config) = DisplayBuilder::new().with_window_attributes(Some(attribs)).build(
            el,
            ConfigTemplateBuilder::new(),
            |mut c| c.next().expect("at least one configuration"),
        )?;
        let window = window.ok_or("no window")?;
        let raw = window.window_handle()?.as_raw();
        let display = config.display();
        // ES 2.0 is what televisions run, so prefer it where the desktop driver offers it.
        let context =
            [ContextApi::Gles(Some(Version::new(2, 0))), ContextApi::OpenGl(Some(Version::new(2, 1)))]
                .into_iter()
                .find_map(|api| {
                    let a = ContextAttributesBuilder::new().with_context_api(api).build(Some(raw));
                    unsafe { display.create_context(&config, &a) }.ok()
                })
                .ok_or("the driver offers neither OpenGL ES 2.0 nor OpenGL 2.1")?;
        let surface = unsafe {
            display.create_window_surface(&config, &window.build_surface_attributes(Default::default())?)?
        };
        let context = context.make_current(&surface)?;
        // Not every driver can wait for the screen; without it the simulator just runs hot.
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        let renderer = Self::renderer(&display)?;
        Ok(Self { renderer, surface, context, window })
    }

    fn renderer(display: &impl GlDisplay) -> Result<Renderer, String> {
        let find = |name: &str| CString::new(name).map_or(std::ptr::null(), |n| display.get_proc_address(&n));
        // Safety: the context stays current on this thread until the renderer is dropped.
        unsafe { Renderer::new(Gl::load(&find)?) }
    }
}

struct Job {
    tile: u64,
    source: String,
    metrics: Metrics,
}

/// Makes artwork on another thread, as the television app does, so that drawing never waits.
fn artist(slow: Duration, wake: EventLoopProxy<()>) -> (Sender<Job>, Receiver<(u64, Art)>) {
    let (jobs, inbox) = channel::<Job>();
    let (done, outbox) = channel();
    std::thread::spawn(move || {
        let mut fonts = Fonts::new();
        for j in inbox {
            std::thread::sleep(slow);
            let art = demo::art(&mut fonts, &j.source, &j.metrics);
            if done.send((j.tile, art)).is_err() || wake.send_event(()).is_err() {
                break;
            }
        }
    });
    (jobs, outbox)
}

struct Sim {
    args: Args,
    launcher: Launcher,
    screen: Option<Screen>,
    jobs: Sender<Job>,
    arts: Receiver<(u64, Art)>,
    backup: Option<String>,
    meter: Meter,
    start: Instant,
    frames: u32,
    result: Result<(), String>,
}

impl Sim {
    fn new(args: Args, wake: EventLoopProxy<()>) -> Self {
        let saved = args.config.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        let cfg = saved.map_or_else(Config::default, |s| Config::load(&s));
        let mut launcher = Launcher::new(cfg, &args.locale, args.size.0, args.size.1);
        match args.apps {
            Some(0) => {}
            Some(n) => launcher.set_apps(0.0, demo::crowd(n)),
            None => launcher.set_apps(0.0, demo::apps()),
        }
        if args.apps != Some(0) {
            launcher.set_programs(0.0, demo::programs());
            launcher.set_inputs(0.0, demo::inputs());
            launcher.set_plugins(demo::plugins());
        }
        let (jobs, arts) = artist(args.slow, wake);
        Self {
            args,
            launcher,
            screen: None,
            jobs,
            arts,
            backup: None,
            meter: Meter::default(),
            start: Instant::now(),
            frames: 0,
            result: Ok(()),
        }
    }

    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Does what the launcher asked for, or says what a television would have done.
    fn serve(&mut self) {
        let now = self.now();
        // A few at a time: uploading many cards at once would hold up the animation.
        for (tile, art) in self.arts.try_iter().take(3) {
            self.launcher.set_art(now, tile, Some(art));
        }
        for e in self.launcher.take_effects() {
            match e {
                Effect::NeedArt { tile, source, big, .. } => {
                    let (Source::App(source) | Source::Poster(source)) = source;
                    let metrics = *self.launcher.metrics();
                    let metrics = if big { metrics.for_spotlight() } else { metrics };
                    let _ = self.jobs.send(Job { tile, source, metrics });
                }
                // The made-up plugin, standing in for an installed one.
                Effect::Plugins(on) => {
                    let ours = |r: &tvio_core::model::PluginRow| {
                        on.iter().any(|p| r.source.starts_with(&format!("{p}/")))
                    };
                    let rows = demo::plugin_rows().into_iter().filter(ours).collect();
                    self.launcher.set_plugin_rows(now, rows);
                }
                Effect::NeedText { text, .. } => println!("no glyphs for {text:?}: a TV would draw it"),
                Effect::NeedWallpaper { w, h } => {
                    self.launcher.set_wallpaper(now, Some(demo::wallpaper(w, h)));
                }
                Effect::Save(json) => {
                    if let Some(p) = &self.args.config
                        && let Err(e) = std::fs::write(p, json)
                    {
                        eprintln!("cannot save {}: {e}", p.display());
                    }
                }
                Effect::Backup(json) => {
                    self.backup = Some(json);
                    self.launcher.backup_saved(now, Some("the simulator's memory"));
                }
                Effect::Restore => {
                    let json = self.backup.clone();
                    self.launcher.restore(now, json.as_deref());
                }
                Effect::ClearArt | Effect::Announce(_) => {}
                other => {
                    let text = describe(&other);
                    println!("{text}");
                    if let Some(s) = &self.screen {
                        s.window.set_title(&format!("Tvio: would {text}"));
                    }
                }
            }
        }
    }

    fn draw(&mut self) -> Result<(), Any> {
        self.serve();
        let now = self.now();
        let began = Instant::now();
        let Some(s) = &mut self.screen else { return Ok(()) };
        self.launcher.set_stats(self.meter.stats());
        self.launcher.frame(now);
        s.renderer.apply(self.launcher.take_uploads());
        s.renderer.draw(self.launcher.current());
        let busy = began.elapsed().as_secs_f32() * 1000.0;
        self.meter.frame(now, busy, self.launcher.next_frame(now) == Next::Now);
        s.surface.swap_buffers(&s.context)?;
        self.frames += 1;
        match s.renderer.error() {
            Some(e) => Err(format!("OpenGL error {e:#x}").into()),
            None => Ok(()),
        }
    }

    fn screenshot(&mut self, path: &Path) -> Result<(), String> {
        let s = self.screen.as_mut().ok_or("no window")?;
        // What is on show has already been handed over, so draw it again to read it back.
        s.renderer.draw(self.launcher.current());
        let (w, h) = (self.launcher.current().width, self.launcher.current().height);
        Picture { w, h, rgba: s.renderer.read(w, h) }.save(path)
    }

    fn key(&mut self, el: &ActiveEventLoop, e: &KeyEvent) {
        let pressed = e.state == ElementState::Pressed;
        if let (K::Named(n), true, false) = (&e.logical_key, pressed, e.repeat) {
            match n {
                NamedKey::F1 => println!("{HELP}"),
                NamedKey::F5 => self.reset_gpu(),
                NamedKey::F11 => {
                    if let Some(s) = &self.screen {
                        let full = s.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                        s.window.set_fullscreen(full);
                    }
                }
                NamedKey::F12 => {
                    let path = PathBuf::from(format!("out/tvio-{}.png", self.frames));
                    match self.screenshot(&path) {
                        Ok(()) => println!("saved {}", path.display()),
                        Err(e) => eprintln!("{e}"),
                    }
                }
                _ => {}
            }
        }
        let Some(key) = button(e.physical_key) else { return };
        let phase = match (pressed, e.repeat) {
            (true, false) => Phase::Down,
            (true, true) => Phase::Repeat,
            (false, _) => Phase::Up,
        };
        self.launcher.key(self.now(), key, phase);
        self.wake(el);
    }

    /// What happens when a television's graphics driver restarts under a running app.
    fn reset_gpu(&mut self) {
        if let Some(s) = &mut self.screen {
            match Screen::renderer(&s.context.display()) {
                Ok(r) => s.renderer = r,
                Err(e) => eprintln!("{e}"),
            }
            self.launcher.context_lost();
        }
    }

    /// Schedules the next frame, or none at all when nothing is moving.
    fn wake(&mut self, el: &ActiveEventLoop) {
        self.serve();
        let now = self.now();
        el.set_control_flow(ControlFlow::Wait);
        match self.launcher.next_frame(now) {
            Next::Now => {
                if let Some(s) = &self.screen {
                    s.window.request_redraw();
                }
            }
            Next::At(t) => {
                el.set_control_flow(ControlFlow::WaitUntil(self.start + Duration::from_secs_f64(t.max(0.0))));
            }
            Next::Idle => {}
        }
    }

    /// A quick self-check: a scripted visit, a GPU reset, then a screenshot.
    fn smoke(&mut self, el: &ActiveEventLoop) {
        const KEYS: [Key; 7] =
            [Key::Down, Key::Right, Key::Right, Key::Settings, Key::Down, Key::Back, Key::Right];
        let Some(path) = self.args.smoke.clone() else { return };
        if self.frames.is_multiple_of(12)
            && let Some(&key) = KEYS.get(self.frames as usize / 12)
        {
            self.launcher.key(self.now(), key, Phase::Down);
            self.launcher.key(self.now(), key, Phase::Up);
        }
        if self.frames == 100 {
            self.reset_gpu();
        }
        if self.frames < 200 {
            // Keep drawing even once it has settled.
            self.launcher.resumed();
            return;
        }
        self.result = self.screenshot(&path);
        let s = self.meter.stats();
        println!("{} frames, {:.2} ms each, {} missed", s.frames, s.cpu_ms, s.missed);
        el.exit();
    }
}

/// Keys by position, so the layout of the keyboard does not matter for the arrows.
fn button(k: PhysicalKey) -> Option<Key> {
    let PhysicalKey::Code(c) = k else { return None };
    Some(match c {
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Key::Ok,
        KeyCode::Escape | KeyCode::Backspace => Key::Back,
        KeyCode::KeyM | KeyCode::ContextMenu => Key::Menu,
        KeyCode::KeyH | KeyCode::Home => Key::Home,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::KeyR => Key::Red,
        KeyCode::KeyG => Key::Green,
        KeyCode::KeyY => Key::Yellow,
        KeyCode::KeyB => Key::Blue,
        KeyCode::KeyS => Key::Search,
        KeyCode::KeyO => Key::Settings,
        KeyCode::F3 => Key::Hud,
        KeyCode::Digit0 | KeyCode::Numpad0 => Key::Digit(0),
        KeyCode::Digit1 | KeyCode::Numpad1 => Key::Digit(1),
        KeyCode::Digit2 | KeyCode::Numpad2 => Key::Digit(2),
        KeyCode::Digit3 | KeyCode::Numpad3 => Key::Digit(3),
        KeyCode::Digit4 | KeyCode::Numpad4 => Key::Digit(4),
        KeyCode::Digit5 | KeyCode::Numpad5 => Key::Digit(5),
        KeyCode::Digit6 | KeyCode::Numpad6 => Key::Digit(6),
        KeyCode::Digit7 | KeyCode::Numpad7 => Key::Digit(7),
        KeyCode::Digit8 | KeyCode::Numpad8 => Key::Digit(8),
        KeyCode::Digit9 | KeyCode::Numpad9 => Key::Digit(9),
        _ => return None,
    })
}

impl ApplicationHandler for Sim {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match Screen::open(el, &self.args) {
            Ok(s) => {
                let gpu = s.renderer.describe();
                println!("{gpu}\nF1 lists the keys");
                self.launcher.set_host(HostInfo {
                    version: format!("Tvio {} (simulator)", env!("CARGO_PKG_VERSION")),
                    device: "This computer".into(),
                    gpu,
                    picture_path: "nowhere: the simulator paints its own".into(),
                    art_bytes: 24 << 20,
                    watch: WatchAccess::Ask,
                    ..HostInfo::default()
                });
                self.launcher.set_clock("19:30", "Thu 4 June");
                if let Some(hz) = s.window.current_monitor().and_then(|m| m.refresh_rate_millihertz()) {
                    self.meter.set_refresh_rate(hz as f32 / 1000.0);
                }
                s.window.request_redraw();
                self.screen = Some(s);
            }
            Err(e) => {
                self.result = Err(format!("cannot open a window: {e}"));
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(PhysicalSize { width, height }) => {
                // A minimised window has no size.
                if let (Some(w), Some(h), Some(s)) =
                    (NonZeroU32::new(width), NonZeroU32::new(height), &self.screen)
                {
                    s.surface.resize(&s.context, w, h);
                    self.launcher.resize(self.start.elapsed().as_secs_f64(), width, height);
                    s.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => self.key(el, &event),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    self.result = Err(format!("cannot draw: {e}"));
                    return el.exit();
                }
                self.smoke(el);
                self.wake(el);
            }
            _ => {}
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, (): ()) {
        self.wake(el);
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: winit::event::StartCause) {
        if matches!(cause, winit::event::StartCause::ResumeTimeReached { .. }) {
            self.wake(el);
        }
    }
}

fn main() -> ExitCode {
    let run = || -> Result<(), String> {
        let args = parse()?;
        let el = EventLoop::new().map_err(|e| format!("no display: {e}"))?;
        let mut sim = Sim::new(args, el.create_proxy());
        el.run_app(&mut sim).map_err(|e| e.to_string())?;
        sim.result
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
