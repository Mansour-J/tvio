//! Lets a computer connected over adb press buttons and look at the screen. Compiled only
//! into development builds; release builds contain none of this.

use crate::engine::{Engine, Msg, Stage, post};
use crate::ndk;
use crate::worker::Job;
use std::ffi::{c_int, c_void};
use std::os::android::net::SocketAddrExt;
use std::os::fd::AsRawFd;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use tvio_core::config::Config;
use tvio_core::{Effect, Launcher, Next, Phase};
use tvio_testkit::demo;
use tvio_testkit::headless::describe;
use tvio_testkit::link::{self, FrameStats, Hello, Reply, Request, json};

pub struct Ask {
    request: Request,
    reply: Sender<Reply>,
}

#[repr(C)]
#[derive(Default)]
struct Credentials {
    pid: i32,
    uid: u32,
    gid: u32,
}

unsafe extern "C" {
    fn getsockopt(fd: c_int, level: c_int, name: c_int, value: *mut c_void, len: *mut u32) -> c_int;
    fn getuid() -> u32;
}

/// Any app can reach this socket, so only adb (root or shell) and we ourselves may use it.
fn allowed(s: &UnixStream) -> bool {
    const SOL_SOCKET: c_int = 1;
    const SO_PEERCRED: c_int = 17;
    let mut c = Credentials { uid: u32::MAX, ..Default::default() };
    let mut len = size_of::<Credentials>() as u32;
    let ok =
        unsafe { getsockopt(s.as_raw_fd(), SOL_SOCKET, SO_PEERCRED, (&raw mut c).cast(), &mut len) == 0 };
    ok && (c.uid == 0 || c.uid == 2000 || c.uid == unsafe { getuid() })
}

pub fn start() {
    std::thread::spawn(|| {
        let listener = SocketAddr::from_abstract_name(link::SOCKET).and_then(|a| UnixListener::bind_addr(&a));
        let listener = match listener {
            Ok(l) => l,
            Err(e) => return ndk::log_error(&format!("no development link: {e}")),
        };
        ndk::log("development build: a computer connected over adb can control this app");
        for stream in listener.incoming().flatten() {
            if !allowed(&stream) {
                continue;
            }
            let _ = link::serve(stream, ask);
            // Whoever was testing has gone, so give the user their own launcher back.
            let _ = ask(Request::Demo(false));
        }
    });
}

/// Puts a request to the drawing thread and waits for its answer.
fn ask(request: Request) -> Reply {
    let (reply, answer) = channel();
    post(Msg::Link(Ask { request, reply }));
    answer.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err("no answer for ten seconds".into()))
}

impl Engine {
    pub fn link(&mut self, a: Ask) {
        let now = ndk::now();
        let launcher = &mut self.stage.launcher;
        let reply = match a.request {
            Request::Hello => {
                let frame = launcher.current();
                json(&Hello {
                    version: self.host.version.clone(),
                    device: self.host.device.clone(),
                    gpu: self.host.gpu.clone(),
                    width: frame.width,
                    height: frame.height,
                    hz: (1.0 / self.meter.period()) as f32,
                    on_screen: self.on_screen(),
                })
            }
            Request::Key(key, phase) => {
                launcher.key(now, key, phase);
                Ok(Vec::new())
            }
            Request::Press { key, hold } => {
                launcher.key(now, key, Phase::Down);
                if hold {
                    launcher.key(now, key, Phase::Repeat);
                }
                launcher.key(now, key, Phase::Up);
                return self.waiting.push(a);
            }
            Request::Demo(on) => {
                self.set_demo(on);
                return self.waiting.push(a);
            }
            // Wait for the picture to be complete before taking it.
            Request::Snap => return self.waiting.push(a),
            Request::View => json(&launcher.view(now)),
            Request::Asked => json(&self.stage.asked.take()),
            Request::Stats => {
                let s = self.meter.stats();
                json(&FrameStats {
                    frames: s.frames,
                    missed: s.missed,
                    typical_ms: s.cpu_ms,
                    worst_ms: s.worst_ms,
                })
            }
            Request::ResetStats => {
                self.meter.reset();
                Ok(Vec::new())
            }
            Request::Config => Ok(launcher.config().save().into_bytes()),
            Request::SetConfig(json) => match Config::parse(&json) {
                Ok(cfg) => {
                    launcher.set_config(now, cfg);
                    Ok(Vec::new())
                }
                Err(e) => Err(format!("not a valid configuration: {e}")),
            },
        };
        let _ = a.reply.send(reply);
    }

    /// Replies to whoever is waiting for the screen to be still, once it is.
    pub fn answer(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        if !self.on_screen() {
            for a in self.waiting.drain(..) {
                let _ = a.reply.send(match a.request {
                    Request::Demo(_) => Ok(Vec::new()),
                    _ => Err("Tvio is not on screen: is the television on, with Tvio in front?".into()),
                });
            }
            return;
        }
        let still = self.stage.settled() && self.stage.launcher.next_frame(ndk::now()) != Next::Now;
        if !still {
            return;
        }
        for a in std::mem::take(&mut self.waiting) {
            let reply = match a.request {
                Request::Snap => self
                    .read_screen()
                    .map(|(w, h, px)| link::pack_picture(w, h, &px))
                    .ok_or_else(|| "nothing to read".into()),
                _ => Ok(Vec::new()),
            };
            let _ = a.reply.send(reply);
        }
    }

    fn set_demo(&mut self, on: bool) {
        // Starting again always gives a fresh launcher, whatever the last test left behind.
        if let Some(real) = self.aside.take() {
            self.stage = real;
            self.stage.launcher.resumed();
        }
        if on {
            let f = self.stage.launcher.current();
            let mut l = Launcher::new(Config::default(), "en", f.width, f.height);
            demo::fill(&mut l, ndk::now());
            let id = self.stage.id.wrapping_add(1 + (ndk::now() * 1000.0) as u32);
            self.aside = Some(std::mem::replace(&mut self.stage, Stage::new(l, id, true)));
            self.open_renderer();
        }
    }

    /// During a test, notes what would have happened instead of doing it.
    pub fn pretend(&mut self, e: Effect) -> Option<Effect> {
        if !self.stage.demo {
            return Some(e);
        }
        let now = ndk::now();
        let stage = &mut self.stage;
        match e {
            Effect::NeedArt { tile, source, big, .. } => {
                let (id, metrics) = (stage.id, *stage.launcher.metrics());
                let metrics = if big { metrics.for_spotlight() } else { metrics };
                stage.outstanding += 1;
                self.send_job(Job::DemoArt { stage: id, tile, source, metrics });
            }
            // The made-up plugin answers at once, as in the headless tests.
            Effect::Plugins(on) => {
                let ours = |r: &tvio_core::model::PluginRow| {
                    on.iter().any(|p| r.source.starts_with(&format!("{p}/")))
                };
                let rows = demo::plugin_rows().into_iter().filter(ours).collect();
                stage.launcher.set_plugin_rows(now, rows);
            }
            Effect::NeedWallpaper { w, h } => {
                stage.launcher.set_wallpaper(now, Some(demo::wallpaper(w, h)));
            }
            Effect::Backup(json) => {
                stage.backup = Some(json);
                stage.launcher.backup_saved(now, Some("tvio-backup.json"));
            }
            Effect::Restore => {
                let json = stage.backup.clone();
                stage.launcher.restore(now, json.as_deref());
            }
            Effect::Save(_) | Effect::ClearArt | Effect::Announce(_) | Effect::NeedText { .. } => {}
            other => stage.asked = Some(describe(&other)),
        }
        None
    }
}
