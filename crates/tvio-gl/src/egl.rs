//! Just enough EGL to get a context on Android, with or without a window.

use crate::Gl;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};

type Handle = *mut c_void;

const ALPHA_SIZE: c_int = 0x3021;
const BLUE_SIZE: c_int = 0x3022;
const CONTEXT_CLIENT_VERSION: c_int = 0x3098;
const CONTEXT_LOST: c_int = 0x300E;
const DEPTH_SIZE: c_int = 0x3025;
const EXTENSIONS: c_int = 0x3055;
const GREEN_SIZE: c_int = 0x3023;
const HEIGHT: c_int = 0x3056;
const NATIVE_VISUAL_ID: c_int = 0x302E;
const NONE: c_int = 0x3038;
const OPENGL_ES2_BIT: c_int = 0x0004;
const PBUFFER_BIT: c_int = 0x0001;
const RED_SIZE: c_int = 0x3024;
const RENDERABLE_TYPE: c_int = 0x3040;
const SAMPLES: c_int = 0x3031;
const STENCIL_SIZE: c_int = 0x3026;
const SURFACE_TYPE: c_int = 0x3033;
const WIDTH: c_int = 0x3057;
const WINDOW_BIT: c_int = 0x0004;

const RTLD_NOW: c_int = 2;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglChooseConfig(d: Handle, attribs: *const c_int, out: *mut Handle, max: c_int, n: *mut c_int) -> u32;
    fn eglCreateContext(d: Handle, config: Handle, share: Handle, attribs: *const c_int) -> Handle;
    fn eglCreatePbufferSurface(d: Handle, config: Handle, attribs: *const c_int) -> Handle;
    fn eglCreateWindowSurface(d: Handle, config: Handle, window: Handle, attribs: *const c_int) -> Handle;
    fn eglDestroyContext(d: Handle, c: Handle) -> u32;
    fn eglDestroySurface(d: Handle, s: Handle) -> u32;
    fn eglGetConfigAttrib(d: Handle, config: Handle, attrib: c_int, value: *mut c_int) -> u32;
    fn eglGetDisplay(native: Handle) -> Handle;
    fn eglGetError() -> c_int;
    fn eglInitialize(d: Handle, major: *mut c_int, minor: *mut c_int) -> u32;
    fn eglMakeCurrent(d: Handle, draw: Handle, read: Handle, c: Handle) -> u32;
    fn eglQueryString(d: Handle, name: c_int) -> *const c_char;
    fn eglQuerySurface(d: Handle, s: Handle, attrib: c_int, value: *mut c_int) -> u32;
    fn eglSwapBuffers(d: Handle, s: Handle) -> u32;
}

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_setBuffersGeometry(window: Handle, w: i32, h: i32, format: i32) -> i32;
}

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> Handle;
    fn dlsym(lib: Handle, name: *const c_char) -> Handle;
}

/// Why a frame could not be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The window went away; a new one is on its way.
    Window,
    /// The driver reset. Every texture is gone and the context must be made again.
    Context,
}

/// An ES 2.0 context, current on the thread that made it for as long as it exists.
pub struct Egl {
    display: Handle,
    config: Handle,
    visual: c_int,
    context: Handle,
    /// Something to be current on while there is no window: null if the driver allows that.
    spare: Handle,
    window: Handle,
    library: Handle,
}

fn fail(what: &str) -> String {
    format!("{what} failed: EGL error {:#x}", unsafe { eglGetError() })
}

impl Egl {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let display = eglGetDisplay(null_mut());
            if display.is_null() {
                return Err(fail("eglGetDisplay"));
            }
            if eglInitialize(display, null_mut(), null_mut()) == 0 {
                return Err(fail("eglInitialize"));
            }
            let config = choose(display)?;
            let attribs = [CONTEXT_CLIENT_VERSION, 2, NONE];
            let context = eglCreateContext(display, config, null_mut(), attribs.as_ptr());
            if context.is_null() {
                return Err(fail("eglCreateContext"));
            }
            let extensions = eglQueryString(display, EXTENSIONS);
            let surfaceless = !extensions.is_null()
                && CStr::from_ptr(extensions).to_string_lossy().contains("EGL_KHR_surfaceless_context");
            let mut egl = Self {
                display,
                config,
                visual: get(display, config, NATIVE_VISUAL_ID),
                context,
                spare: null_mut(),
                window: null_mut(),
                library: dlopen(c"libGLESv2.so".as_ptr(), RTLD_NOW),
            };
            if egl.library.is_null() {
                return Err("cannot open libGLESv2.so".into());
            }
            if !surfaceless {
                let tiny = [WIDTH, 1, HEIGHT, 1, NONE];
                egl.spare = eglCreatePbufferSurface(display, config, tiny.as_ptr());
                if egl.spare.is_null() {
                    return Err(fail("eglCreatePbufferSurface"));
                }
            }
            egl.current(egl.spare)?;
            Ok(egl)
        }
    }

    fn current(&self, surface: Handle) -> Result<(), String> {
        match unsafe { eglMakeCurrent(self.display, surface, surface, self.context) } {
            0 => Err(fail("eglMakeCurrent")),
            _ => Ok(()),
        }
    }

    /// Starts drawing to a window, returning its size.
    ///
    /// # Safety
    /// `window` must be a valid `ANativeWindow` until [`Egl::detach`] is called.
    pub unsafe fn attach(&mut self, window: Handle) -> Result<(u32, u32), String> {
        self.detach();
        unsafe {
            // Zero keeps the window's own size. The format must match the configuration, or
            // the system converts every frame.
            ANativeWindow_setBuffersGeometry(window, 0, 0, self.visual);
            let s = eglCreateWindowSurface(self.display, self.config, window, [NONE].as_ptr());
            if s.is_null() {
                return Err(fail("eglCreateWindowSurface"));
            }
            self.window = s;
            self.current(s)?;
            let (mut w, mut h) = (0, 0);
            eglQuerySurface(self.display, s, WIDTH, &mut w);
            eglQuerySurface(self.display, s, HEIGHT, &mut h);
            Ok((w.max(1) as u32, h.max(1) as u32))
        }
    }

    /// Lets go of the window. Textures and shaders stay alive.
    pub fn detach(&mut self) {
        if !self.window.is_null() {
            let _ = self.current(self.spare);
            unsafe { eglDestroySurface(self.display, self.window) };
            self.window = null_mut();
        }
    }

    pub fn attached(&self) -> bool {
        !self.window.is_null()
    }

    /// Shows what has been drawn.
    pub fn swap(&self) -> Result<(), Lost> {
        if unsafe { eglSwapBuffers(self.display, self.window) } != 0 {
            return Ok(());
        }
        match unsafe { eglGetError() } {
            CONTEXT_LOST => Err(Lost::Context),
            _ => Err(Lost::Window),
        }
    }

    /// Looks up an OpenGL function.
    pub fn find(&self, name: &str) -> *const c_void {
        // Before EGL 1.5, eglGetProcAddress need not know the core functions, but the
        // library itself always does.
        let Ok(name) = CString::new(name) else { return null() };
        unsafe { dlsym(self.library, name.as_ptr()) }
    }

    pub fn gl(&self) -> Result<Gl, String> {
        unsafe { Gl::load(&|name| self.find(name)) }
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        self.detach();
        unsafe {
            eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            if !self.spare.is_null() {
                eglDestroySurface(self.display, self.spare);
            }
            eglDestroyContext(self.display, self.context);
            // The display is shared with the rest of the process, so it is left open.
        }
    }
}

unsafe fn get(display: Handle, config: Handle, attrib: c_int) -> c_int {
    let mut v = 0;
    unsafe { eglGetConfigAttrib(display, config, attrib, &mut v) };
    v
}

/// Picks 8-bit colour with nothing extra. No alpha means the system can skip blending the
/// home screen with whatever is behind it; no depth, stencil or multisampling because
/// nothing here uses them.
unsafe fn choose(display: Handle) -> Result<Handle, String> {
    let want = [
        RENDERABLE_TYPE,
        OPENGL_ES2_BIT,
        SURFACE_TYPE,
        WINDOW_BIT | PBUFFER_BIT,
        RED_SIZE,
        8,
        GREEN_SIZE,
        8,
        BLUE_SIZE,
        8,
        NONE,
    ];
    let mut list = [null_mut(); 128];
    let mut n = 0;
    let ok =
        unsafe { eglChooseConfig(display, want.as_ptr(), list.as_mut_ptr(), list.len() as c_int, &mut n) };
    if ok == 0 {
        return Err(fail("eglChooseConfig"));
    }
    let extras = |c: Handle| unsafe {
        // Sorts deep-colour configurations last, then anything with buffers we do not need.
        let deep = get(display, c, RED_SIZE) != 8;
        let unused: c_int =
            [ALPHA_SIZE, DEPTH_SIZE, STENCIL_SIZE, SAMPLES].into_iter().map(|a| get(display, c, a)).sum();
        (deep, unused)
    };
    list[..n.max(0) as usize]
        .iter()
        .copied()
        .min_by_key(|&c| extras(c))
        .ok_or_else(|| "no 8-bit colour configuration".into())
}
