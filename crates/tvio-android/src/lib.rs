//! The native half of the Android app. Java hands over a window, buttons and lists of
//! things to show; everything on screen is drawn from here.

#[cfg(any(target_os = "android", test))]
mod keys;

#[cfg(all(target_os = "android", feature = "devlink"))]
mod devlink;
#[cfg(target_os = "android")]
mod engine;
#[cfg(target_os = "android")]
mod java;
#[cfg(target_os = "android")]
mod ndk;
#[cfg(target_os = "android")]
mod worker;

/// Methods of `app.tvio.Native`. All are called on Java's threads and return quickly,
/// except the two that wait for the drawing thread on purpose.
#[cfg(target_os = "android")]
mod exports {
    use crate::engine::{self, Msg, Setup, post};
    use crate::java::{Java, string};
    use crate::keys;
    use crate::ndk::Window;
    use jni_sys::{JNIEnv, jboolean, jclass, jfloat, jint, jlong, jobject, jstring};
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use tvio_core::{Phase, WatchAccess};

    /// Longest the system's own thread is ever held up. Past five seconds Android would
    /// offer to close the app.
    const PATIENCE: Duration = Duration::from_secs(2);

    /// # Safety
    /// All of these are called by Java with a valid environment and arguments.
    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_start(
        env: *mut JNIEnv,
        class: jclass,
        files: jstring,
        cache: jstring,
        locale: jstring,
        version: jstring,
        device: jstring,
        boot: jlong,
        crashed: jboolean,
        art_bytes: jint,
        width: jint,
        height: jint,
    ) {
        unsafe {
            let text = |s| string(env, s).unwrap_or_default();
            let Some(java) = Java::new(env, class) else {
                return crate::ndk::log_error("Native.java does not match this library");
            };
            engine::start(Setup {
                java,
                files: text(files).into(),
                cache: text(cache).into(),
                locale: text(locale),
                version: text(version),
                device: text(device),
                boot,
                crashed: crashed != 0,
                art_bytes: art_bytes.max(0) as usize,
                size: (width.max(1) as u32, height.max(1) as u32),
            });
            #[cfg(feature = "devlink")]
            crate::devlink::start();
        }
    }

    /// Hands over a window, or takes it back when `surface` is null. Waits until the drawing
    /// thread has really stopped using the old one, because the system destroys it next.
    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_window(
        env: *mut JNIEnv,
        _: jclass,
        surface: jobject,
        hz: jfloat,
    ) {
        let window = match surface.is_null() {
            true => None,
            false => unsafe { Window::from_surface(env.cast(), surface.cast()) },
        };
        let (done, wait) = channel();
        post(Msg::Window { window, hz, done });
        let _ = wait.recv_timeout(PATIENCE);
    }

    /// Returns once a picture is on its way to the screen, so the system never shows an
    /// empty window.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_tvio_Native_redraw(_: *mut JNIEnv, _: jclass) {
        let (done, wait) = channel();
        post(Msg::Redraw { done });
        let _ = wait.recv_timeout(PATIENCE);
    }

    /// Returns whether Tvio uses this button. If not, the system should handle it.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_tvio_Native_key(
        _: *mut JNIEnv,
        _: jclass,
        code: jint,
        up: jboolean,
        repeat: jint,
    ) -> jboolean {
        let Some(key) = keys::button(code) else { return 0 };
        let phase = match (up != 0, repeat) {
            (true, _) => Phase::Up,
            (false, 0) => Phase::Down,
            (false, _) => Phase::Repeat,
        };
        post(Msg::Key(key, phase));
        1
    }

    macro_rules! texts {
        ($($name:ident => $msg:ident),+) => { $(
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $name(env: *mut JNIEnv, _: jclass, text: jstring) {
                if let Some(text) = unsafe { string(env, text) } {
                    post(Msg::$msg(text));
                }
            }
        )+ };
    }
    texts! {
        Java_app_tvio_Native_apps => Apps,
        Java_app_tvio_Native_inputs => Inputs,
        Java_app_tvio_Native_programs => Programs,
        Java_app_tvio_Native_plugins => Plugins,
        Java_app_tvio_Native_pluginRows => PluginRows,
        Java_app_tvio_Native_locale => Locale
    }

    macro_rules! switches {
        ($($name:ident => $msg:ident),+) => { $(
            #[unsafe(no_mangle)]
            pub extern "system" fn $name(_: *mut JNIEnv, _: jclass, on: jboolean) {
                post(Msg::$msg(on != 0));
            }
        )+ };
    }
    switches! {
        Java_app_tvio_Native_visible => Visible,
        Java_app_tvio_Native_online => Online,
        Java_app_tvio_Native_accessible => Accessible
    }

    macro_rules! signals {
        ($($name:ident => $msg:ident),+) => { $(
            #[unsafe(no_mangle)]
            pub extern "system" fn $name(_: *mut JNIEnv, _: jclass) {
                post(Msg::$msg);
            }
        )+ };
    }
    signals! {
        Java_app_tvio_Native_newPicture => NewPicture,
        Java_app_tvio_Native_trim => Trim,
        Java_app_tvio_Native_failed => Failed,
        Java_app_tvio_Native_unreadable => Unreadable
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_clock(
        env: *mut JNIEnv,
        _: jclass,
        time: jstring,
        date: jstring,
    ) {
        let text = |s| unsafe { string(env, s) }.unwrap_or_default();
        post(Msg::Clock(text(time), text(date)));
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_device(
        env: *mut JNIEnv,
        _: jclass,
        home: jboolean,
        caught: jboolean,
        watch: jint,
        picture_path: jstring,
    ) {
        let watch = match watch {
            0 => WatchAccess::Missing,
            1 => WatchAccess::Ask,
            _ => WatchAccess::Granted,
        };
        let picture_path = unsafe { string(env, picture_path) }.unwrap_or_default();
        post(Msg::Device { home: home != 0, caught: caught != 0, watch, picture_path });
    }

    /// Where a backup went, or null if it could not be saved.
    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_saved(env: *mut JNIEnv, _: jclass, path: jstring) {
        post(Msg::Saved(unsafe { string(env, path) }));
    }

    /// The contents of a backup, or null if there is none.
    #[unsafe(no_mangle)]
    pub unsafe extern "system" fn Java_app_tvio_Native_restore(env: *mut JNIEnv, _: jclass, json: jstring) {
        post(Msg::Restore(unsafe { string(env, json) }));
    }
}
