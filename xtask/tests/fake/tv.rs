//! A made-up television's state, kept in a file between one run of the fake adb and the next.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One page a launcher shows before its home screen.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    /// The app it belongs to.
    pub app: String,
    /// Whether it is on that app's own home screen, and not before it.
    pub home: bool,
    /// Its buttons, from top to bottom.
    pub buttons: Vec<String>,
    /// Which button has focus, if any does yet.
    pub focus: Option<usize>,
    /// Boxes to tick, below each other: whether each is ticked.
    pub boxes: Vec<bool>,
    /// How many boxes it lets anyone tick.
    pub room: usize,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Tv {
    /// What `adb devices -l` says, below its heading.
    pub devices: String,
    pub awake: bool,
    /// What the Home button opens.
    pub home: String,
    /// Keeps its own home screen, whatever it is told.
    pub stubborn: bool,
    pub services: String,
    pub front: String,
    /// The local port where a development build answers.
    pub port: u16,
    /// The versions of the apps that are installed.
    pub installed: BTreeMap<String, String>,
    pub ticks: u32,
    pub props: BTreeMap<String, String>,
    pub pages: Vec<Page>,
    /// Lines the graphics probe prints.
    pub probe: String,
}

impl Default for Tv {
    fn default() -> Self {
        let props = [
            ("ro.build.version.sdk", "34"),
            ("ro.build.version.release", "14"),
            ("ro.product.cpu.abilist", "x86_64,arm64-v8a"),
            ("ro.product.manufacturer", "Maker"),
            ("ro.product.model", "Box"),
            ("ro.board.platform", "board"),
            ("sys.boot_completed", "1"),
        ];
        Self {
            devices: "tv:5555 device product:box model:Test_Box\n".into(),
            awake: true,
            home: "com.google.home/.Home".into(),
            stubborn: false,
            services: "null".into(),
            front: String::new(),
            port: 0,
            installed: BTreeMap::new(),
            ticks: 0,
            props: props.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            pages: Vec::new(),
            probe: "GPU: made up\nexit 0".into(),
        }
    }
}

impl Tv {
    pub fn load(dir: &Path) -> Tv {
        let text = std::fs::read_to_string(dir.join("tv.toml")).expect("the television's state");
        toml::from_str(&text).expect("the television's state reads")
    }

    pub fn save(&self, dir: &Path) {
        // Swapped in whole, so that nobody reads half of it.
        let new = dir.join(format!("tv-{}.new", std::process::id()));
        std::fs::write(&new, toml::to_string(self).expect("state")).expect("state is written");
        std::fs::rename(new, dir.join("tv.toml")).expect("state is replaced");
    }
}
