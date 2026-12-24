//! The launcher itself: what has focus, what each button does, and what the host should do
//! about it. Drawing lives in `draw.rs`, menus in `panel.rs`.
//!
//! Nothing here touches a clock, a file, a thread or a GPU. The host passes the time in and
//! takes effects out, which is why the same code runs on a television, in a desktop window
//! and inside a unit test.

use crate::anim::{Spring, Time};
use crate::art::{Art, ArtKind};
use crate::color::Rgb;
use crate::config::{Config, Look, Motion, Pin, RowConfig, RowKind, Shape, Sort, Wall};
use crate::frame::{Backdrop, Frame, TexId, Upload};
use crate::geom::Rect;
use crate::halo::{Draft, Halo};
use crate::metrics::Metrics;
use crate::model::{App, AppKind, Input, Plugin, PluginRow, Program, Tile, What, hash};
use crate::paint::{HostText, Painter};
use crate::panel::{Page, Panel};
use crate::strings::Strings;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Menu,
    Home,
    PageUp,
    PageDown,
    Digit(u8),
    Red,
    Green,
    Yellow,
    Blue,
    /// One made for opening an app, such as YouTube's or Netflix's, counted from 1.
    App(u8),
    Search,
    Settings,
    /// Shows or hides the performance overlay.
    Hud,
}

/// What buttons made for opening an app are called; remotes don't say which app they show.
const APP_BUTTONS: [&str; 36] = [
    "app1", "app2", "app3", "app4", "app5", "app6", "app7", "app8", "app9", "app10", "app11", "app12",
    "app13", "app14", "app15", "app16", "app17", "app18", "app19", "app20", "app21", "app22", "app23",
    "app24", "app25", "app26", "app27", "app28", "app29", "app30", "app31", "app32", "app33", "app34",
    "app35", "app36",
];

impl Key {
    /// Name used in saved shortcuts and scenario files.
    pub fn name(self) -> &'static str {
        const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        match self {
            Key::Up => "up",
            Key::Down => "down",
            Key::Left => "left",
            Key::Right => "right",
            Key::Ok => "ok",
            Key::Back => "back",
            Key::Menu => "menu",
            Key::Home => "home",
            Key::PageUp => "pageup",
            Key::PageDown => "pagedown",
            Key::Digit(d) => DIGITS[(d % 10) as usize],
            Key::Red => "red",
            Key::Green => "green",
            Key::Yellow => "yellow",
            Key::Blue => "blue",
            Key::App(n) => APP_BUTTONS[(n.max(1) - 1) as usize % APP_BUTTONS.len()],
            Key::Search => "search",
            Key::Settings => "settings",
            Key::Hud => "hud",
        }
    }

    pub fn from_name(name: &str) -> Option<Key> {
        use Key::*;
        if let [d @ b'0'..=b'9'] = name.as_bytes() {
            return Some(Digit(d - b'0'));
        }
        if let Some(i) = APP_BUTTONS.iter().position(|b| *b == name) {
            return Some(App(i as u8 + 1));
        }
        [
            Up, Down, Left, Right, Ok, Back, Menu, Home, PageUp, PageDown, Red, Green, Yellow, Blue, Search,
            Settings, Hud,
        ]
        .into_iter()
        .find(|k| k.name() == name)
    }

    /// Buttons a user can assign an app to.
    pub fn assignable(self) -> bool {
        matches!(self, Key::Digit(_) | Key::Red | Key::Green | Key::Yellow | Key::Blue | Key::App(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Repeat,
    Up,
}

/// System screens the host knows how to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Settings,
    Search,
    /// The television's own home screen.
    Home,
    HomePicker,
    Accessibility,
    /// Asks the user to let Tvio read what they have been watching.
    WatchAccess,
}

/// Where a card's art comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    App(String),
    Poster(String),
}

/// Something only the host can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Launch {
        key: String,
    },
    OpenInput {
        id: String,
    },
    OpenProgram {
        intent: String,
    },
    AppInfo {
        key: String,
    },
    Uninstall {
        key: String,
    },
    Open(System),
    /// Art for a card. Make it with the metrics from [`Metrics::for_art`], using
    /// [`crate::art::from_picture`] or [`crate::art::from_icon`].
    NeedArt {
        tile: u64,
        stamp: u64,
        source: Source,
        kind: ArtKind,
    },
    /// The plugins the user has switched on, by package: ask these for rows, and only these.
    Plugins(Vec<String>),
    /// Open this plugin's own set-up screen.
    PluginSetup(String),
    /// Text in a script the bundled font does not cover.
    NeedText {
        id: u64,
        text: String,
        px: u16,
        bold: bool,
        max_width: u32,
    },
    NeedWallpaper {
        w: u32,
        h: u32,
    },
    Save(String),
    Backup(String),
    Restore,
    ClearArt,
    /// Spoken by a screen reader, when one is running.
    Announce(String),
}

/// Whether the system will tell us what the user has been watching.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WatchAccess {
    /// Android had no such list before version 8.
    #[default]
    Missing,
    /// It does, but the user has to agree first.
    Ask,
    Granted,
}

/// Facts about the device, shown in settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostInfo {
    pub version: String,
    pub device: String,
    pub gpu: String,
    /// Where the user should put a wallpaper picture, in words.
    pub picture_path: String,
    pub is_home: bool,
    pub home_button_caught: bool,
    pub watch: WatchAccess,
    /// Graphics memory to spend on artwork, in bytes. Lower on devices with little memory.
    pub art_bytes: usize,
}

/// Measurements from the host, shown in the performance overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub cpu_ms: f32,
    pub worst_ms: f32,
    pub frames: u32,
    pub missed: u32,
}

/// When the host should draw next. `Idle` means no timer, no vsync, no work at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Now,
    At(Time),
    Idle,
}

pub struct Row {
    /// Index into `Config::rows`.
    pub cfg: usize,
    pub uid: u64,
    pub kind: RowKind,
    pub shape: Shape,
    pub title: String,
    pub tiles: Vec<Tile>,
    /// Cards on each line. A strip has all of its cards on one line, so everything below
    /// treats strips and grids alike. So does a spotlight, which is a strip drawn another way.
    pub across: usize,
    pub focus: usize,
    /// Sideways, in pixels; in a spotlight, in cards.
    pub scroll: Spring,
}

impl Row {
    pub fn lines(&self) -> usize {
        self.tiles.len().div_ceil(self.across)
    }

    /// Line and column of a card.
    pub fn cell(&self, card: usize) -> (usize, usize) {
        (card / self.across, card % self.across)
    }

    /// The cards on one line, as positions in `tiles`.
    pub fn line(&self, line: usize) -> std::ops::Range<usize> {
        let from = line * self.across;
        from..(from + self.across).min(self.tiles.len())
    }

    /// Where the row should scroll to for its focused card.
    fn aim(&self, m: &Metrics) -> f32 {
        if self.shape == Shape::Spotlight {
            return self.focus as f32;
        }
        let (line, column) = self.cell(self.focus);
        m.scroll_x(self.scroll.target(), column, self.line(line).len())
    }

    pub fn height(&self, m: &Metrics) -> f32 {
        m.row_height(self.shape, self.lines())
    }

    pub fn line_height(&self, m: &Metrics) -> f32 {
        m.line_height(self.shape)
    }

    /// The key its art is kept under: a spotlight's is bigger, and kept apart.
    pub fn art_key(&self, tile: &Tile) -> u64 {
        match self.shape {
            Shape::Spotlight => ArtKind::Spotlight.key(tile.id),
            _ => tile.id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Bar(usize),
    Row(usize),
}

/// Buttons in the top bar, left to right.
pub const BAR: [Key; 2] = [Key::Search, Key::Settings];

/// A card growing into focus or shrinking out of it.
pub(crate) struct Pop {
    pub place: u64,
    pub s: Spring,
}

pub(crate) struct Texture {
    pub tex: TexId,
    pub tint: Rgb,
    pub born: Time,
    pub seen: u64,
}

/// The glow on the wall behind the focused card.
pub(crate) struct Light {
    pub x: Spring,
    pub y: Spring,
    pub rgb: [Spring; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Idle,
    Down,
    Held,
}

/// What to carry on with once the right PIN is entered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum After {
    Launch(Box<Tile>),
    Open(Page),
    /// First entry of a new PIN, then the same digits again.
    Choose,
    Confirm(Vec<u8>),
}

pub(crate) struct PinPad {
    pub digits: Vec<u8>,
    /// Position on the 3 x 4 keypad.
    pub at: (usize, usize),
    pub after: After,
    pub wrong: bool,
    pub shake: Spring,
}

pub(crate) const PAD: [[Option<u8>; 3]; 4] = [
    [Some(1), Some(2), Some(3)],
    [Some(4), Some(5), Some(6)],
    [Some(7), Some(8), Some(9)],
    [None, Some(0), None],
];

pub(crate) enum Overlay {
    Panel(Panel),
    Pin(PinPad),
    Pattern(usize),
    /// An app is picked up and follows the arrows until it is put down.
    Moving {
        key: String,
    },
    /// Waiting for the button that should open this app.
    Bind {
        key: String,
        label: String,
    },
}

const WRONG_LIMIT: u32 = 5;
const WRONG_WAIT: Time = 30.0;
const TOAST_TIME: Time = 4.0;
pub(crate) const FADE_IN: Time = 0.14;

pub struct Launcher {
    pub(crate) cfg: Config,
    pub(crate) size: (u32, u32),
    pub(crate) m: Metrics,
    pub(crate) s: Strings,
    pub(crate) host: HostInfo,
    pub(crate) apps: Vec<App>,
    inputs: Vec<Input>,
    programs: Vec<Program>,
    /// Installed plugins, switched on or not.
    pub(crate) plugins: Vec<Plugin>,
    /// Rows from the plugins that are switched on.
    plugin_rows: Vec<PluginRow>,

    pub(crate) rows: Vec<Row>,
    pub(crate) at: At,
    /// Where across the screen the user is heading while moving up and down, so that passing
    /// a short line does not pull them to the left for good.
    heading: Option<f32>,
    /// Until the first button press, new content may move focus back to the top.
    touched: bool,
    ok: Press,
    pub(crate) overlays: Vec<Overlay>,
    /// The panel on its way out, still drawn while it slides away.
    pub(crate) leaving: Option<Panel>,
    pub(crate) slide: Spring,
    unlocked: bool,
    wrong: u32,
    wrong_until: Time,

    pub(crate) scroll_y: Spring,
    pub(crate) pops: Vec<Pop>,
    pub(crate) light: Light,
    /// What moves in the Halo layout.
    pub(crate) halo: Halo,

    pub(crate) art: HashMap<u64, Texture>,
    /// Requested and not yet answered, or known to have no art.
    pub(crate) asked: HashSet<u64>,
    pub(crate) texts: HashMap<u64, Option<HostText>>,
    /// Text already broken into lines, by text, style and width, so a frame allocates nothing.
    pub(crate) wraps: HashMap<u64, Vec<String>>,
    pub(crate) wall: Option<TexId>,
    next_tex: TexId,
    uploads: Vec<Upload>,

    pub(crate) clock: String,
    pub(crate) date: String,
    /// The date as the Halo layout writes it.
    pub(crate) halo_date: String,
    pub(crate) halo_clock: String,
    pub(crate) online: bool,
    pub(crate) toast: Option<(String, Time)>,
    pub(crate) hud: bool,
    pub(crate) stats: Stats,
    accessible: bool,
    /// Whether the Home button has been looked at since Tvio started.
    home_checked: bool,

    pub(crate) effects: Vec<Effect>,
    unsaved: bool,
    pub(crate) dirty: bool,
    pub(crate) frames: u64,
    /// When the last frame was built for.
    pub(crate) drawn_at: Time,
    /// When the wait for spotlights to turn by themselves began: the last button, the last
    /// turn, or the last frame drawn while they had no reason to turn. `None` until the next
    /// frame, after Tvio has been out of sight.
    turn_from: Option<Time>,
    pub(crate) p: Painter,
    pub(crate) frame: Frame,
}

impl Launcher {
    pub fn new(cfg: Config, locale: &str, width: u32, height: u32) -> Self {
        let m = Metrics::new(width, height, &cfg.look);
        let still = |v: f32, settle: f32, rest: f32| Spring::new(v, settle, rest);
        let mut l = Self {
            size: (width, height),
            m,
            s: Strings::new(locale),
            host: HostInfo::default(),
            apps: Vec::new(),
            inputs: Vec::new(),
            programs: Vec::new(),
            plugins: Vec::new(),
            plugin_rows: Vec::new(),
            rows: Vec::new(),
            at: At::Row(0),
            heading: None,
            touched: false,
            ok: Press::Idle,
            overlays: Vec::new(),
            leaving: None,
            slide: still(0.0, 0.22, 0.004),
            unlocked: false,
            wrong: 0,
            wrong_until: 0.0,
            scroll_y: still(0.0, 0.30, 0.3),
            pops: Vec::new(),
            light: Light {
                x: still(width as f32 * 0.5, 0.55, 2.0),
                y: still(height as f32 * 0.4, 0.55, 2.0),
                rgb: [cfg.look.accent.0, cfg.look.accent.1, cfg.look.accent.2]
                    .map(|c| still(c as f32, 0.55, 1.0)),
            },
            halo: Halo::new(),
            art: HashMap::new(),
            asked: HashSet::new(),
            texts: HashMap::new(),
            wraps: HashMap::new(),
            wall: None,
            next_tex: 1,
            uploads: Vec::new(),
            clock: String::new(),
            date: String::new(),
            halo_date: String::new(),
            halo_clock: String::new(),
            online: true,
            toast: None,
            hud: false,
            stats: Stats::default(),
            accessible: false,
            home_checked: false,
            effects: Vec::new(),
            unsaved: false,
            dirty: true,
            frames: 0,
            drawn_at: Time::NEG_INFINITY,
            turn_from: None,
            p: Painter::default(),
            frame: Frame { width, height, backdrop: Backdrop::Solid([0; 3]), quads: Vec::new() },
            cfg,
        };
        l.want_wallpaper();
        if !l.cfg.plugins.is_empty() {
            l.emit(Effect::Plugins(l.cfg.plugins.iter().cloned().collect()));
        }
        l
    }

    // ----- What the host tells us -------------------------------------------------------

    pub fn set_host(&mut self, host: HostInfo) {
        if self.host != host {
            self.host = host;
            self.refresh_panel();
            self.dirty = true;
        }
    }

    /// Android switches the Home button service off, without a word, whenever Tvio is
    /// force-stopped, which some TVs' memory cleaners do. Call this whenever the host has
    /// looked: if the button stopped opening Tvio while Tvio was closed, the user hears about
    /// it, once. Switching it off while Tvio is open is the user's own doing.
    pub fn check_home_button(&mut self, now: Time) {
        let first = !std::mem::replace(&mut self.home_checked, true);
        let caught = self.host.home_button_caught;
        if self.host.is_home || caught == self.cfg.catch_home {
            return;
        }
        self.cfg.catch_home = caught;
        self.changed();
        self.flush();
        if !caught && first {
            // Longer than most: it matters, and it takes a while to read.
            self.say_for(now, self.s.get("toast.catch_lost").into(), 2.5 * TOAST_TIME);
        }
    }

    pub fn set_apps(&mut self, now: Time, apps: Vec<App>) {
        if self.apps == apps {
            return;
        }
        // An updated app may have new art; one that failed before deserves another try.
        for a in &apps {
            let old = self.apps.iter().find(|o| o.key == a.key);
            if old.is_none_or(|o| o.stamp != a.stamp) {
                self.forget_art(Tile::app(a).id);
            }
        }
        self.apps = apps;
        self.rebuild(now);
    }

    pub fn set_inputs(&mut self, now: Time, inputs: Vec<Input>) {
        if self.inputs != inputs {
            self.inputs = inputs;
            self.rebuild(now);
        }
    }

    pub fn set_programs(&mut self, now: Time, programs: Vec<Program>) {
        if self.programs != programs {
            self.programs = programs;
            self.rebuild(now);
        }
    }

    /// The plugins installed on the device, whether switched on or not.
    pub fn set_plugins(&mut self, plugins: Vec<Plugin>) {
        if self.plugins != plugins {
            self.plugins = plugins;
            self.refresh_panel();
        }
    }

    /// What the switched-on plugins offer. A new row goes under Continue watching; after
    /// that it is the user's to move or hide like any other.
    pub fn set_plugin_rows(&mut self, now: Time, rows: Vec<PluginRow>) {
        let rows: Vec<PluginRow> = rows
            .into_iter()
            .filter(|r| r.source.split('/').next().is_some_and(|p| self.cfg.plugins.contains(p)))
            .collect();
        if self.plugin_rows == rows {
            return;
        }
        let mut at = self.cfg.rows.iter().position(|r| r.kind == RowKind::Continue).map_or(0, |i| i + 1);
        let mut added = false;
        for r in &rows {
            match self.cfg.rows.iter().position(|c| c.kind == RowKind::Plugin && c.source == r.source) {
                Some(i) => at = i + 1,
                None => {
                    self.cfg.rows.insert(at, RowConfig::plugin(&r.source, &r.title));
                    at += 1;
                    added = true;
                }
            }
        }
        self.plugin_rows = rows;
        if added {
            self.changed();
        }
        self.rebuild(now);
        self.refresh_panel();
    }

    /// The time and date, as the device writes them. After a tab, the date may say it again
    /// in the short form with the year that the Halo layout has room for.
    pub fn set_clock(&mut self, clock: &str, date: &str) {
        let mut parts = date.split('\t');
        let date = parts.next().unwrap_or("");
        let short = parts.next().unwrap_or(date).to_uppercase();
        let figures = parts.next().unwrap_or(clock);
        if self.clock != clock || self.date != date || self.halo_date != short || self.halo_clock != figures {
            self.halo_clock = figures.into();
            self.clock = clock.into();
            self.date = date.into();
            self.halo_date = short;
            self.dirty = true;
        }
    }

    pub fn set_online(&mut self, now: Time, online: bool) {
        self.dirty |= self.online != online;
        self.online = online;
        if self.halo_on() {
            self.halo.stale();
            self.aim_halo(now, false);
        }
    }

    /// The user changed the device's language.
    pub fn set_locale(&mut self, now: Time, locale: &str) {
        self.s = Strings::new(locale);
        self.rebuild(now);
        self.refresh_panel();
    }

    pub fn set_accessible(&mut self, on: bool) {
        self.accessible = on;
    }

    pub fn set_stats(&mut self, stats: Stats) {
        self.stats = stats;
    }

    /// Finished art for a card, or `None` if it has none and should show its name instead.
    pub fn set_art(&mut self, now: Time, tile: u64, art: Option<Art>) {
        let Some(art) = art else { return };
        if self.take_wash(now, tile, &art) {
            return;
        }
        // Art asked for before cards changed size or shape no longer fits. The right one is
        // on its way.
        let rim = 2 * crate::art::RIM;
        let fits = |kind| {
            let m = self.m.for_art(kind);
            (art.w, art.h, art.radius) == (m.art_w + rim, m.art_h + rim, m.art_radius)
        };
        if !ArtKind::ALL.into_iter().any(fits) {
            return;
        }
        self.forget_art(tile);
        self.asked.insert(tile);
        let tex = self.create_texture(art.w, art.h, art.rgba);
        self.art.insert(tile, Texture { tex, tint: art.tint, born: now, seen: self.frames });
        self.dirty = true;
        if self.focused_art_key() == Some(tile) {
            self.aim_light(now, false);
        }
    }

    /// Host-rendered text; premultiplied white, so it can be tinted like any other.
    pub fn set_text(&mut self, id: u64, w: u32, h: u32, ascent: f32, rgba: Vec<u8>) {
        if self.texts.get(&id).is_some_and(|t| t.is_none()) {
            let tex = self.create_texture(w, h, rgba);
            let text = HostText { tex, w: w as f32, h: h as f32, ascent };
            self.texts.insert(id, Some(text));
            self.dirty = true;
        }
    }

    /// Pixels exactly the size of the screen, or `None` when the user has no picture.
    pub fn set_wallpaper(&mut self, now: Time, rgba: Option<Vec<u8>>) {
        let (w, h) = self.size;
        if self.cfg.look.wall != Wall::Picture {
            // It took so long that the user has moved on to another background.
            return;
        }
        match rgba.filter(|p| p.len() == (w * h * 4) as usize) {
            Some(p) => {
                self.drop_wallpaper();
                self.wall = Some(self.create_texture(w, h, p));
            }
            None => {
                let path = self.host.picture_path.clone();
                self.say(now, self.s.with("toast.no_picture", &path));
            }
        }
        self.dirty = true;
    }

    /// The user has chosen a new picture, so show it.
    pub fn use_picture(&mut self, now: Time) {
        self.drop_wallpaper();
        let look = Look { wall: Wall::Picture, ..self.cfg.look.clone() };
        self.set_look(now, look);
        self.refresh_panel();
        self.flush();
    }

    pub fn resize(&mut self, now: Time, width: u32, height: u32) {
        if self.size != (width, height) {
            self.size = (width, height);
            self.frame.width = width;
            self.frame.height = height;
            self.drop_wallpaper();
            self.want_wallpaper();
            self.restyle(now);
            self.refresh_panel();
        }
    }

    /// The GPU forgot everything. Ask for it all again.
    pub fn context_lost(&mut self) {
        self.uploads.clear();
        self.art.clear();
        self.asked.clear();
        self.texts.clear();
        self.wall = None;
        self.halo.forget();
        self.p.atlas.reset();
        self.want_wallpaper();
        self.dirty = true;
    }

    /// Something else is on screen now.
    pub fn paused(&mut self, now: Time) {
        self.unlocked = false;
        self.ok = Press::Idle;
        // What was opening is open.
        self.halo.stay();
        // Whatever turned while nobody could see it would only have been missed.
        self.turn_from = None;
        // "Most used" changes order here, where nobody can see cards jump around.
        if self.cfg.sort == Sort::Used {
            self.rebuild(now);
        }
    }

    pub fn resumed(&mut self) {
        self.turn_from = None;
        self.dirty = true;
    }

    /// Frees card art that is not needed to draw the current screen.
    pub fn trim(&mut self) {
        let keep = self.frames;
        self.evict(|t| t.seen < keep);
        self.dirty = true;
    }

    pub fn restore(&mut self, now: Time, json: Option<&str>) {
        match json.map(Config::parse) {
            Some(Ok(mut cfg)) => {
                // The lock belongs to this device, not to the backup, and so does the Home button.
                cfg.pin = self.cfg.pin.clone();
                cfg.lock_settings = self.cfg.lock_settings;
                cfg.locked = self.cfg.locked.clone();
                cfg.catch_home = self.cfg.catch_home;
                self.set_config(now, cfg);
                self.say(now, self.s.get("toast.restored").into());
            }
            _ => self.say(now, self.s.get("toast.no_backup").into()),
        }
    }

    /// Tells the user how saving a backup went: where it is, or that it failed.
    pub fn backup_saved(&mut self, now: Time, path: Option<&str>) {
        let text = match path {
            Some(p) => self.s.with("toast.saved", p),
            None => self.s.get("toast.not_saved").into(),
        };
        self.say(now, text);
    }

    /// Something the user asked for could not be done.
    pub fn failed(&mut self, now: Time) {
        self.halo.stay();
        self.say(now, self.s.get("toast.failed").into());
    }

    /// A picture or backup sent from another app could not be used.
    pub fn unreadable(&mut self, now: Time) {
        self.say(now, self.s.get("toast.unreadable").into());
    }

    /// Replaces every setting at once: a restore, or a live edit from a developer's machine.
    pub fn set_config(&mut self, now: Time, cfg: Config) {
        if cfg.plugins != self.cfg.plugins {
            self.emit(Effect::Plugins(cfg.plugins.iter().cloned().collect()));
        }
        self.cfg = cfg;
        self.drop_plugin_rows();
        self.unsaved = true;
        self.want_wallpaper();
        self.restyle(now);
        self.refresh_panel();
        self.flush();
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn metrics(&self) -> &Metrics {
        &self.m
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Texture work that must happen before the next frame is drawn.
    pub fn take_uploads(&mut self) -> Vec<Upload> {
        let mut out = std::mem::take(&mut self.uploads);
        self.p.atlas.take_uploads(&mut out);
        out
    }

    // ----- Buttons ----------------------------------------------------------------------

    /// Returns whether the button was used; anything else is left to the system.
    pub fn key(&mut self, now: Time, key: Key, phase: Phase) -> bool {
        if phase != Phase::Up {
            self.touched = true;
        }
        // Something is opening. Home changes the user's mind; anything else would be lost.
        if self.halo.leaving() {
            if key != Key::Home {
                return true;
            }
            self.halo.stay();
        }
        // Someone is using the remote: a spotlight waits until they have stopped.
        self.turn_from = Some(now);
        match (key, phase) {
            (Key::Ok, Phase::Down) => self.ok = Press::Down,
            // Holding only means something on the home screen; elsewhere a slow press is
            // still a press.
            (Key::Ok, Phase::Repeat) => {
                if self.ok == Press::Down && self.overlays.is_empty() {
                    self.ok = Press::Held;
                    self.hold(now);
                }
            }
            (Key::Ok, Phase::Up) => {
                if std::mem::replace(&mut self.ok, Press::Idle) == Press::Down {
                    self.tap(now);
                }
            }
            (_, Phase::Up) => {}
            (Key::Home, _) => self.go_home(now),
            (Key::Hud, Phase::Down) => {
                self.hud = !self.hud;
                self.dirty = true;
            }
            _ => self.press(now, key, phase == Phase::Repeat),
        }
        self.flush();
        true
    }

    fn flush(&mut self) {
        if std::mem::take(&mut self.unsaved) {
            self.effects.push(Effect::Save(self.cfg.save()));
        }
    }

    /// Forgets rows from plugins that are no longer switched on.
    pub(crate) fn drop_plugin_rows(&mut self) {
        let on = &self.cfg.plugins;
        self.plugin_rows.retain(|r| r.source.split('/').next().is_some_and(|p| on.contains(p)));
    }

    /// Marks settings as changed; they are saved once the current button is dealt with.
    pub(crate) fn changed(&mut self) {
        self.unsaved = true;
        self.dirty = true;
    }

    pub(crate) fn emit(&mut self, e: Effect) {
        self.effects.push(e);
    }

    fn press(&mut self, now: Time, key: Key, repeat: bool) {
        match self.overlays.last_mut() {
            Some(Overlay::Panel(_)) => self.panel_key(now, key),
            Some(Overlay::Pin(_)) => self.pin_key(now, key),
            Some(Overlay::Pattern(i)) => {
                let n = crate::patterns::ALL.len();
                match key {
                    Key::Right | Key::Down => *i = (*i + 1) % n,
                    Key::Left | Key::Up => *i = (*i + n - 1) % n,
                    Key::Back => drop(self.overlays.pop()),
                    _ => {}
                }
                self.dirty = true;
            }
            Some(Overlay::Moving { .. }) => match key {
                Key::Left => self.carry(now, -1, 0),
                Key::Right => self.carry(now, 1, 0),
                Key::Up => self.carry(now, 0, -1),
                Key::Down => self.carry(now, 0, 1),
                Key::Back => self.put_down(),
                _ => {}
            },
            Some(Overlay::Bind { .. }) => self.bind_key(now, key),
            None => self.home_key(now, key, repeat),
        }
    }

    fn home_key(&mut self, now: Time, key: Key, repeat: bool) {
        match key {
            Key::Left => self.step(now, -1, repeat),
            Key::Right => self.step(now, 1, repeat),
            Key::Up => self.climb(now, false),
            Key::Down => self.climb(now, true),
            Key::PageUp => self.skip(now, false),
            Key::PageDown => self.skip(now, true),
            Key::Menu if !repeat => self.hold(now),
            Key::Back if !repeat => self.go_back(now),
            Key::Search if !repeat => self.emit(Effect::Open(System::Search)),
            Key::Settings if !repeat => self.guarded(now, Page::Settings),
            k if k.assignable() && !repeat => {
                if let Some(app) = self.cfg.shortcuts.get(k.name())
                    && let Some(a) = self.apps.iter().find(|a| &a.key == app)
                {
                    let tile = Tile::app(a);
                    self.launch(now, tile);
                }
            }
            _ => {}
        }
    }

    fn step(&mut self, now: Time, by: i32, repeat: bool) {
        // One button up there, and no bounce at either end.
        let halo = self.halo_on();
        if halo && matches!(self.at, At::Bar(_)) {
            return;
        }
        let (at, line) = match self.at {
            At::Bar(i) => (i, 0..BAR.len()),
            At::Row(r) => match self.rows.get(r) {
                Some(row) => (row.focus, row.line(row.cell(row.focus).0)),
                None => return,
            },
        };
        let to = at as i32 + by;
        if to < line.start as i32 || to >= line.end as i32 {
            // A small bounce says "that is the end". Only for a fresh press: holding the
            // button down should come to rest.
            if let (At::Row(r), false, Motion::Full) = (self.at, repeat || halo, self.cfg.look.motion) {
                let push = match self.rows[r].shape {
                    Shape::Spotlight => by as f32 * 1.6,
                    _ => by as f32 * self.m.px(420.0),
                };
                self.rows[r].scroll.kick(now, push);
                self.dirty = true;
            }
            return;
        }
        match self.at {
            At::Bar(_) => self.at = At::Bar(to as usize),
            At::Row(r) => self.rows[r].focus = to as usize,
        }
        self.refocus(now, false);
    }

    /// Up or down by one line of cards.
    fn climb(&mut self, now: Time, down: bool) {
        let At::Row(r) = self.at else {
            if down {
                self.enter(now, 0, 0);
            }
            return;
        };
        let line = self.rows.get(r).map_or(0, |row| row.cell(row.focus).0);
        if down {
            if self.rows.get(r).is_some_and(|row| line + 1 < row.lines()) {
                self.enter(now, r, line + 1);
            } else if r + 1 < self.rows.len() {
                self.enter(now, r + 1, 0);
            }
        } else if line > 0 {
            self.enter(now, r, line - 1);
        } else if r > 0 {
            self.enter(now, r - 1, self.rows[r - 1].lines() - 1);
        } else {
            self.at = At::Bar(BAR.len() - 1);
            self.refocus(now, false);
        }
    }

    /// To the start of the next row or of this one: past a big grid in one press.
    fn skip(&mut self, now: Time, down: bool) {
        let At::Row(r) = self.at else { return self.climb(now, down) };
        let Some(row) = self.rows.get(r) else { return self.climb(now, down) };
        let (line, last) = (row.cell(row.focus).0, row.lines() - 1);
        match down {
            true if r + 1 < self.rows.len() => self.enter(now, r + 1, 0),
            true => self.enter(now, r, last),
            false if line > 0 => self.enter(now, r, 0),
            false if r > 0 => self.enter(now, r - 1, 0),
            false => self.climb(now, false),
        }
    }

    /// Moves focus into a line of cards from above or below. Rows remember their place; it
    /// is only within a grid, or on coming to one from its far side, that focus goes
    /// straight up or down.
    fn enter(&mut self, now: Time, r: usize, line: usize) {
        let from = self.heading.or_else(|| self.focus_rect().map(|f| f.x));
        let mut heading = None;
        let Some(row) = self.rows.get_mut(r) else { return };
        let cards = row.line(line);
        if self.at == At::Row(r) || !cards.contains(&row.focus) {
            let column = match from {
                Some(x) => ((x - self.m.margin_x) / self.m.step()).round().max(0.0) as usize,
                None => row.cell(row.focus).1,
            };
            row.focus = (cards.start + column).min(cards.end - 1);
            heading = from;
        }
        self.at = At::Row(r);
        self.refocus(now, false);
        self.heading = heading;
    }

    /// Back to the first card, and from there out of Tvio, unless Tvio is the home screen:
    /// then there is nothing to go back to.
    fn go_back(&mut self, now: Time) {
        match (self.at, self.rows.first_mut()) {
            (At::Row(0), Some(row)) if row.focus > 0 => row.focus = 0,
            (At::Row(0), _) | (_, None) => {
                if !self.host.is_home && !self.host.home_button_caught {
                    self.emit(Effect::Open(System::Home));
                }
                return;
            }
            _ => return self.enter(now, 0, 0),
        }
        self.refocus(now, false);
    }

    fn go_home(&mut self, now: Time) {
        self.close_all(now);
        self.at = At::Row(0);
        if let Some(row) = self.rows.first_mut() {
            row.focus = 0;
        }
        self.refocus(now, false);
    }

    fn close_all(&mut self, now: Time) {
        while let Some(o) = self.overlays.pop() {
            match o {
                Overlay::Panel(p) if self.leaving.is_none() => self.leaving = Some(p),
                Overlay::Moving { .. } => self.changed(),
                _ => {}
            }
        }
        self.glide_panel(now);
    }

    /// A short press on OK.
    fn tap(&mut self, now: Time) {
        match self.overlays.last() {
            Some(Overlay::Panel(_)) => self.panel_ok(now),
            Some(Overlay::Pin(p)) => {
                if let Some(d) = PAD[p.at.1][p.at.0] {
                    self.pin_digit(now, d);
                }
            }
            Some(Overlay::Pattern(_)) => self.press(now, Key::Right, false),
            Some(Overlay::Moving { .. }) => self.put_down(),
            Some(Overlay::Bind { .. }) => {}
            None => match self.at {
                At::Bar(i) => self.home_key(now, BAR[i], false),
                At::Row(_) => {
                    if let Some(tile) = self.tile().cloned() {
                        self.launch(now, tile);
                    }
                }
            },
        }
    }

    /// A long press on OK, or the menu button.
    fn hold(&mut self, now: Time) {
        let At::Row(r) = self.at else { return };
        let Some(tile) = self.tile().cloned() else { return };
        if !self.cfg.menu_found {
            self.cfg.menu_found = true;
            self.changed();
        }
        let row = self.rows[r].cfg;
        self.guarded(now, Page::Tile { tile: Box::new(tile), row });
    }

    pub(crate) fn launch(&mut self, now: Time, tile: Tile) {
        if self.is_locked(&tile) && !self.unlocked {
            return self.ask_pin(After::Launch(Box::new(tile)));
        }
        let shown = self.halo_on().then(|| tile.clone());
        let effect = match tile.what {
            What::App(key) => {
                *self.cfg.launches.entry(key.clone()).or_default() += 1;
                self.changed();
                Effect::Launch { key }
            }
            What::Input(id) => Effect::OpenInput { id },
            What::Program { intent, .. } => Effect::OpenProgram { intent },
        };
        self.close_all(now);
        match shown.filter(|_| self.cfg.look.motion == Motion::Full) {
            Some(tile) => self.depart(now, tile, effect),
            None => self.emit(effect),
        }
    }

    pub(crate) fn is_locked(&self, tile: &Tile) -> bool {
        match &tile.what {
            What::App(key) => self.cfg.locked.contains(key),
            What::Program { package, .. } => {
                self.cfg.locked.iter().any(|k| k.split('/').next() == Some(package.as_str()))
            }
            What::Input(_) => false,
        }
    }

    // ----- Focus ------------------------------------------------------------------------

    pub fn tile(&self) -> Option<&Tile> {
        let At::Row(r) = self.at else { return None };
        let row = self.rows.get(r)?;
        row.tiles.get(row.focus)
    }

    /// Where the focused card's art is kept.
    fn focused_art_key(&self) -> Option<u64> {
        let At::Row(r) = self.at else { return None };
        let row = self.rows.get(r)?;
        row.tiles.get(row.focus).map(|t| row.art_key(t))
    }

    /// Identifies a card on screen. The same app can appear in more than one row.
    pub(crate) fn place(row: u64, tile: u64) -> u64 {
        row.rotate_left(17) ^ tile
    }

    pub(crate) fn bar_place(i: usize) -> u64 {
        hash(&["bar", BAR[i].name()])
    }

    pub(crate) fn glide(motion: Motion, s: &mut Spring, now: Time, to: f32) {
        match motion {
            Motion::Full => s.go(now, to),
            Motion::Reduced => s.jump(to),
        }
    }

    /// How far down the page a row starts, before scrolling.
    fn row_top(&self, r: usize) -> f32 {
        self.rows.iter().take(r).map(|row| row.height(&self.m)).sum()
    }

    /// Where the focused card will be once everything has come to rest.
    pub(crate) fn focus_rect(&self) -> Option<Rect> {
        if self.halo_on() {
            return self.halo_focus();
        }
        let m = &self.m;
        let At::Row(r) = self.at else { return None };
        let row = self.rows.get(r)?;
        let (line, column) = row.cell(row.focus);
        let y = m.rows_top + self.row_top(r) + line as f32 * row.line_height(m) - self.scroll_y.target()
            + m.title_h;
        if row.shape == Shape::Spotlight {
            return Some(crate::draw::spot_front(m, y));
        }
        let x = m.margin_x + column as f32 * m.step() - row.scroll.target();
        Some(Rect::new(x, y, m.card_w, m.card_h))
    }

    /// Sends every spring towards the new focus, and tells a screen reader. `snap` skips the
    /// travel.
    fn refocus(&mut self, now: Time, snap: bool) {
        self.aim_all(now, snap);
        self.announce();
    }

    /// Sends every spring towards the new focus. `snap` skips the travel.
    fn aim_all(&mut self, now: Time, snap: bool) {
        self.heading = None;
        if self.halo_on() {
            return self.aim_halo(now, snap);
        }
        let motion = if snap { Motion::Reduced } else { self.cfg.look.motion };
        // Where every line of cards starts, and which of them has focus.
        let (mut tops, mut focused, mut top) = (Vec::new(), 0, 0.0);
        for (r, row) in self.rows.iter().enumerate() {
            if self.at == At::Row(r) {
                focused = tops.len() + row.cell(row.focus).0;
            }
            let (line, card) = (row.line_height(&self.m), self.m.card_height(row.shape));
            tops.extend((0..row.lines()).map(|l| (top + l as f32 * line, card)));
            top += row.height(&self.m);
        }
        Self::glide(motion, &mut self.scroll_y, now, self.m.scroll_y(&tops, focused));
        let place = match self.at {
            At::Bar(i) => Some(Self::bar_place(i)),
            At::Row(r) => self.rows.get_mut(r).map(|row| {
                let x = row.aim(&self.m);
                Self::glide(motion, &mut row.scroll, now, x);
                Self::place(row.uid, row.tiles[row.focus].id)
            }),
        };
        for p in &mut self.pops {
            let to = if Some(p.place) == place { 1.0 } else { 0.0 };
            Self::glide(motion, &mut p.s, now, to);
        }
        if let Some(place) = place.filter(|&pl| self.pops.iter().all(|p| p.place != pl)) {
            let mut s = Spring::new(0.0, 0.24, 0.004);
            Self::glide(motion, &mut s, now, 1.0);
            self.pops.push(Pop { place, s });
        }
        self.aim_light(now, snap);
        self.dirty = true;
    }

    fn aim_light(&mut self, now: Time, snap: bool) {
        let (x, y) = match (self.at, self.focus_rect()) {
            (At::Bar(i), _) => self.bar_center(i),
            (_, Some(card)) => (card.cx(), card.cy()),
            _ => return,
        };
        let tint = self
            .focused_art_key()
            .and_then(|k| self.art.get(&k))
            .map_or(self.cfg.look.accent, |t| t.tint)
            .at_most(0.6);
        let motion = if snap { Motion::Reduced } else { self.cfg.look.motion };
        Self::glide(motion, &mut self.light.x, now, x);
        Self::glide(motion, &mut self.light.y, now, y);
        for (s, c) in self.light.rgb.iter_mut().zip([tint.0, tint.1, tint.2]) {
            Self::glide(motion, s, now, c as f32);
        }
    }

    pub(crate) fn announce(&mut self) {
        if !self.accessible {
            return;
        }
        let text = match self.at {
            At::Bar(i) => self.s.get(["bar.search", "bar.settings"][i]).to_string(),
            At::Row(r) => {
                let Some(row) = self.rows.get(r) else { return };
                let t = &row.tiles[row.focus];
                format!("{}, {}, {} / {}", t.label, row.title, row.focus + 1, row.tiles.len())
            }
        };
        self.emit(Effect::Announce(text));
    }

    pub(crate) fn announce_item(&mut self, text: String) {
        if self.accessible {
            self.emit(Effect::Announce(text));
        }
    }

    // ----- Spotlights that turn by themselves --------------------------------------------

    /// Whether row `r` is a spotlight that turns now: it has somewhere to turn to, and its
    /// front card rests wholly on screen. With a screen reader running, the row with focus
    /// stays put: focus that moves by itself leaves a listener somewhere they did not go.
    fn turns(&self, r: usize) -> bool {
        let m = &self.m;
        let Some(row) = self.rows.get(r) else { return false };
        if row.shape != Shape::Spotlight || row.tiles.len() < 2 || (self.accessible && self.at == At::Row(r))
        {
            return false;
        }
        let top = m.rows_top + self.row_top(r) - self.scroll_y.target();
        let front = crate::draw::spot_front(m, top + m.title_h);
        // Above this, a row has dissolved under the clock.
        top > m.rows_top - 0.45 * m.line_h && front.bottom() <= m.h
    }

    /// When the spotlights on screen should next turn by themselves, or `None` when they
    /// should not: the user does not want it, a menu or other overlay is up, or there is no
    /// spotlight in sight.
    fn turn_due(&self) -> Option<Time> {
        let every = self.cfg.look.turn.every()?;
        if !self.overlays.is_empty() || !(0..self.rows.len()).any(|r| self.turns(r)) {
            return None;
        }
        self.turn_from.map(|t| t + every)
    }

    /// Moves every spotlight on screen on to its next title, from the last back to the
    /// first. Only a row without focus turns while a screen reader runs, so there is
    /// nothing to announce.
    fn turn(&mut self, now: Time) {
        self.turn_from = Some(now);
        for r in 0..self.rows.len() {
            if !self.turns(r) {
                continue;
            }
            let row = &mut self.rows[r];
            row.focus = (row.focus + 1) % row.tiles.len();
            let back = row.focus == 0;
            if self.at == At::Row(r) {
                self.aim_all(now, false);
            } else {
                let x = row.aim(&self.m);
                Self::glide(self.cfg.look.motion, &mut row.scroll, now, x);
            }
            // Sweeping back past every title to the first would be a blur: start again.
            if back {
                self.rows[r].scroll.jump(0.0);
            }
            self.dirty = true;
        }
    }

    // ----- Rows -------------------------------------------------------------------------

    pub(crate) fn row_uid(rc: &RowConfig) -> u64 {
        match rc.kind {
            // A plugin may rename its row; it stays the same row.
            RowKind::Plugin => hash(&["row", "plugin", &rc.source]),
            _ => hash(&["row", &format!("{:?}", rc.kind), &rc.title]),
        }
    }

    /// The layout a row has now: its own if the user chose one, otherwise its kind's, with a
    /// spotlight only where the user has let rows have one, and, for a plugin's row, only if
    /// the plugin asked for it.
    pub(crate) fn shape_of(&self, rc: &RowConfig) -> Shape {
        let allowed = self.cfg.look.spotlight == crate::config::Spotlight::On
            && match rc.kind {
                RowKind::Plugin => self.plugin_rows.iter().any(|r| r.source == rc.source && r.spotlight),
                _ => true,
            };
        rc.shape(allowed)
    }

    pub(crate) fn row_title(&self, rc: &RowConfig) -> String {
        match rc.kind {
            RowKind::Favourites => self.s.get("row.favourites").into(),
            RowKind::Continue => self.s.get("row.continue").into(),
            RowKind::Apps => self.s.get("row.apps").into(),
            RowKind::Phone => self.s.get("row.phone").into(),
            RowKind::Inputs => self.s.get("row.inputs").into(),
            RowKind::Custom => rc.title.clone(),
            RowKind::Plugin => {
                let live = self.plugin_rows.iter().find(|r| r.source == rc.source).map(|r| r.title.as_str());
                live.filter(|t| !t.is_empty()).unwrap_or(&rc.title).to_string()
            }
        }
    }

    fn sorted(&self, kind: AppKind) -> Vec<Tile> {
        let mut list: Vec<&App> =
            self.apps.iter().filter(|a| a.kind == kind && !self.cfg.hidden.contains(&a.key)).collect();
        list.sort_by_cached_key(|a| (a.label.to_lowercase(), a.key.clone()));
        match self.cfg.sort {
            Sort::Name => {}
            Sort::Used => {
                list.sort_by_key(|a| Reverse(self.cfg.launches.get(&a.key).copied().unwrap_or(0)));
            }
            Sort::Manual => {
                // Apps installed since the order was made go at the end, by name.
                let place: HashMap<&str, usize> =
                    self.cfg.order.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
                list.sort_by_key(|a| place.get(a.key.as_str()).copied().unwrap_or(usize::MAX));
            }
        }
        list.into_iter().map(Tile::app).collect()
    }

    pub(crate) fn tiles_for(&self, rc: &RowConfig) -> Vec<Tile> {
        match rc.kind {
            RowKind::Favourites | RowKind::Custom => {
                rc.apps.iter().filter_map(|k| self.apps.iter().find(|a| &a.key == k)).map(Tile::app).collect()
            }
            RowKind::Apps => self.sorted(AppKind::Tv),
            RowKind::Phone => self.sorted(AppKind::Phone),
            RowKind::Continue => self.programs.iter().map(Tile::program).collect(),
            RowKind::Inputs => self.inputs.iter().map(Tile::input).collect(),
            RowKind::Plugin => self
                .plugin_rows
                .iter()
                .find(|r| r.source == rc.source)
                .map(|r| r.items.iter().map(Tile::program).collect())
                .unwrap_or_default(),
        }
    }

    /// Recomputes the rows after content or settings change, keeping focus on the same card
    /// wherever it went.
    pub(crate) fn rebuild(&mut self, now: Time) {
        let old = std::mem::take(&mut self.rows);
        let was = match self.at {
            At::Row(r) => old.get(r).map(|row| row.uid),
            At::Bar(_) => None,
        };
        let halo = self.halo_on();
        let drafts: Vec<Draft> = if halo {
            self.halo_rows()
        } else {
            let shown = self.cfg.rows.iter().enumerate().filter(|(_, rc)| rc.shown);
            let draft = |(i, rc): (usize, &RowConfig)| {
                (i, Self::row_uid(rc), rc.kind, self.row_title(rc), self.tiles_for(rc))
            };
            shown.map(draft).filter(|d| !d.4.is_empty()).collect()
        };
        let mut rows = Vec::with_capacity(drafts.len());
        for (cfg, uid, kind, title, tiles) in drafts {
            let before = old.iter().find(|o| o.uid == uid);
            let focus = before.map_or(0, |o| {
                let id = o.tiles[o.focus].id;
                tiles.iter().position(|t| t.id == id).unwrap_or(o.focus.min(tiles.len() - 1))
            });
            let shape = if halo { Shape::Strip } else { self.shape_of(&self.cfg.rows[cfg]) };
            let across = match shape {
                Shape::Strip | Shape::Spotlight => tiles.len(),
                Shape::Grid => self.m.columns,
            };
            // Scrolled in pixels or in cards: a row that changed shape starts again.
            let kept = before.filter(|o| o.shape == shape).map_or(0.0, |o| o.scroll.target());
            let scroll = match shape {
                Shape::Spotlight => Spring::new(kept, 0.30, 0.004),
                _ => Spring::new(kept, 0.28, 0.3),
            };
            let mut row = Row { cfg, uid, kind, shape, title, tiles, across, focus, scroll };
            row.scroll.jump(row.aim(&self.m));
            rows.push(row);
        }
        self.rows = rows;
        if let At::Row(r) = self.at {
            let kept = was.and_then(|uid| self.rows.iter().position(|row| row.uid == uid));
            let last = self.rows.len().saturating_sub(1);
            self.at = At::Row(if self.touched { kept.unwrap_or(r.min(last)) } else { 0 });
        }
        // A menu about an app that has just been uninstalled has nothing left to act on.
        let gone = |p: &Panel| match &p.page {
            Page::Tile { tile, .. } => tile.app_key().is_some_and(|k| self.apps.iter().all(|a| a.key != k)),
            _ => false,
        };
        if self.overlays.iter().any(|o| matches!(o, Overlay::Panel(p) if gone(p))) {
            self.close_all(now);
        }
        self.refocus(now, true);
    }

    /// Sizes changed: lay everything out again and replace art that no longer fits.
    pub(crate) fn restyle(&mut self, now: Time) {
        let m = Metrics::new(self.size.0, self.size.1, &self.cfg.look);
        let fits = (m.art_w, m.art_h, m.art_radius) == (self.m.art_w, self.m.art_h, self.m.art_radius);
        self.m = m;
        if !fits {
            self.evict(|_| true);
            self.asked.clear();
        }
        self.rebuild(now);
    }

    pub(crate) fn pick_up(&mut self, now: Time, key: String) {
        self.close_all(now);
        self.overlays.push(Overlay::Moving { key });
        self.dirty = true;
    }

    fn put_down(&mut self) {
        self.overlays.pop();
        self.changed();
    }

    /// Moves the picked-up app one place along, one line up or down, or into the next row
    /// the user curates.
    fn carry(&mut self, now: Time, dx: i32, dy: i32) {
        let Some(Overlay::Moving { key }) = self.overlays.last() else { return };
        let key = key.clone();
        let At::Row(r) = self.at else { return };
        let row = &self.rows[r];
        let (cfg, (line, _)) = (row.cfg, row.cell(row.focus));
        let curated = self.cfg.rows[cfg].curated();
        let last = row.tiles.len() as i32 - 1;
        let to = match row.focus as i32 + dx + dy * row.across as i32 {
            // Moving along carries on from one line to the next.
            to if (0..=last).contains(&to) => Some(to as usize),
            // The last line may be too short to have a place straight below.
            _ if dy > 0 && line + 1 < row.lines() => Some(last as usize),
            _ if dx != 0 => return,
            _ => None,
        };
        if let Some(to) = to {
            let keys: Vec<String> = row.tiles.iter().filter_map(|t| t.app_key().map(String::from)).collect();
            let Some(other) = keys.get(to) else { return };
            let list = if curated {
                &mut self.cfg.rows[cfg].apps
            } else {
                if self.cfg.sort != Sort::Manual {
                    // Freeze what is on screen as the starting point.
                    let all = self.sorted(AppKind::Tv).into_iter().chain(self.sorted(AppKind::Phone));
                    self.cfg.order = all.filter_map(|t| t.app_key().map(String::from)).collect();
                    self.cfg.sort = Sort::Manual;
                }
                for k in [&key, other] {
                    if !self.cfg.order.contains(k) {
                        self.cfg.order.push(k.clone());
                    }
                }
                &mut self.cfg.order
            };
            let a = list.iter().position(|k| *k == key);
            let b = list.iter().position(|k| k == other);
            if let (Some(a), Some(b)) = (a, b) {
                // Rotate rather than swap: apps that are not installed may sit in between.
                let k = list.remove(a);
                list.insert(b, k);
            }
        } else if curated {
            let mut n = r as i32 + dy;
            while n >= 0 && (n as usize) < self.rows.len() {
                let target = self.rows[n as usize].cfg;
                let there = &self.cfg.rows[target];
                if there.curated() && !there.apps.contains(&key) {
                    let at = self.rows[n as usize].focus.min(there.apps.len());
                    self.cfg.rows[cfg].apps.retain(|k| *k != key);
                    self.cfg.rows[target].apps.insert(at, key.clone());
                    self.rows[n as usize].focus = at;
                    self.at = At::Row(n as usize);
                    break;
                }
                n += dy;
            }
        }
        self.rebuild(now);
        self.focus_app(now, &key);
    }

    /// Puts focus on an app within the current row.
    fn focus_app(&mut self, now: Time, key: &str) {
        if let At::Row(r) = self.at
            && let Some(row) = self.rows.get_mut(r)
            && let Some(i) = row.tiles.iter().position(|t| t.app_key() == Some(key))
        {
            row.focus = i;
        }
        self.refocus(now, false);
    }

    fn bind_key(&mut self, now: Time, key: Key) {
        let Some(Overlay::Bind { key: app, label }) = self.overlays.last() else { return };
        let (app, label) = (app.clone(), label.clone());
        if key.assignable() {
            // One button per app: assigning a new one lets go of the old.
            self.cfg.shortcuts.retain(|_, a| *a != app);
            self.cfg.shortcuts.insert(key.name().into(), app);
            self.changed();
            let text = self.s.with("toast.bound", &label);
            self.say(now, text);
        } else if key != Key::Back {
            return;
        }
        self.overlays.pop();
        self.dirty = true;
    }

    // ----- PIN --------------------------------------------------------------------------

    /// Opens a page, asking for the PIN first if settings are locked.
    pub(crate) fn guarded(&mut self, now: Time, page: Page) {
        if self.cfg.lock_settings && !self.unlocked {
            self.ask_pin(After::Open(page));
        } else {
            self.open(now, page);
        }
    }

    pub(crate) fn ask_pin(&mut self, after: After) {
        self.overlays.push(Overlay::Pin(PinPad {
            digits: Vec::new(),
            at: (1, 1),
            after,
            wrong: false,
            shake: Spring::new(0.0, 0.3, 0.3),
        }));
        self.dirty = true;
    }

    fn pin_key(&mut self, now: Time, key: Key) {
        let Some(Overlay::Pin(p)) = self.overlays.last_mut() else { return };
        let (x, y) = p.at;
        match key {
            Key::Left if y < 3 => p.at.0 = x.saturating_sub(1),
            Key::Right if y < 3 => p.at.0 = (x + 1).min(2),
            Key::Up => p.at.1 = y.saturating_sub(1),
            // Zero sits alone in the middle of the bottom row.
            Key::Down => p.at = if y >= 2 { (1, 3) } else { (x, y + 1) },
            Key::Digit(d) => return self.pin_digit(now, d),
            Key::Back => {
                if p.digits.pop().is_none() {
                    self.overlays.pop();
                }
            }
            _ => return,
        }
        self.dirty = true;
    }

    fn pin_digit(&mut self, now: Time, digit: u8) {
        self.dirty = true;
        let waiting = now < self.wrong_until;
        let Some(Overlay::Pin(p)) = self.overlays.last_mut() else { return };
        if waiting {
            return;
        }
        p.wrong = false;
        p.digits.push(digit);
        if p.digits.len() < Pin::LEN {
            return;
        }
        let digits = std::mem::take(&mut p.digits);
        let after = p.after.clone();
        match after {
            After::Choose => p.after = After::Confirm(digits),
            After::Confirm(first) if first == digits => {
                self.overlays.pop();
                // Any varying value will do for a salt that only hides equal PINs.
                let salt = hash(&[&self.cfg.save()]) ^ now.to_bits();
                self.cfg.pin = Some(Pin::new(&digits, salt));
                self.unlocked = true;
                self.changed();
                self.refresh_panel();
            }
            After::Confirm(_) => {
                p.after = After::Choose;
                self.wrong_pin(now);
            }
            After::Launch(_) | After::Open(_) => {
                if !self.cfg.pin.as_ref().is_some_and(|pin| pin.matches(&digits)) {
                    self.wrong += 1;
                    if self.wrong >= WRONG_LIMIT {
                        self.wrong = 0;
                        self.wrong_until = now + WRONG_WAIT;
                    }
                    return self.wrong_pin(now);
                }
                self.wrong = 0;
                self.unlocked = true;
                self.overlays.pop();
                match after {
                    After::Launch(tile) => self.launch(now, *tile),
                    After::Open(page) => self.open(now, page),
                    _ => {}
                }
            }
        }
    }

    fn wrong_pin(&mut self, now: Time) {
        let push = self.m.px(700.0);
        let full = self.cfg.look.motion == Motion::Full;
        if let Some(Overlay::Pin(p)) = self.overlays.last_mut() {
            p.wrong = true;
            if full {
                p.shake.kick(now, push);
            }
        }
    }

    pub(crate) fn pin_wait(&self, now: Time) -> Option<u32> {
        (now < self.wrong_until).then(|| (self.wrong_until - now).ceil() as u32)
    }

    // ----- Textures and time --------------------------------------------------------------

    pub(crate) fn say(&mut self, now: Time, text: String) {
        self.say_for(now, text, TOAST_TIME);
    }

    fn say_for(&mut self, now: Time, text: String, time: Time) {
        self.toast = Some((text, now + time));
        self.dirty = true;
    }

    fn create_texture(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> TexId {
        let id = self.next_tex;
        self.next_tex += 1;
        self.uploads.push(Upload::Create { id, w, h, rgba });
        id
    }

    fn forget_art(&mut self, tile: u64) {
        self.asked.remove(&tile);
        if let Some(t) = self.art.remove(&tile) {
            self.uploads.push(Upload::Delete { id: t.tex });
        }
    }

    /// How many cards' artwork to keep. Whatever the budget, that is at least a screenful of
    /// the smallest cards: dropping what is about to be needed again only costs time.
    pub fn art_limit(&self) -> usize {
        // Posters are bigger than cards, and there are never more than a few on screen.
        let (m, least) = if self.halo_on() { (self.m.for_art(ArtKind::Poster), 24) } else { (self.m, 48) };
        let card = (m.art_w * m.art_h * 4).max(1) as usize;
        (self.host.art_bytes / card).max(least)
    }

    pub(crate) fn evict(&mut self, unwanted: impl Fn(&Texture) -> bool) {
        let gone: Vec<u64> = self.art.iter().filter(|(_, t)| unwanted(t)).map(|(&k, _)| k).collect();
        gone.into_iter().for_each(|k| self.forget_art(k));
    }

    pub(crate) fn forget_texts(&mut self) {
        for (_, t) in self.texts.drain() {
            if let Some(t) = t {
                self.uploads.push(Upload::Delete { id: t.tex });
            }
        }
    }

    fn drop_wallpaper(&mut self) {
        if let Some(id) = self.wall.take() {
            self.uploads.push(Upload::Delete { id });
        }
    }

    /// Asks for the picture when it is wanted, and frees its memory when it is not.
    pub(crate) fn want_wallpaper(&mut self) {
        if self.cfg.look.wall != Wall::Picture {
            self.drop_wallpaper();
        } else if self.wall.is_none() {
            let (w, h) = self.size;
            self.emit(Effect::NeedWallpaper { w, h });
        }
    }

    pub(crate) fn set_look(&mut self, now: Time, look: Look) {
        self.cfg.look = look;
        self.changed();
        self.want_wallpaper();
        self.restyle(now);
    }

    /// Whether anything is travelling, as opposed to waiting to be drawn once.
    pub fn moving(&self) -> bool {
        let l = &self.light;
        self.scroll_y.moving()
            || self.slide.moving()
            || (self.halo_on() && self.halo.moving())
            || l.x.moving()
            || l.y.moving()
            || l.rgb.iter().any(Spring::moving)
            || self.pops.iter().any(|p| p.s.moving())
            || self.rows.iter().any(|r| r.scroll.moving())
            || self.overlays.iter().any(|o| match o {
                Overlay::Panel(p) => p.scroll.moving(),
                Overlay::Pin(p) => p.shake.moving(),
                _ => false,
            })
    }

    /// Advances every spring, retiring those that have arrived.
    pub(crate) fn tick(&mut self, now: Time) {
        match self.turn_due() {
            Some(due) if now >= due => self.turn(now),
            Some(_) => {}
            // The wait starts again from the moment spotlights have a reason to turn.
            None => self.turn_from = Some(now),
        }
        if self.halo_on() {
            self.tick_halo(now);
        }
        self.scroll_y.tick(now);
        self.slide.tick(now);
        self.light.x.tick(now);
        self.light.y.tick(now);
        for s in &mut self.light.rgb {
            s.tick(now);
        }
        for p in &mut self.pops {
            p.s.tick(now);
        }
        self.pops.retain(|p| p.s.moving() || p.s.target() > 0.0);
        for r in &mut self.rows {
            r.scroll.tick(now);
        }
        for o in &mut self.overlays {
            match o {
                Overlay::Panel(p) => drop(p.scroll.tick(now)),
                Overlay::Pin(p) => drop(p.shake.tick(now)),
                _ => {}
            }
        }
        if !self.slide.moving() && self.slide.target() == 0.0 {
            self.leaving = None;
        }
        if self.toast.as_ref().is_some_and(|t| t.1 <= now) {
            self.toast = None;
        }
        self.dirty = false;
    }

    pub fn next_frame(&self, now: Time) -> Next {
        if self.dirty || self.moving() {
            return Next::Now;
        }
        // Art fades in over a few frames after it arrives, and the last of them must show it
        // whole. That depends on when the last frame was built for, not on the time now: a
        // slow frame can land just short of the end, with the question asked just after it.
        if self.art.values().any(|t| t.seen == self.frames && self.drawn_at < t.born + FADE_IN) {
            return Next::Now;
        }
        let toast = self.toast.as_ref().map(|t| t.1);
        // While the PIN pad is refusing input it counts down once a second.
        let pin = matches!(self.overlays.last(), Some(Overlay::Pin(_)))
            .then(|| self.pin_wait(now))
            .flatten()
            .map(|left| self.wrong_until - (left - 1) as Time);
        match [toast, pin, self.turn_due()].into_iter().flatten().reduce(Time::min) {
            // A host that woke late, or was asked after the time had passed, draws at once
            // rather than wait for a moment that has gone.
            Some(t) if t <= now => Next::Now,
            Some(t) => Next::At(t),
            None => Next::Idle,
        }
    }
}
