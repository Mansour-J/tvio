//! Talking to the Java side. Two calls go out, `tell` and `load`; everything coming in is
//! in `lib.rs`.

use crate::ndk;
use jni_sys::{
    JNI_OK, JNI_VERSION_1_6, JNIEnv, JavaVM, JavaVMAttachArgs, jclass, jint, jmethodID, jobject, jstring,
    jvalue,
};
use std::ffi::{CStr, c_void};
use std::ptr::null_mut;

/// Things only the system can do. The numbers are repeated in `Native.java`.
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum Tell {
    Launch = 1,
    OpenInput = 2,
    OpenProgram = 3,
    AppInfo = 4,
    Uninstall = 5,
    OpenSettings = 6,
    OpenSearch = 7,
    OpenHomePicker = 8,
    OpenAccessibility = 9,
    AskWatchAccess = 10,
    Backup = 11,
    Restore = 12,
    Announce = 13,
    /// The first complete picture is on screen.
    Ready = 14,
    /// The plugins the user switched on, one package a line: ask these for rows.
    Plugins = 15,
    /// Open this plugin's own set-up screen.
    PluginSetup = 16,
    OpenHome = 17,
}

/// Pictures Java can make. The numbers are repeated in `Native.java`.
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum Load {
    Banner = 1,
    Icon = 2,
    Poster = 3,
    Text = 4,
    BoldText = 5,
    Wallpaper = 6,
}

/// Calls a JNI function. Every Android that Tvio runs on has JNI 1.6, the version `attach`
/// asks for.
macro_rules! jni {
    ($env:expr, $name:ident $(, $arg:expr)*) => {
        ((**$env).v1_6.$name)($env $(, $arg)*)
    };
}

/// The Java class and its two methods, usable from any thread.
#[derive(Clone, Copy)]
pub struct Java {
    vm: *mut JavaVM,
    class: jclass,
    tell: jmethodID,
    load: jmethodID,
    recycle: jmethodID,
}

// A global reference, method identifiers and the machine itself: none belong to one thread.
unsafe impl Send for Java {}
unsafe impl Sync for Java {}

impl Java {
    /// # Safety
    /// `env` and `class` must come from a native method of `app.tvio.Native`.
    pub unsafe fn new(env: *mut JNIEnv, class: jclass) -> Option<Java> {
        unsafe {
            let mut vm = null_mut();
            if jni!(env, GetJavaVM, &mut vm) != JNI_OK {
                return None;
            }
            let class = jni!(env, NewGlobalRef, class);
            let method =
                |name: &CStr, sig: &CStr| jni!(env, GetStaticMethodID, class, name.as_ptr(), sig.as_ptr());
            let tell = method(c"tell", c"(ILjava/lang/String;)V");
            let load = method(c"load", c"(ILjava/lang/String;II)Landroid/graphics/Bitmap;");
            let bitmap = jni!(env, FindClass, c"android/graphics/Bitmap".as_ptr());
            let recycle = jni!(env, GetMethodID, bitmap, c"recycle".as_ptr(), c"()V".as_ptr());
            jni!(env, DeleteLocalRef, bitmap);
            let ok = ![tell, load, recycle].iter().any(|m| m.is_null());
            ok.then_some(Java { vm, class, tell, load, recycle })
        }
    }

    /// Introduces the calling thread to the Java machine.
    pub fn attach(self, name: &CStr) -> Option<Env> {
        let mut args =
            JavaVMAttachArgs { version: JNI_VERSION_1_6, name: name.as_ptr().cast_mut(), group: null_mut() };
        let mut env: *mut c_void = null_mut();
        let ok = unsafe { ((**self.vm).v1_1.AttachCurrentThread)(self.vm, &mut env, (&raw mut args).cast()) };
        (ok == JNI_OK).then_some(Env { env: env.cast(), java: self })
    }
}

/// The calling thread's connection to Java. Not `Send`, because it only works here.
pub struct Env {
    env: *mut JNIEnv,
    java: Java,
}

impl Env {
    /// Java exceptions must be cleared before anything else can be called. They are bugs in
    /// our own Java code or refusals by the system, so they are logged and survived.
    fn check(&self) {
        unsafe {
            if jni!(self.env, ExceptionCheck) {
                jni!(self.env, ExceptionDescribe);
                jni!(self.env, ExceptionClear);
            }
        }
    }

    pub fn tell(&self, what: Tell, text: &str) {
        unsafe {
            let s = new_string(self.env, text);
            let args = [jvalue { i: what as jint }, jvalue { l: s }];
            jni!(self.env, CallStaticVoidMethodA, self.java.class, self.java.tell, args.as_ptr());
            self.check();
            jni!(self.env, DeleteLocalRef, s);
        }
    }

    /// Has Java make a picture and hands its pixels to `f`.
    pub fn load<T>(
        &self,
        what: Load,
        text: &str,
        (a, b): (u32, u32),
        f: impl FnOnce(u32, u32, usize, &[u8]) -> Option<T>,
    ) -> Option<T> {
        unsafe {
            let s = new_string(self.env, text);
            let args = [
                jvalue { i: what as jint },
                jvalue { l: s },
                jvalue { i: a as jint },
                jvalue { i: b as jint },
            ];
            let bitmap: jobject =
                jni!(self.env, CallStaticObjectMethodA, self.java.class, self.java.load, args.as_ptr());
            self.check();
            jni!(self.env, DeleteLocalRef, s);
            if bitmap.is_null() {
                return None;
            }
            let out = ndk::with_pixels(self.env.cast(), bitmap.cast(), f);
            // Frees the pixels now rather than whenever the garbage collector next runs.
            jni!(self.env, CallVoidMethodA, bitmap, self.java.recycle, std::ptr::null());
            self.check();
            jni!(self.env, DeleteLocalRef, bitmap);
            out
        }
    }
}

unsafe fn new_string(env: *mut JNIEnv, text: &str) -> jstring {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe { jni!(env, NewString, wide.as_ptr(), wide.len() as jint) }
}

/// Copies a Java string. Goes by way of UTF-16, because JNI's own "UTF-8" mangles emoji.
///
/// # Safety
/// `env` and `s` must be valid for the current JNI call.
pub unsafe fn string(env: *mut JNIEnv, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    unsafe {
        let len = jni!(env, GetStringLength, s);
        let mut wide = vec![0u16; len.max(0) as usize];
        jni!(env, GetStringRegion, s, 0, len, wide.as_mut_ptr());
        Some(String::from_utf16_lossy(&wide))
    }
}
