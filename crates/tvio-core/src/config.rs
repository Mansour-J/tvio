//! User settings, saved as readable JSON so a backup can be inspected, edited and shared.

use crate::color::Rgb;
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
}

fn yes() -> bool {
    true
}

impl RowConfig {
    pub fn builtin(kind: RowKind) -> Self {
        Self { kind, title: String::new(), apps: Vec::new(), shown: true, shape: None }
    }

    /// Rows that hold everything installed can get very long, so those start out as grids.
    pub fn shape(&self) -> Shape {
        self.shape.unwrap_or(match self.kind {
            RowKind::Apps | RowKind::Phone => Shape::Grid,
            _ => Shape::Strip,
        })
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
    /// What a row does with more cards than fit across the screen: scroll sideways, or carry
    /// on below.
    Shape { #[default] Strip = "shape.strip", Grid = "shape.grid" }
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
choice!(Sort { #[default] Name = "sort.name", Used = "sort.used", Manual = "sort.manual" });

pub const ACCENTS: &[(&str, Rgb)] = &[
    ("accent.lamp", Rgb(255, 180, 84)),
    ("accent.coral", Rgb(255, 126, 103)),
    ("accent.rose", Rgb(244, 139, 170)),
    ("accent.sky", Rgb(122, 190, 255)),
    ("accent.mint", Rgb(118, 219, 170)),
    ("accent.paper", Rgb(236, 232, 222)),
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
        }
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
        self.rows.retain(|r| {
            r.kind == RowKind::Custom
                || (!seen.contains(&r.kind) && {
                    seen.push(r.kind);
                    true
                })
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
        assert_eq!((c.rows[0].shape(), c.rows[1].shape()), (Shape::Strip, Shape::Grid));
        assert!(!Config::default().save().contains("shape"), "defaults stay out of the file");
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
    fn choices_wrap_both_ways() {
        assert_eq!(CardSize::Small.step(-1), CardSize::Large);
        assert_eq!(CardSize::Large.step(1), CardSize::Small);
    }
}
