//! User settings, saved as readable JSON so a backup can be inspected, edited and shared.

use crate::color::{Pen, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Favourites,
    Continue,
    Apps,
    /// Installed apps with no TV interface, such as sideloaded phone apps.
    Phone,
    Inputs,
    Custom,
    /// Titles offered by a plugin: another app the user has switched on in Settings.
    Plugin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowConfig {
    pub kind: RowKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    #[serde(default = "yes")]
    pub shown: bool,
    /// The user's choice, if they made one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// For a plugin's row: `package/row`, as the plugin names it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

fn yes() -> bool {
    true
}

impl RowConfig {
    pub fn builtin(kind: RowKind) -> Self {
        Self { kind, title: String::new(), apps: Vec::new(), shown: true, shape: None, source: String::new() }
    }

    /// A row for one of a plugin's lists.
    pub fn plugin(source: &str, title: &str) -> Self {
        Self { title: title.into(), source: source.into(), ..Self::builtin(RowKind::Plugin) }
    }

    /// The plugin a plugin's row comes from.
    pub fn plugin_package(&self) -> Option<&str> {
        (self.kind == RowKind::Plugin).then(|| self.source.split('/').next().unwrap_or_default())
    }

    /// The user's choice, or else: rows that hold everything installed can get very long,
    /// so those start out as grids, and rows of titles become a spotlight only where the
    /// user has let them (`spotlight`).
    pub fn shape(&self, spotlight: bool) -> Shape {
        self.shape.filter(|s| self.shapes().contains(s)).unwrap_or(match self.kind {
            RowKind::Apps | RowKind::Phone => Shape::Grid,
            RowKind::Continue | RowKind::Plugin if spotlight => Shape::Spotlight,
            _ => Shape::Strip,
        })
    }

    /// The layouts this row can have: a spotlight needs titles with artwork worth seeing big.
    pub fn shapes(&self) -> &'static [Shape] {
        match self.kind {
            RowKind::Continue | RowKind::Plugin => Shape::ALL,
            _ => &[Shape::Strip, Shape::Grid],
        }
    }

    /// Whether the user decides what goes in this row and in which order.
    pub fn curated(&self) -> bool {
        matches!(self.kind, RowKind::Favourites | RowKind::Custom)
    }
}

/// Declares a setting whose values are cycled through with left and right.
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $key:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vm])* $v),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$v),+];
            /// Key of the display name in the string table.
            pub fn key(self) -> &'static str { match self { $(Self::$v => $key),+ } }
            pub fn step(self, by: i32) -> Self {
                let i = Self::ALL.iter().position(|&v| v == self).unwrap_or(0) as i32;
                Self::ALL[(i + by).rem_euclid(Self::ALL.len() as i32) as usize]
            }
        }
    };
}

choice!(
    /// What a row does with more cards than fit across the screen: scroll sideways, carry on
    /// below, or show one title large with the rest fanned out behind it.
    Shape { #[default] Strip = "shape.strip", Grid = "shape.grid", Spotlight = "shape.spotlight" }
);
choice!(CardSize { Small = "size.small", #[default] Medium = "size.medium", Large = "size.large" });
choice!(Corners { Square = "corners.square", #[default] Soft = "corners.soft", Round = "corners.round" });
choice!(
    /// What sits behind the cards.
    Wall { #[default] Light = "wall.light", Picture = "wall.picture", Solid = "wall.solid" }
);
choice!(RingColor { #[default] App = "ring.app", Accent = "ring.accent" });
choice!(Labels { #[default] Focused = "labels.focused", Always = "labels.always" });
choice!(
    /// Space left at the screen edge. Many TVs crop the picture unless told not to.
    Edge { None = "edge.none", Small = "edge.small", #[default] Safe = "edge.safe" }
);
choice!(Motion { #[default] Full = "motion.full", Reduced = "motion.reduced" });
choice!(
    /// The colours of the wall, panels and empty cards.
    Palette {
        #[default]
        Ember = "palette.ember",
        Midnight = "palette.midnight",
        Forest = "palette.forest",
        Plum = "palette.plum",
        Graphite = "palette.graphite",
        /// The one light set: dark text on warm off-white, for bright rooms.
        Linen = "palette.linen",
    }
);
choice!(
    /// Whether rows of titles may show as a spotlight: one large, the rest fanned behind,
    /// with its details beside it. Off unless the user wants it.
    Spotlight { #[default] Off = "value.off", On = "value.on" }
);
choice!(
    /// Whether a spotlight moves on to its next title by itself, and how often. Off unless
    /// the user wants it, because every turn wakes the screen to draw.
    Turn {
        #[default]
        Off = "value.off",
        #[serde(rename = "5s")]
        Five = "turn.five",
        #[serde(rename = "8s")]
        Eight = "turn.eight",
        #[serde(rename = "12s")]
        Twelve = "turn.twelve",
    }
);

choice!(
    /// How the whole screen is arranged: rows of cards, or Halo's ring of posters with one
    /// title's details beside it and a dock of apps below.
    Layout { #[default] Rows = "layout.rows", Halo = "layout.halo" }
);

impl Turn {
    /// Seconds between turns, or `None` for a spotlight that stays where it is put.
    pub fn every(self) -> Option<f64> {
        match self {
            Turn::Off => None,
            Turn::Five => Some(5.0),
            Turn::Eight => Some(8.0),
            Turn::Twelve => Some(12.0),
        }
    }
}

impl Palette {
    /// The wall, panels, and cards without artwork. The dark sets are all near-black, so lit
    /// areas read as light rather than paint. Linen is off-white rather than white, which
    /// would glare in a dim room, with panels lighter than the wall and empty cards darker.
    pub fn colors(self) -> [Rgb; 3] {
        match self {
            Palette::Ember => [Rgb(15, 14, 14), Rgb(28, 27, 28), Rgb(44, 42, 43)],
            Palette::Midnight => [Rgb(9, 12, 21), Rgb(20, 25, 40), Rgb(35, 42, 62)],
            Palette::Forest => [Rgb(9, 15, 12), Rgb(20, 30, 25), Rgb(35, 48, 41)],
            Palette::Plum => [Rgb(15, 10, 19), Rgb(30, 22, 37), Rgb(49, 37, 58)],
            Palette::Graphite => [Rgb(17, 17, 18), Rgb(32, 32, 34), Rgb(50, 50, 53)],
            Palette::Linen => [Rgb(234, 230, 222), Rgb(248, 246, 241), Rgb(216, 210, 199)],
        }
    }

    /// Text and icons on the wall, panels and empty cards.
    pub fn pen(self) -> Pen {
        match self {
            Palette::Linen => Pen { ink: Rgb(30, 27, 24), paper: true },
            _ => Pen::NIGHT,
        }
    }
}
choice!(Sort { #[default] Name = "sort.name", Used = "sort.used", Manual = "sort.manual" });

pub const ACCENTS: &[(&str, Rgb)] = &[
    ("accent.lamp", Rgb(255, 180, 84)),
    ("accent.coral", Rgb(255, 126, 103)),
    ("accent.rose", Rgb(244, 139, 170)),
    ("accent.violet", Rgb(178, 140, 255)),
    ("accent.sky", Rgb(122, 190, 255)),
    ("accent.mint", Rgb(118, 219, 170)),
    ("accent.paper", Rgb(236, 232, 222)),
    // Deep enough to stand out on a light wall, and to carry white text.
    ("accent.indigo", Rgb(46, 84, 178)),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub accent: Rgb,
    pub wall: Wall,
    pub cards: CardSize,
    pub corners: Corners,
    pub ring: RingColor,
    pub labels: Labels,
    pub edge: Edge,
    pub motion: Motion,
    pub palette: Palette,
    pub spotlight: Spotlight,
    pub layout: Layout,
    /// Whether spotlights turn by themselves. Not part of any theme: like motion, it is
    /// about the person watching, not about taste.
    pub turn: Turn,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            accent: ACCENTS[0].1,
            wall: Wall::default(),
            cards: CardSize::default(),
            corners: Corners::default(),
            ring: RingColor::default(),
            labels: Labels::default(),
            edge: Edge::default(),
            motion: Motion::default(),
            palette: Palette::default(),
            spotlight: Spotlight::default(),
            layout: Layout::default(),
            turn: Turn::default(),
        }
    }
}

fn accent(key: &str) -> Rgb {
    ACCENTS.iter().find(|a| a.0 == key).map_or(ACCENTS[0].1, |a| a.1)
}

/// A named look: colours, accent, backdrop, cards and whether to use the spotlight, set in
/// one go. Screen margin, motion and whether spotlights turn are left as they were: they are
/// about the television and the person, not about taste.
pub struct Theme {
    pub key: &'static str,
    pub palette: Palette,
    pub accent: &'static str,
    pub wall: Wall,
    pub cards: CardSize,
    pub corners: Corners,
    pub labels: Labels,
    pub ring: RingColor,
    pub spotlight: Spotlight,
    pub layout: Layout,
}

pub const THEMES: &[Theme] = &[
    Theme {
        key: "theme.lamp",
        palette: Palette::Ember,
        accent: "accent.lamp",
        wall: Wall::Light,
        cards: CardSize::Medium,
        corners: Corners::Soft,
        labels: Labels::Focused,
        ring: RingColor::App,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
    Theme {
        key: "theme.midnight",
        palette: Palette::Midnight,
        accent: "accent.sky",
        wall: Wall::Light,
        cards: CardSize::Medium,
        corners: Corners::Round,
        labels: Labels::Focused,
        ring: RingColor::Accent,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
    Theme {
        key: "theme.forest",
        palette: Palette::Forest,
        accent: "accent.mint",
        wall: Wall::Light,
        cards: CardSize::Small,
        corners: Corners::Soft,
        labels: Labels::Always,
        ring: RingColor::Accent,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
    Theme {
        key: "theme.cinema",
        palette: Palette::Graphite,
        accent: "accent.paper",
        wall: Wall::Solid,
        cards: CardSize::Large,
        corners: Corners::Square,
        labels: Labels::Focused,
        ring: RingColor::Accent,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
    Theme {
        key: "theme.halo",
        palette: Palette::Midnight,
        accent: "accent.sky",
        wall: Wall::Light,
        cards: CardSize::Medium,
        corners: Corners::Round,
        labels: Labels::Focused,
        ring: RingColor::App,
        spotlight: Spotlight::On,
        layout: Layout::Halo,
    },
    Theme {
        key: "theme.playroom",
        palette: Palette::Plum,
        accent: "accent.coral",
        wall: Wall::Light,
        cards: CardSize::Large,
        corners: Corners::Round,
        labels: Labels::Always,
        ring: RingColor::Accent,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
    Theme {
        key: "theme.linen",
        palette: Palette::Linen,
        accent: "accent.indigo",
        wall: Wall::Light,
        cards: CardSize::Medium,
        corners: Corners::Soft,
        labels: Labels::Focused,
        ring: RingColor::Accent,
        spotlight: Spotlight::Off,
        layout: Layout::Rows,
    },
];

impl Theme {
    /// This theme, keeping what `look` says about the screen margin and motion.
    pub fn applied(&self, look: &Look) -> Look {
        Look {
            accent: accent(self.accent),
            palette: self.palette,
            wall: self.wall,
            cards: self.cards,
            corners: self.corners,
            labels: self.labels,
            ring: self.ring,
            spotlight: self.spotlight,
            layout: self.layout,
            ..look.clone()
        }
    }

    /// Which theme a look is, if it is one.
    pub fn of(look: &Look) -> Option<usize> {
        THEMES.iter().position(|t| t.applied(look) == *look)
    }
}

/// A household lock, not a security boundary: the digest only stops the PIN being read at
/// a glance. Anyone with adb access can clear it, and it is never written to backups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    salt: u64,
    digest: u64,
}

impl Pin {
    pub const LEN: usize = 4;

    pub fn new(digits: &[u8], salt: u64) -> Self {
        Self { salt, digest: Self::digest(digits, salt) }
    }

    pub fn matches(&self, digits: &[u8]) -> bool {
        self.digest == Self::digest(digits, self.salt)
    }

    fn digest(digits: &[u8], salt: u64) -> u64 {
        let mut h = salt ^ 0xcbf2_9ce4_8422_2325;
        for _ in 0..1000 {
            for &d in digits {
                h = (h ^ d as u64).wrapping_mul(0x0100_0000_01b3).rotate_left(23);
            }
        }
        h
    }
}

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub look: Look,
    pub rows: Vec<RowConfig>,
    pub hidden: BTreeSet<String>,
    pub locked: BTreeSet<String>,
    pub sort: Sort,
    /// Hand-made order for the Apps and Phone rows, used when `sort` is `Manual`.
    pub order: Vec<String>,
    pub launches: BTreeMap<String, u32>,
    /// Remote-control button name to app.
    pub shortcuts: BTreeMap<String, String>,
    /// App opened once when the TV starts.
    pub start_app: Option<String>,
    pub lock_settings: bool,
    pub pin: Option<Pin>,
    /// Set once the user has found the options menu, so the hint can retire.
    pub menu_found: bool,
    /// Tvio catches the Home button on this device, so losing that is worth a word.
    pub catch_home: bool,
    /// Plugins the user has switched on, by package. Nothing from a plugin is shown, or
    /// even asked for, until it is here.
    pub plugins: BTreeSet<String>,
}

impl Default for Config {
    fn default() -> Self {
        use RowKind::*;
        Self {
            version: VERSION,
            look: Look::default(),
            // What can grow without limit goes last, where it pushes nothing out of reach.
            rows: [Favourites, Continue, Inputs, Apps, Phone].map(RowConfig::builtin).to_vec(),
            hidden: BTreeSet::new(),
            locked: BTreeSet::new(),
            sort: Sort::default(),
            order: Vec::new(),
            launches: BTreeMap::new(),
            shortcuts: BTreeMap::new(),
            start_app: None,
            lock_settings: false,
            pin: None,
            menu_found: false,
            catch_home: false,
            plugins: BTreeSet::new(),
        }
    }
}

impl Config {
    /// Reads saved settings. Anything unreadable falls back to defaults, because a launcher
    /// that refuses to start leaves the TV without a home screen.
    pub fn load(json: &str) -> Config {
        Self::parse(json).unwrap_or_default()
    }

    /// Strict form of [`Config::load`] for restoring a backup the user chose.
    pub fn parse(json: &str) -> Result<Config, serde_json::Error> {
        serde_json::from_str::<Config>(json).map(Config::repaired)
    }

    /// Puts back built-in rows an edited file may have dropped, and removes duplicates.
    fn repaired(mut self) -> Config {
        let mut seen = Vec::new();
        let mut sources = BTreeSet::new();
        let plugins = &self.plugins;
        self.rows.retain(|r| match r.kind {
            RowKind::Custom => true,
            // A plugin's row stays while its plugin is switched on, once.
            RowKind::Plugin => {
                r.plugin_package().is_some_and(|p| plugins.contains(p)) && sources.insert(r.source.clone())
            }
            kind => {
                !seen.contains(&kind) && {
                    seen.push(kind);
                    true
                }
            }
        });
        for row in Config::default().rows {
            if !seen.contains(&row.kind) {
                self.rows.push(row);
            }
        }
        self.version = VERSION;
        if self.pin.is_none() {
            // Without a PIN there would be no way to open what is locked.
            self.lock_settings = false;
            self.locked.clear();
        }
        self
    }

    pub fn save(&self) -> String {
        serde_json::to_string(self).expect("settings are plain data")
    }

    /// Settings as shared in a backup file: everything except the lock.
    pub fn backup(&self) -> String {
        let shared = Config {
            pin: None,
            lock_settings: false,
            locked: BTreeSet::new(),
            catch_home: false,
            ..self.clone()
        };
        serde_json::to_string_pretty(&shared).expect("settings are plain data")
    }

    pub fn favourites(&mut self) -> &mut Vec<String> {
        let i = self.rows.iter().position(|r| r.kind == RowKind::Favourites);
        let i = i.expect("repaired() keeps every built-in row");
        &mut self.rows[i].apps
    }

    pub fn is_favourite(&self, key: &str) -> bool {
        self.rows.iter().any(|r| r.kind == RowKind::Favourites && r.apps.iter().any(|a| a == key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut c = Config::default();
        c.favourites().push("a/b".into());
        c.look.accent = Rgb(1, 2, 3);
        c.pin = Some(Pin::new(&[1, 2, 3, 4], 99));
        c.locked.insert("a/b".into());
        assert_eq!(Config::load(&c.save()), c);
    }

    #[test]
    fn broken_files_fall_back_to_defaults() {
        for bad in ["", "{", "null", "[]", r#"{"look":{"accent":"mauve"}}"#] {
            assert_eq!(Config::load(bad), Config::default(), "{bad}");
        }
        assert!(Config::parse("{").is_err());
    }

    #[test]
    fn missing_and_duplicate_rows_are_repaired() {
        let c =
            Config::load(r#"{"rows":[{"kind":"apps"},{"kind":"apps"},{"kind":"custom","title":"Kids"}]}"#);
        let kinds: Vec<_> = c.rows.iter().map(|r| r.kind).collect();
        use RowKind::*;
        assert_eq!(kinds, [Apps, Custom, Favourites, Continue, Inputs, Phone]);
    }

    #[test]
    fn a_row_keeps_its_own_shape_only_once_chosen() {
        let c = Config::load(r#"{"rows":[{"kind":"apps","shape":"strip"},{"kind":"phone"}]}"#);
        assert_eq!((c.rows[0].shape(false), c.rows[1].shape(false)), (Shape::Strip, Shape::Grid));
        assert!(!Config::default().save().contains("shape"), "defaults stay out of the file");
    }

    #[test]
    fn only_rows_of_titles_become_a_spotlight_and_only_when_allowed() {
        let c = Config::default();
        let row = |k| c.rows.iter().find(|r| r.kind == k).unwrap();
        assert_eq!(row(RowKind::Continue).shape(false), Shape::Strip);
        assert_eq!(row(RowKind::Continue).shape(true), Shape::Spotlight);
        assert_eq!(row(RowKind::Apps).shape(true), Shape::Grid);
        // A spotlight written into a backup for a row that cannot have one is ignored.
        let apps = RowConfig { shape: Some(Shape::Spotlight), ..RowConfig::builtin(RowKind::Apps) };
        assert_eq!(apps.shape(true), Shape::Grid);
    }

    #[test]
    fn a_plugins_rows_go_when_it_is_switched_off() {
        let json = r#"{"plugins":["a.b"],"rows":[{"kind":"plugin","source":"a.b/one","title":"One"},
            {"kind":"plugin","source":"a.b/one"},{"kind":"plugin","source":"c.d/two"}]}"#;
        let c = Config::load(json);
        let sources: Vec<_> =
            c.rows.iter().filter(|r| r.kind == RowKind::Plugin).map(|r| &r.source).collect();
        assert_eq!(sources, ["a.b/one"]);
    }

    #[test]
    fn themes_are_recognised_and_keep_margin_and_motion() {
        let mine = Look { edge: Edge::None, motion: Motion::Reduced, ..Look::default() };
        assert_eq!(Theme::of(&mine), Some(0), "the default look is the first theme");
        for (i, t) in THEMES.iter().enumerate() {
            let l = t.applied(&mine);
            assert_eq!((l.edge, l.motion), (Edge::None, Motion::Reduced));
            assert_eq!(Theme::of(&l), Some(i), "{}", t.key);
        }
        let own = Look { accent: Rgb(1, 2, 3), ..Look::default() };
        assert_eq!(Theme::of(&own), None);
        assert!(THEMES.iter().all(|t| ACCENTS.iter().any(|a| a.0 == t.accent)));
    }

    #[test]
    fn a_lock_without_a_pin_cannot_shut_you_out() {
        let c = Config::load(r#"{"lock_settings":true,"locked":["a/b"]}"#);
        assert!(!c.lock_settings && c.locked.is_empty());
    }

    #[test]
    fn backups_leave_the_lock_out() {
        let c = Config { pin: Some(Pin::new(&[1, 2, 3, 4], 7)), lock_settings: true, ..Config::default() };
        let b = c.backup();
        assert!(!b.contains("digest") && b.contains("\"lock_settings\": false"));
    }

    #[test]
    fn pin_checks() {
        let p = Pin::new(&[4, 3, 2, 1], 1234);
        assert!(p.matches(&[4, 3, 2, 1]));
        assert!(!p.matches(&[1, 2, 3, 4]) && !p.matches(&[4, 3, 2]) && !p.matches(&[]));
    }

    #[test]
    fn a_turning_spotlight_is_kept_and_backed_up() {
        assert_eq!(Look::default().turn, Turn::Off, "nothing turns until asked");
        let mut c = Config::default();
        c.look.turn = Turn::Eight;
        assert_eq!(Config::load(&c.save()).look.turn, Turn::Eight);
        let b = c.backup();
        assert!(b.contains("\"turn\": \"8s\""), "{b}");
        assert_eq!(Config::parse(&b).unwrap().look.turn, Turn::Eight);
        // Older files have no such setting, and a theme leaves it alone.
        assert_eq!(Config::load(r#"{"look":{"spotlight":"on"}}"#).look.turn, Turn::Off);
        assert_eq!(THEMES[4].applied(&c.look).turn, Turn::Eight);
        assert_eq!(Turn::ALL.iter().filter_map(|t| t.every()).collect::<Vec<_>>(), [5.0, 8.0, 12.0]);
    }

    #[test]
    fn choices_wrap_both_ways() {
        assert_eq!(CardSize::Small.step(-1), CardSize::Large);
        assert_eq!(CardSize::Large.step(1), CardSize::Small);
    }
}
