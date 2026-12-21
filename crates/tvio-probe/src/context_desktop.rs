//! A context on a hidden window, which is the only kind Windows and macOS offer.

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, Version};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin_winit::{DisplayBuilder, GlWindow};
use std::ffi::CString;
use tvio_probe::Find;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};

struct Once<'a> {
    run: &'a dyn Fn(Find) -> Result<bool, String>,
    result: Option<Result<bool, String>>,
}

impl ApplicationHandler for Once<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.result.is_none() {
            self.result = Some(open(el, self.run).unwrap_or_else(|e| Err(format!("no OpenGL: {e}"))));
        }
        el.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

type Any = Box<dyn std::error::Error>;

fn open(
    el: &ActiveEventLoop,
    run: &dyn Fn(Find) -> Result<bool, String>,
) -> Result<Result<bool, String>, Any> {
    let hidden = Window::default_attributes().with_visible(false);
    let (window, config) = DisplayBuilder::new().with_window_attributes(Some(hidden)).build(
        el,
        ConfigTemplateBuilder::new(),
        |mut c| c.next().expect("at least one configuration"),
    )?;
    let window = window.ok_or("no window")?;
    let raw = window.window_handle()?.as_raw();
    let display = config.display();
    // ES 2.0 is what televisions run, so prefer it where the desktop driver offers it.
    let context = [ContextApi::Gles(Some(Version::new(2, 0))), ContextApi::OpenGl(Some(Version::new(2, 1)))]
        .into_iter()
        .find_map(|api| {
            let attribs = ContextAttributesBuilder::new().with_context_api(api).build(Some(raw));
            unsafe { display.create_context(&config, &attribs) }.ok()
        })
        .ok_or("the driver offers neither OpenGL ES 2.0 nor OpenGL 2.1")?;
    let surface = unsafe {
        display.create_window_surface(&config, &window.build_surface_attributes(Default::default())?)?
    };
    let _current = context.make_current(&surface)?;
    Ok(run(&|name| CString::new(name).map_or(std::ptr::null(), |n| display.get_proc_address(&n))))
}

pub fn with(run: &dyn Fn(Find) -> Result<bool, String>) -> Result<bool, String> {
    let mut once = Once { run, result: None };
    EventLoop::new().and_then(|el| el.run_app(&mut once)).map_err(|e| format!("no display: {e}"))?;
    once.result.unwrap_or_else(|| Err("the window never opened".into()))
}
