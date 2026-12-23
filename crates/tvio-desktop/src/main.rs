//! Tvio in a window, with the keyboard as the remote. Same core and same renderer as on a
//! television; only this program is different. This file is the window; `sim.rs` is the rest.

mod sim;

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use sim::{Args, HELP, Tv, Visit, button, phase};
use std::ffi::CString;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use tvio_core::Next;
use tvio_core::meter::Meter;
use tvio_gl::{Gl, Renderer};
use tvio_testkit::Picture;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as K, NamedKey};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Fullscreen, Window, WindowId};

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

struct Sim {
    args: Args,
    tv: Tv,
    screen: Option<Screen>,
    meter: Meter,
    start: Instant,
    frames: u32,
    result: Result<(), String>,
}

impl Sim {
    fn new(args: Args, wake: EventLoopProxy<()>) -> Self {
        let tv = Tv::new(&args, move || wake.send_event(()).is_ok());
        Self {
            args,
            tv,
            screen: None,
            meter: Meter::default(),
            start: Instant::now(),
            frames: 0,
            result: Ok(()),
        }
    }

    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn serve(&mut self) {
        let now = self.now();
        for text in self.tv.serve(now) {
            println!("{text}");
            if let Some(s) = &self.screen {
                s.window.set_title(&format!("Tvio: would {text}"));
            }
        }
    }

    fn draw(&mut self) -> Result<(), Any> {
        self.serve();
        let now = self.now();
        let began = Instant::now();
        let Some(s) = &mut self.screen else { return Ok(()) };
        self.tv.launcher.set_stats(self.meter.stats());
        self.tv.launcher.frame(now);
        s.renderer.apply(self.tv.launcher.take_uploads());
        s.renderer.draw(self.tv.launcher.current());
        let busy = began.elapsed().as_secs_f32() * 1000.0;
        self.meter.frame(now, busy, self.tv.launcher.next_frame(now) == Next::Now);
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
        s.renderer.draw(self.tv.launcher.current());
        let (w, h) = (self.tv.launcher.current().width, self.tv.launcher.current().height);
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
        self.tv.launcher.key(self.now(), key, phase(pressed, e.repeat));
        self.wake(el);
    }

    /// What happens when a television's graphics driver restarts under a running app.
    fn reset_gpu(&mut self) {
        if let Some(s) = &mut self.screen {
            match Screen::renderer(&s.context.display()) {
                Ok(r) => s.renderer = r,
                Err(e) => eprintln!("{e}"),
            }
            self.tv.launcher.context_lost();
        }
    }

    /// Schedules the next frame, or none at all when nothing is moving.
    fn wake(&mut self, el: &ActiveEventLoop) {
        self.serve();
        let now = self.now();
        el.set_control_flow(ControlFlow::Wait);
        match self.tv.launcher.next_frame(now) {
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
        let Some(path) = self.args.smoke.clone() else { return };
        match self.tv.visit(self.now(), self.frames) {
            Visit::On => return,
            Visit::Reset => return self.reset_gpu(),
            Visit::Over => {}
        }
        self.result = self.screenshot(&path);
        let s = self.meter.stats();
        println!("{} frames, {:.2} ms each, {} missed", s.frames, s.cpu_ms, s.missed);
        el.exit();
    }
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
                self.tv.greet(gpu);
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
                    self.tv.launcher.resize(self.start.elapsed().as_secs_f64(), width, height);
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
        let Some(args) = sim::parse(std::env::args().skip(1))? else {
            print!("{HELP}");
            return Ok(());
        };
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
