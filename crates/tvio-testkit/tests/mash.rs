//! A toddler with the remote. A launcher that crashes leaves the TV without a home screen,
//! so no sequence of buttons, in any setup, may ever break it.

use tvio_core::config::{CardSize, Config, Corners, Edge, Labels, Layout, Look, Motion, Wall};
use tvio_core::{Key, Phase};
use tvio_testkit::{Driver, Headless, demo};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % sides as u64) as usize
    }
}

const KEYS: [Key; 18] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Ok,
    Key::Ok,
    Key::Back,
    Key::Menu,
    Key::Home,
    Key::PageUp,
    Key::PageDown,
    Key::Digit(1),
    Key::Settings,
    Key::Hud,
];

fn mash(seed: u64, presses: usize) {
    let mut dice = Dice(seed);
    let sizes = [(1920, 1080), (1280, 720), (3840, 2160), (1920, 1200), (720, 576), (2560, 1080)];
    let (w, h) = sizes[dice.roll(sizes.len())];
    let look = Look {
        cards: CardSize::ALL[dice.roll(3)],
        corners: Corners::ALL[dice.roll(3)],
        edge: Edge::ALL[dice.roll(3)],
        labels: Labels::ALL[dice.roll(2)],
        motion: Motion::ALL[dice.roll(2)],
        wall: Wall::ALL[dice.roll(3)],
        layout: Layout::ALL[dice.roll(2)],
        ..Look::default()
    };
    let mut cfg = Config { look, ..Config::default() };
    if dice.roll(2) == 0 {
        cfg.plugins.insert(demo::PLUGIN.into());
    }
    let mut d = Headless::with(w, h, cfg);
    let mut trail = Vec::new();
    for _ in 0..presses {
        let key = KEYS[dice.roll(KEYS.len())];
        trail.push(key.name());
        let context = || format!("seed {seed}, last presses {:?}", &trail[trail.len().saturating_sub(12)..]);
        match dice.roll(12) {
            // Buttons pressed faster than the screen can keep up.
            0 => {
                for _ in 0..dice.roll(20) {
                    d.launcher.key(d.now, key, Phase::Repeat);
                    d.step();
                }
            }
            // Half a press: the other half went to another app.
            1 => {
                let phase = if dice.roll(2) == 0 { Phase::Down } else { Phase::Up };
                d.launcher.key(d.now, key, phase);
            }
            // Apps come and go while menus are open.
            2 => {
                let mut apps = demo::apps();
                let drop = dice.roll(apps.len());
                apps.truncate(apps.len() - drop);
                d.launcher.set_apps(d.now, apps);
            }
            3 => {
                let programs = if dice.roll(2) == 0 { Vec::new() } else { demo::programs() };
                d.launcher.set_programs(d.now, programs);
            }
            4 => d.launcher.paused(d.now),
            5 => d.launcher.trim(),
            // The network comes and goes.
            6 => {
                let online = dice.roll(2) == 0;
                d.launcher.set_online(d.now, online);
            }
            n => d.press(key, n == 7).unwrap(),
        }
        d.settle();
        let v = d.view().unwrap();
        assert!(v.rows.iter().all(|r| r.index < r.cards.len()), "{}", context());
        if v.screen == "home" && !v.rows.is_empty() {
            assert!(!v.focus.is_empty(), "nothing has focus: {}", context());
        }
        assert!(v.quads < 1500 || v.screen == "pattern", "{} quads: {}", v.quads, context());
        if let Some([left, top, right, bottom]) = v.card {
            let seen = left >= 0.0 && top >= 0.0 && right <= w as f32 && bottom <= h as f32;
            assert!(seen, "the selected card is off the {w}x{h} screen, at {:?}: {}", v.card, context());
        }
    }
    // The picture is only drawn at the end; the reference renderer checks every texture.
    d.picture().unwrap();
    let saved = d.saved.clone().unwrap_or_default();
    if !saved.is_empty() {
        Config::parse(&saved).unwrap_or_else(|e| panic!("saved unreadable settings: {e}, seed {seed}"));
    }
}

#[test]
fn no_sequence_of_buttons_breaks_it() {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(16)) as u64;
    std::thread::scope(|s| {
        for t in 0..threads {
            s.spawn(move || (0..6).for_each(|i| mash(t * 1000 + i, 400)));
        }
    });
}

#[test]
fn an_empty_tv_still_has_a_working_home_screen() {
    let mut d = Headless::new(1920, 1080);
    d.launcher.set_apps(d.now, Vec::new());
    d.launcher.set_inputs(d.now, Vec::new());
    d.launcher.set_programs(d.now, Vec::new());
    d.settle();
    for key in KEYS {
        d.press(key, false).unwrap();
        d.press(key, true).unwrap();
    }
    d.press(Key::Home, false).unwrap();
    d.press(Key::Up, false).unwrap();
    assert_eq!(d.view().unwrap().focus, "settings");
}
