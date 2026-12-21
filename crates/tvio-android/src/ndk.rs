//! The handful of system calls Tvio makes, and safe wrappers for them.

use std::ffi::{CString, c_char, c_int, c_long, c_void};
use std::sync::atomic::{AtomicPtr, Ordering};

type Ptr = *mut c_void;

#[link(name = "android")]
unsafe extern "C" {
    fn ALooper_prepare(opts: c_int) -> Ptr;
    fn ALooper_acquire(looper: Ptr);
    fn ALooper_wake(looper: Ptr);
    fn ALooper_pollOnce(timeout_ms: c_int, fd: *mut c_int, events: *mut c_int, data: *mut Ptr) -> c_int;
    fn ANativeWindow_fromSurface(env: Ptr, surface: Ptr) -> Ptr;
    fn ANativeWindow_release(window: Ptr);
}

#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AndroidBitmap_getInfo(env: Ptr, bitmap: Ptr, info: *mut BitmapInfo) -> c_int;
    fn AndroidBitmap_lockPixels(env: Ptr, bitmap: Ptr, pixels: *mut Ptr) -> c_int;
    fn AndroidBitmap_unlockPixels(env: Ptr, bitmap: Ptr) -> c_int;
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> Ptr;
    fn dlsym(library: Ptr, name: *const c_char) -> Ptr;
}

unsafe extern "C" {
    fn clock_gettime(clock: c_int, out: *mut Timespec) -> c_int;
    fn setpriority(which: c_int, who: u32, nice: c_int) -> c_int;
}

#[repr(C)]
struct Timespec {
    seconds: c_long,
    nanos: c_long,
}

#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

const CLOCK_MONOTONIC: c_int = 1;
const RTLD_NOW: c_int = 2;
const RGBA_8888: i32 = 1;

pub fn log(text: &str) {
    write_log(4, text);
}

pub fn log_error(text: &str) {
    write_log(6, text);
}

fn write_log(priority: c_int, text: &str) {
    for line in text.lines() {
        if let Ok(line) = CString::new(line) {
            unsafe { __android_log_write(priority, c"tvio".as_ptr(), line.as_ptr()) };
        }
    }
}

fn nanos() -> i64 {
    let mut t = Timespec { seconds: 0, nanos: 0 };
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut t) };
    #[allow(clippy::unnecessary_cast, reason = "c_long is 32 bits on some of our targets")]
    let (s, n) = (t.seconds as i64, t.nanos as i64);
    s * 1_000_000_000 + n
}

/// Seconds on the clock that screen refresh times are given in.
pub fn now() -> f64 {
    nanos() as f64 * 1e-9
}

/// Lets this thread run ahead of background work. Same level the system gives its own
/// drawing threads.
pub fn prefer_this_thread() {
    unsafe { setpriority(0, 0, -8) };
}

/// This thread's event loop, which other threads can wake.
pub struct Looper(AtomicPtr<c_void>);

impl Looper {
    pub const fn new() -> Self {
        Self(AtomicPtr::new(std::ptr::null_mut()))
    }

    /// Makes the calling thread the one that [`Looper::wake`] wakes.
    pub fn adopt_this_thread(&self) {
        unsafe {
            let l = ALooper_prepare(0);
            ALooper_acquire(l);
            self.0.store(l, Ordering::Release);
        }
    }

    pub fn wake(&self) {
        let l = self.0.load(Ordering::Acquire);
        if !l.is_null() {
            unsafe { ALooper_wake(l) };
        }
    }

    /// Sleeps until woken, a screen refresh arrives or the time is up. With no limit the
    /// thread uses no power at all.
    pub fn wait(limit: Option<f64>) {
        let ms = limit.map_or(-1, |s| (s.clamp(0.0, 3600.0) * 1000.0).ceil() as c_int);
        let none = std::ptr::null_mut();
        unsafe { ALooper_pollOnce(ms, none, none.cast(), none.cast()) };
    }
}

type Post64 = unsafe extern "C" fn(Ptr, unsafe extern "C" fn(i64, Ptr), Ptr);
type PostLong = unsafe extern "C" fn(Ptr, unsafe extern "C" fn(c_long, Ptr), Ptr);

enum Poster {
    /// Android 10 and later.
    Full(Post64),
    /// Android 7 to 9. The time is cut down to 32 bits on 32-bit devices.
    Short(PostLong),
}

/// Tells the drawing thread when the screen is about to refresh.
pub struct Vsync {
    source: Option<(Ptr, Poster)>,
    /// Time of a refresh that has arrived and not yet been used, in nanoseconds.
    arrived: Box<Option<i64>>,
    waiting: bool,
}

unsafe extern "C" fn on_refresh(time: i64, out: Ptr) {
    unsafe { *out.cast::<Option<i64>>() = Some(time) };
}

unsafe extern "C" fn on_refresh_short(time: c_long, out: Ptr) {
    #[allow(clippy::unnecessary_cast, reason = "c_long is 32 bits on some of our targets")]
    let time = if size_of::<c_long>() == 8 { time as i64 } else { widen(nanos(), time as u32) };
    unsafe { *out.cast::<Option<i64>>() = Some(time) };
}

/// Restores the top half of a recent time from the current one.
fn widen(now: i64, low: u32) -> i64 {
    let full = (now & !0xffff_ffff) | low as i64;
    if full > now { full - (1 << 32) } else { full }
}

impl Vsync {
    /// Call on the thread whose looper should be told.
    pub fn new() -> Self {
        let source = unsafe {
            let lib = dlopen(c"libandroid.so".as_ptr(), RTLD_NOW);
            let get = dlsym(lib, c"AChoreographer_getInstance".as_ptr());
            let full = dlsym(lib, c"AChoreographer_postFrameCallback64".as_ptr());
            let short = dlsym(lib, c"AChoreographer_postFrameCallback".as_ptr());
            let poster = if !full.is_null() {
                Some(Poster::Full(std::mem::transmute::<Ptr, Post64>(full)))
            } else if !short.is_null() {
                Some(Poster::Short(std::mem::transmute::<Ptr, PostLong>(short)))
            } else {
                None
            };
            poster.filter(|_| !get.is_null()).and_then(|p| {
                let instance = std::mem::transmute::<Ptr, unsafe extern "C" fn() -> Ptr>(get)();
                (!instance.is_null()).then_some((instance, p))
            })
        };
        Self { source, arrived: Box::new(None), waiting: false }
    }

    /// Asks to be woken at the next refresh. Before Android 7 there is no way to ask, so
    /// this returns `false` and drawing is paced by waiting for a free buffer instead.
    pub fn request(&mut self) -> bool {
        let Some((instance, poster)) = &self.source else { return false };
        if !self.waiting {
            self.waiting = true;
            let out: *mut Option<i64> = &mut *self.arrived;
            unsafe {
                match poster {
                    Poster::Full(f) => f(*instance, on_refresh, out.cast()),
                    Poster::Short(f) => f(*instance, on_refresh_short, out.cast()),
                }
            }
        }
        true
    }

    /// The time of a refresh that has arrived since the last call.
    pub fn take(&mut self) -> Option<f64> {
        let t = self.arrived.take()?;
        self.waiting = false;
        Some(t as f64 * 1e-9)
    }
}

/// A window to draw in. Holds a reference, so it stays valid until dropped.
pub struct Window(Ptr);

// A window handle may be used from any thread, one at a time.
unsafe impl Send for Window {}

impl Window {
    /// # Safety
    /// `env` and `surface` must be valid for the current JNI call.
    pub unsafe fn from_surface(env: Ptr, surface: Ptr) -> Option<Window> {
        let w = unsafe { ANativeWindow_fromSurface(env, surface) };
        (!w.is_null()).then_some(Window(w))
    }

    pub fn raw(&self) -> Ptr {
        self.0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { ANativeWindow_release(self.0) };
    }
}

/// Runs `f` on a bitmap's pixels: width, height, bytes per row, data.
///
/// # Safety
/// `env` and `bitmap` must be valid for the current thread.
pub unsafe fn with_pixels<T>(
    env: Ptr,
    bitmap: Ptr,
    f: impl FnOnce(u32, u32, usize, &[u8]) -> Option<T>,
) -> Option<T> {
    let mut info = BitmapInfo::default();
    let mut px = std::ptr::null_mut();
    unsafe {
        if AndroidBitmap_getInfo(env, bitmap, &mut info) != 0 || info.format != RGBA_8888 {
            return None;
        }
        if AndroidBitmap_lockPixels(env, bitmap, &mut px) != 0 || px.is_null() {
            return None;
        }
        let stride = info.stride as usize;
        let data = std::slice::from_raw_parts(px.cast::<u8>(), stride * info.height as usize);
        let out = f(info.width, info.height, stride, data);
        AndroidBitmap_unlockPixels(env, bitmap);
        out
    }
}
