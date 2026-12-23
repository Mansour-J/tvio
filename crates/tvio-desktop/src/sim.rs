//! Everything about the simulator that needs no window: what was asked for on the command
//! line, which key is which button, and a made-up television to run the launcher on.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use tvio_core::art::Art;
use tvio_core::config::Config;
use tvio_core::metrics::Metrics;
use tvio_core::text::Fonts;
use tvio_core::{Effect, HostInfo, Key, Launcher, Phase, Source, WatchAccess};
use tvio_testkit::demo;
use tvio_testkit::headless::describe;
use winit::keyboard::{KeyCode, PhysicalKey};

pub const HELP: &str = "\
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

#[derive(Debug)]
pub struct Args {
    pub size: (u32, u32),
    pub apps: Option<usize>,
    pub locale: String,
    pub slow: Duration,
    pub config: Option<PathBuf>,
    pub smoke: Option<PathBuf>,
}

/// What was asked for on the command line, or `None` when that was help.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args {
        size: (1280, 720),
        apps: None,
        locale: "en".into(),
        slow: Duration::ZERO,
        config: None,
        smoke: None,
    };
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
            "--help" | "-h" => return Ok(None),
            other => return Err(format!("did not expect {other:?}\n\n{HELP}")),
        }
    }
    Ok(Some(a))
}

struct Job {
    tile: u64,
    source: String,
    metrics: Metrics,
}

/// Makes artwork on another thread, as the television app does, so that drawing never waits.
/// `wake` says there is something to collect, and answers whether anyone still listens.
fn artist(slow: Duration, wake: impl Fn() -> bool + Send + 'static) -> (Sender<Job>, Receiver<(u64, Art)>) {
    let (jobs, inbox) = channel::<Job>();
    let (done, outbox) = channel();
    std::thread::spawn(move || {
        let mut fonts = Fonts::new();
        for j in inbox {
            std::thread::sleep(slow);
            let art = demo::art(&mut fonts, &j.source, &j.metrics);
            if done.send((j.tile, art)).is_err() || !wake() {
                break;
            }
        }
    });
    (jobs, outbox)
}

/// The launcher, and what stands in for a television around it.
pub struct Tv {
    pub launcher: Launcher,
    jobs: Sender<Job>,
    arts: Receiver<(u64, Art)>,
    backup: Option<String>,
    config: Option<PathBuf>,
}

/// Where a scripted visit has got to.
#[derive(Debug, PartialEq)]
pub enum Visit {
    On,
    /// Time to pretend that the graphics driver restarted.
    Reset,
    Over,
}

impl Tv {
    pub fn new(args: &Args, wake: impl Fn() -> bool + Send + 'static) -> Self {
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
        Self { launcher, jobs, arts, backup: None, config: args.config.clone() }
    }

    /// Tells the launcher where it is running.
    pub fn greet(&mut self, gpu: String) {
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
    }

    /// Does what the launcher asked for, and returns what only a television could do, in words.
    pub fn serve(&mut self, now: f64) -> Vec<String> {
        let mut said = Vec::new();
        // A few at a time: uploading many cards at once would hold up the animation.
        for (tile, art) in self.arts.try_iter().take(3) {
            self.launcher.set_art(now, tile, Some(art));
        }
        for e in self.launcher.take_effects() {
            match e {
                Effect::NeedArt { tile, source, kind, .. } => {
                    let (Source::App(source) | Source::Poster(source)) = source;
                    let metrics = self.launcher.metrics().for_art(kind);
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
                Effect::NeedText { text, .. } => {
                    said.push(format!("draw {text:?}, which has no glyphs here"))
                }
                Effect::NeedWallpaper { w, h } => {
                    self.launcher.set_wallpaper(now, Some(demo::wallpaper(w, h)));
                }
                Effect::Save(json) => {
                    if let Some(p) = &self.config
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
                other => said.push(describe(&other)),
            }
        }
        said
    }

    /// One frame of the scripted visit that `--smoke` makes.
    pub fn visit(&mut self, now: f64, frames: u32) -> Visit {
        const KEYS: [Key; 7] =
            [Key::Down, Key::Right, Key::Right, Key::Settings, Key::Down, Key::Back, Key::Right];
        if frames.is_multiple_of(12)
            && let Some(&key) = KEYS.get(frames as usize / 12)
        {
            self.launcher.key(now, key, Phase::Down);
            self.launcher.key(now, key, Phase::Up);
        }
        if frames >= 200 {
            return Visit::Over;
        }
        // Keep drawing even once it has settled.
        self.launcher.resumed();
        if frames == 100 { Visit::Reset } else { Visit::On }
    }
}

pub fn phase(pressed: bool, repeat: bool) -> Phase {
    match (pressed, repeat) {
        (true, false) => Phase::Down,
        (true, true) => Phase::Repeat,
        (false, _) => Phase::Up,
    }
}

/// Keys by position, so the layout of the keyboard does not matter for the arrows.
pub fn button(k: PhysicalKey) -> Option<Key> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use tvio_core::Next;

    fn args(line: &str) -> Result<Option<Args>, String> {
        parse(line.split_whitespace().map(String::from))
    }

    fn tv(line: &str) -> Tv {
        Tv::new(&args(line).unwrap().unwrap(), || true)
    }

    fn press(tv: &mut Tv, now: f64, key: Key) -> Vec<String> {
        tv.launcher.key(now, key, Phase::Down);
        tv.launcher.key(now, key, Phase::Up);
        tv.serve(now)
    }

    #[test]
    fn the_command_line_is_understood() {
        let a = args("--size 640x360 --apps 9 --locale de --slow 20 --config c.json --smoke s.png");
        let a = a.unwrap().unwrap();
        assert_eq!((a.size, a.apps, a.locale.as_str()), ((640, 360), Some(9), "de"));
        assert_eq!((a.slow, a.config), (Duration::from_millis(20), Some("c.json".into())));
        assert_eq!(a.smoke, Some("s.png".into()));
        assert_eq!(args("--empty").unwrap().unwrap().apps, Some(0));
        assert!(args("--help").unwrap().is_none());
        for (line, why) in [
            ("--size big", "sizes look like"),
            ("--apps few", "\"few\" is not a number"),
            ("--slow", "--slow needs a value"),
            ("--fast", "did not expect \"--fast\""),
        ] {
            assert!(args(line).unwrap_err().contains(why), "{line}");
        }
    }

    #[test]
    fn every_button_has_a_key() {
        use KeyCode::*;
        let key = |c| button(PhysicalKey::Code(c));
        let named = [
            (ArrowUp, Key::Up),
            (ArrowDown, Key::Down),
            (ArrowLeft, Key::Left),
            (ArrowRight, Key::Right),
            (Enter, Key::Ok),
            (Escape, Key::Back),
            (KeyM, Key::Menu),
            (KeyH, Key::Home),
            (PageUp, Key::PageUp),
            (PageDown, Key::PageDown),
            (KeyR, Key::Red),
            (KeyG, Key::Green),
            (KeyY, Key::Yellow),
            (KeyB, Key::Blue),
            (KeyS, Key::Search),
            (KeyO, Key::Settings),
            (F3, Key::Hud),
        ];
        named.into_iter().for_each(|(c, k)| assert_eq!(key(c), Some(k)));
        let digits = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
        (0u8..).zip(digits).for_each(|(n, c)| assert_eq!(key(c), Some(Key::Digit(n))));
        assert_eq!(key(KeyQ), None);
        let odd = PhysicalKey::Unidentified(winit::keyboard::NativeKeyCode::Unidentified);
        assert_eq!(button(odd), None);
        assert_eq!(
            [phase(true, false), phase(true, true), phase(false, false)],
            [Phase::Down, Phase::Repeat, Phase::Up]
        );
    }

    #[test]
    fn art_arrives_from_the_other_thread() {
        let mut tv = tv("--size 640x360");
        tv.greet("Test".into());
        let began = Instant::now();
        let mut now = 0.0;
        while tv.launcher.view(now).art < 4 {
            assert!(began.elapsed() < Duration::from_secs(20), "no art came");
            now += 1.0 / 60.0;
            tv.launcher.frame(now);
            assert!(tv.serve(now).is_empty());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn nobody_listening_ends_the_artist() {
        let (jobs, arts) = artist(Duration::ZERO, || false);
        let metrics = *tv("--empty").launcher.metrics();
        let _ = jobs.send(Job { tile: 1, source: "demo.lantern/.Main".into(), metrics });
        assert_eq!(arts.recv().unwrap().0, 1);
        assert!(arts.recv().is_err(), "the thread is still there");
    }

    #[test]
    fn what_only_a_television_could_do_is_said() {
        let mut tv = tv("--apps 3");
        assert_eq!(press(&mut tv, 0.1, Key::Search), ["open search"]);
        tv.launcher.set_programs(0.1, Vec::new());
        tv.launcher.set_inputs(0.1, Vec::new());
        assert_eq!(press(&mut tv, 0.2, Key::Ok), ["launch crowd0"]);
        let app =
            tvio_core::model::App { label: "\u{30c6}\u{30ec}\u{30d3}".into(), ..demo::apps()[0].clone() };
        tv.launcher.set_apps(0.3, vec![app]);
        tv.launcher.frame(0.3);
        assert!(tv.serve(0.3).iter().any(|t| t.starts_with("draw ")));
    }

    #[test]
    fn settings_plugins_and_backups_work_as_on_a_television() {
        let file = std::env::temp_dir().join(format!("tvio-sim-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut a = args("").unwrap().unwrap();
        a.config = Some(file.clone());
        let mut tv = Tv::new(&a, || true);
        let mut cfg = Config::default();
        cfg.plugins.insert(demo::PLUGIN.into());
        cfg.look.wall = tvio_core::config::Wall::Picture;
        tv.launcher.set_config(0.0, cfg.clone());
        tv.serve(0.0);
        assert!(tv.launcher.view(0.0).rows.iter().any(|r| r.title == "Up next"));
        assert!(matches!(tv.launcher.frame(0.1).backdrop, tvio_core::frame::Backdrop::Picture(_)));
        // The next start has them.
        assert_eq!(Tv::new(&a, || true).launcher.config().look, cfg.look);
        std::fs::remove_file(&file).unwrap();
        // A folder cannot be written to as a file; that is said, and nothing breaks.
        tv.config = Some(std::env::temp_dir());
        tv.launcher.set_config(0.2, Config::default());
        tv.serve(0.2);

        press(&mut tv, 1.0, Key::Settings);
        while tv.launcher.view(1.0).focus != "Backup" {
            press(&mut tv, 1.0, Key::Down);
        }
        press(&mut tv, 1.0, Key::Ok);
        press(&mut tv, 1.0, Key::Ok);
        assert_eq!(tv.launcher.view(1.0).toast.as_deref(), Some("Saved to the simulator's memory"));
        press(&mut tv, 2.0, Key::Down);
        press(&mut tv, 2.0, Key::Ok);
        assert_eq!(tv.launcher.view(2.0).toast.as_deref(), Some("Backup restored"));
    }

    #[test]
    fn the_scripted_visit_ends() {
        let mut tv = tv("");
        let all: Vec<Visit> = (0..=200)
            .map(|i| {
                let v = tv.visit(i as f64 / 60.0, i);
                assert!(v == Visit::Over || tv.launcher.next_frame(0.0) == Next::Now, "it stopped drawing");
                tv.launcher.frame(i as f64 / 60.0);
                v
            })
            .collect();
        assert_eq!(all.iter().filter(|v| **v == Visit::Reset).count(), 1);
        assert_eq!(all.last(), Some(&Visit::Over));
        assert_eq!(tv.launcher.view(4.0).screen, "home");
    }
}
