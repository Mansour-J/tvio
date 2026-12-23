//! An OpenGL that draws nothing and writes down everything it is told, one per thread, so
//! that the renderer can be tested on a computer without a graphics card.
#![allow(dead_code)]

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

pub struct State {
    pub calls: Vec<String>,
    next: c_uint,
    /// Handed out one at a time by `glGetError`, then 0.
    pub errors: Vec<c_uint>,
    pub compiles: bool,
    pub links: bool,
    pub framebuffer: c_uint,
    /// Says nothing about itself.
    pub silent: bool,
    /// A function it does not have.
    pub lacks: &'static str,
    /// Textures, buffers and framebuffers made and not yet deleted.
    pub alive: i32,
}

impl State {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            next: 0,
            errors: Vec::new(),
            compiles: true,
            links: true,
            framebuffer: 0x8CD5,
            silent: false,
            lacks: "",
            alive: 0,
        }
    }
}

thread_local!(static GL: RefCell<State> = RefCell::new(State::new()));

pub fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    GL.with(|s| f(&mut s.borrow_mut()))
}

/// What has been called since the last time, as `glName arguments`.
pub fn calls() -> Vec<String> {
    with(|s| std::mem::take(&mut s.calls))
}

fn note(call: String) {
    with(|s| s.calls.push(call));
}

macro_rules! plain {
    ($($name:ident($($a:ident: $t:ty),*);)+) => {
        $(extern "system" fn $name($($a: $t),*) {
            let args: Vec<String> = vec![$(format!("{:?}", $a)),*];
            note(format!("{} {}", stringify!($name), args.join(" ")));
        })+

        fn simple(name: &str) -> *const c_void {
            match name {
                $(stringify!($name) => $name as *const c_void,)+
                _ => std::ptr::null(),
            }
        }
    };
}

#[allow(non_snake_case)]
mod functions {
    use super::*;

    plain! {
        glActiveTexture(a: c_uint);
        glAttachShader(a: c_uint, b: c_uint);
        glBindAttribLocation(a: c_uint, b: c_uint, c: *const c_char);
        glBindBuffer(a: c_uint, b: c_uint);
        glBindFramebuffer(a: c_uint, b: c_uint);
        glBindTexture(a: c_uint, b: c_uint);
        glBlendFunc(a: c_uint, b: c_uint);
        glBufferData(a: c_uint, b: isize, c: *const c_void, d: c_uint);
        glClear(a: c_uint);
        glClearColor(a: f32, b: f32, c: f32, d: f32);
        glCompileShader(a: c_uint);
        glDeleteProgram(a: c_uint);
        glDeleteShader(a: c_uint);
        glDisable(a: c_uint);
        glDrawElements(a: c_uint, b: c_int, c: c_uint, d: *const c_void);
        glEnable(a: c_uint);
        glEnableVertexAttribArray(a: c_uint);
        glFinish();
        glFramebufferTexture2D(a: c_uint, b: c_uint, c: c_uint, d: c_uint, e: c_int);
        glLinkProgram(a: c_uint);
        glPixelStorei(a: c_uint, b: c_int);
        glShaderSource(a: c_uint, b: c_int, c: *const *const c_char, d: *const c_int);
        glTexImage2D(a: c_uint, b: c_int, c: c_int, d: c_int, e: c_int, f: c_int, g: c_uint, h: c_uint, i: *const c_void);
        glTexParameteri(a: c_uint, b: c_uint, c: c_int);
        glTexSubImage2D(a: c_uint, b: c_int, c: c_int, d: c_int, e: c_int, f: c_int, g: c_uint, h: c_uint, i: *const c_void);
        glUniform1i(a: c_int, b: c_int);
        glUniform1f(a: c_int, b: f32);
        glUniform4f(a: c_int, b: f32, c: f32, d: f32, e: f32);
        glUseProgram(a: c_uint);
        glVertexAttribPointer(a: c_uint, b: c_int, c: c_uint, d: u8, e: c_int, f: *const c_void);
        glViewport(a: c_int, b: c_int, c: c_int, d: c_int);
    }

    fn name() -> c_uint {
        with(|s| {
            s.next += 1;
            s.next
        })
    }

    extern "system" fn made() -> c_uint {
        name()
    }

    extern "system" fn made_shader(_: c_uint) -> c_uint {
        name()
    }

    extern "system" fn generated(n: c_int, out: *mut c_uint) {
        with(|s| s.alive += n);
        (0..n as usize).for_each(|i| unsafe { *out.add(i) = name() });
    }

    extern "system" fn deleted(n: c_int, names: *const c_uint) {
        with(|s| s.alive -= n);
        let names = unsafe { std::slice::from_raw_parts(names, n as usize) };
        note(format!("deleted {names:?}"));
    }

    extern "system" fn status(_: c_uint) -> c_uint {
        with(|s| s.framebuffer)
    }

    extern "system" fn error() -> c_uint {
        with(|s| if s.errors.is_empty() { 0 } else { s.errors.remove(0) })
    }

    extern "system" fn integer(_: c_uint, out: *mut c_int) {
        unsafe { *out = 4096 };
    }

    extern "system" fn compiled(_: c_uint, _: c_uint, ok: *mut c_int) {
        unsafe { *ok = with(|s| s.compiles) as c_int };
    }

    extern "system" fn linked(_: c_uint, _: c_uint, ok: *mut c_int) {
        unsafe { *ok = with(|s| s.links) as c_int };
    }

    extern "system" fn why(_: c_uint, _: c_int, len: *mut c_int, out: *mut c_char) {
        let text = b"line 1: no";
        unsafe {
            out.copy_from(text.as_ptr().cast(), text.len());
            *len = text.len() as c_int;
        }
    }

    extern "system" fn string(what: c_uint) -> *const c_char {
        let text: &CStr = if what == 0x1F01 { c"Made-up chip" } else { c"ES 2.0" };
        if with(|s| s.silent) { std::ptr::null() } else { text.as_ptr() }
    }

    extern "system" fn uniform(_: c_uint, _: *const c_char) -> c_int {
        name() as c_int
    }

    /// Each line of the picture is filled with its number, counted from the bottom.
    extern "system" fn pixels(
        _: c_int,
        _: c_int,
        w: c_int,
        h: c_int,
        _: c_uint,
        _: c_uint,
        out: *mut c_void,
    ) {
        for y in 0..h as usize {
            let line = w as usize * 4;
            unsafe { out.cast::<u8>().add(y * line).write_bytes(y as u8, line) };
        }
    }

    pub fn find(name: &str) -> *const c_void {
        if with(|s| s.lacks == name) {
            return std::ptr::null();
        }
        match name {
            "glCreateProgram" => made as *const c_void,
            "glCreateShader" => made_shader as *const c_void,
            "glGenBuffers" | "glGenTextures" | "glGenFramebuffers" => generated as *const c_void,
            "glDeleteBuffers" | "glDeleteTextures" | "glDeleteFramebuffers" => deleted as *const c_void,
            "glCheckFramebufferStatus" => status as *const c_void,
            "glGetError" => error as *const c_void,
            "glGetIntegerv" => integer as *const c_void,
            "glGetShaderiv" => compiled as *const c_void,
            "glGetProgramiv" => linked as *const c_void,
            "glGetShaderInfoLog" | "glGetProgramInfoLog" => why as *const c_void,
            "glGetString" => string as *const c_void,
            "glGetUniformLocation" => uniform as *const c_void,
            "glReadPixels" => pixels as *const c_void,
            other => simple(other),
        }
    }
}

pub use functions::find;
