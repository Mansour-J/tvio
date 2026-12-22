//! Performance, written as rules that fail on any computer rather than as timings that
//! only mean something on one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use tvio_core::config::{CardSize, Config, Layout as Arrangement, Look, Motion, Spotlight, Turn};
use tvio_core::{HostInfo, Key, Next, Phase};
use tvio_testkit::{Driver, Headless, demo};

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations(f: impl FnOnce()) -> usize {
    let before = ALLOCATIONS.get();
    f();
    ALLOCATIONS.get() - before
}

#[test]
fn scrolling_allocates_nothing() {
    let mut d = Headless::new(1920, 1080);
    // Visit everything once so glyphs, art and buffers are warm.
    for key in [Key::Down, Key::Right, Key::Right, Key::Left, Key::Left, Key::Up] {
        d.press(key, false).unwrap();
    }
    for key in [Key::Down, Key::Right, Key::Right, Key::Left] {
        d.launcher.key(d.now, key, Phase::Down);
        d.launcher.key(d.now, key, Phase::Up);
        for i in 0..20 {
            d.now += 1.0 / 60.0;
            let n = allocations(|| {
                d.launcher.frame(d.now);
            });
            assert_eq!(n, 0, "frame {i} after {key:?} allocated {n} times");
        }
    }
}

#[test]
fn nothing_is_drawn_when_nothing_moves() {
    let mut d = Headless::new(1920, 1080);
    for key in [Key::Down, Key::Right, Key::Down, Key::Up, Key::Up, Key::Settings, Key::Back] {
        d.press(key, false).unwrap();
        assert_eq!(d.launcher.next_frame(d.now), Next::Idle, "after {key:?}");
        assert!(d.frames <= 60, "{key:?} kept drawing for {} frames", d.frames);
    }
    d.wait(3600.0);
    assert_eq!(d.frames, 0, "drew while idle");
    d.launcher.set_clock("20:31", "Thu 4 June");
    d.settle();
    assert_eq!(d.frames, 1, "a clock change is one frame");
}

#[test]
fn a_message_goes_away_when_its_time_is_up() {
    let mut d = Headless::new(1920, 1080);
    d.launcher.failed(d.now);
    d.settle();
    let Next::At(gone) = d.launcher.next_frame(d.now) else { panic!("a message should time out") };
    // A host asking once the time has passed, as one woken a little late does, draws at once
    // rather than being told to wait for a moment that has gone.
    assert_eq!(d.launcher.next_frame(gone + 0.01), Next::Now);
    d.now = gone + 0.01;
    d.launcher.frame(d.now);
    assert_eq!(d.launcher.next_frame(d.now), Next::Idle);
    assert_eq!(d.view().unwrap().toast, None);
}

/// The sample plugin switched on, and spotlights allowed.
fn spotlight() -> Headless {
    let mut cfg = Config { look: Look { spotlight: Spotlight::On, ..Look::default() }, ..Config::default() };
    cfg.plugins.insert(demo::PLUGIN.into());
    let mut d = Headless::with(1920, 1080, cfg);
    d.settle();
    d
}

#[test]
fn a_spotlight_allocates_nothing_as_it_turns() {
    let mut d = spotlight();
    // Around Continue watching and the plugin's row, both spotlights, and back: once to warm
    // glyphs, art and buffers, then again counting.
    let round = [
        Key::Right,
        Key::Right,
        Key::Left,
        Key::Left,
        Key::Down,
        Key::Right,
        Key::Right,
        Key::Left,
        Key::Left,
        Key::Up,
    ];
    for key in round {
        d.press(key, false).unwrap();
    }
    for key in round {
        d.launcher.key(d.now, key, Phase::Down);
        d.launcher.key(d.now, key, Phase::Up);
        for i in 0..20 {
            d.now += 1.0 / 60.0;
            let n = allocations(|| {
                d.launcher.frame(d.now);
            });
            assert_eq!(n, 0, "frame {i} after {key:?} allocated {n} times");
        }
    }
}

#[test]
fn a_spotlight_is_still_when_nothing_moves() {
    let mut d = spotlight();
    for key in [Key::Right, Key::Down, Key::Right, Key::Right, Key::Up, Key::Settings, Key::Back] {
        d.press(key, false).unwrap();
        assert_eq!(d.launcher.next_frame(d.now), Next::Idle, "after {key:?}");
        assert!(d.frames <= 60, "{key:?} kept drawing for {} frames", d.frames);
    }
    d.wait(3600.0);
    assert_eq!(d.frames, 0, "drew while idle");
}

/// The Halo layout with the sample plugin's titles in the ring.
fn halo() -> Headless {
    let mut cfg = Config { look: Look { layout: Arrangement::Halo, ..Look::default() }, ..Config::default() };
    cfg.plugins.insert(demo::PLUGIN.into());
    let mut d = Headless::with(1920, 1080, cfg);
    d.settle();
    d
}

const HALO_ROUND: [Key; 10] = [
    Key::Right,
    Key::Right,
    Key::Left,
    Key::Left,
    Key::Down,
    Key::Right,
    Key::Left,
    Key::Up,
    Key::Up,
    Key::Down,
];

#[test]
fn halo_allocates_nothing_as_it_moves() {
    let mut d = halo();
    for key in HALO_ROUND {
        d.press(key, false).unwrap();
    }
    for key in HALO_ROUND {
        d.launcher.key(d.now, key, Phase::Down);
        d.launcher.key(d.now, key, Phase::Up);
        for i in 0..40 {
            d.now += 1.0 / 60.0;
            let n = allocations(|| {
                d.launcher.frame(d.now);
            });
            assert_eq!(n, 0, "frame {i} after {key:?} allocated {n} times");
        }
    }
}

#[test]
fn halo_is_still_when_nothing_moves() {
    let mut d = halo();
    for key in HALO_ROUND {
        d.press(key, false).unwrap();
        assert_eq!(d.launcher.next_frame(d.now), Next::Idle, "after {key:?}");
        // The light in the room takes 1.4 s to change, as it does in Halo.
        assert!(d.frames <= 100, "{key:?} kept drawing for {} frames", d.frames);
        let v = d.view().unwrap();
        assert!(v.quads < 1000 && v.draws < 50, "{} quads in {} draws", v.quads, v.draws);
    }
    d.wait(3600.0);
    assert_eq!(d.frames, 0, "drew while idle");
}

/// Leaves a spotlight that turns every five seconds alone for a minute, waking only when the
/// launcher asks to be woken. Returns how many times it woke, and the frames it drew.
/// Continue watching, a spotlight with focus, is on screen: the dearest case, since the
/// room's light follows its front card.
fn turning_for_a_minute(motion: Motion) -> (u32, u32) {
    let look = Look { spotlight: Spotlight::On, turn: Turn::Five, motion, ..Look::default() };
    let mut cfg = Config { look, ..Config::default() };
    cfg.plugins.insert(demo::PLUGIN.into());
    let mut d = Headless::with(1920, 1080, cfg);
    d.settle();
    // Turns are due 5, 10 ... 60 s from now; the last has finished moving well before the end.
    let (end, mut runs, mut frames) = (d.now + 62.5, 0, 0);
    loop {
        d.serve();
        match d.launcher.next_frame(d.now) {
            Next::Now => {}
            Next::At(t) if t > end => break,
            Next::At(t) => {
                assert!(t - d.now > 4.0, "woke {:.2} s after the last frame", t - d.now);
                d.now = d.now.max(t - 1.0 / 60.0);
                runs += 1;
            }
            Next::Idle => panic!("a spotlight that turns always has a next turn"),
        }
        d.step();
        frames += 1;
        assert!(frames < 3600, "never came to rest");
    }
    (runs, frames)
}

#[test]
fn a_turning_spotlight_wakes_once_a_turn_and_only_briefly() {
    let full = turning_for_a_minute(Motion::Full);
    let reduced = turning_for_a_minute(Motion::Reduced);
    println!("a minute of turning every 5 s: (wakes, frames) {full:?}, with reduced motion {reduced:?}");
    for (runs, frames) in [full, reduced] {
        assert_eq!(runs, 12, "one wake for each turn");
        assert!(frames <= runs * 45, "{frames} frames for {runs} turns");
    }
    assert!(reduced.1 < full.1, "reduced motion should draw less: {reduced:?} against {full:?}");
}

#[test]
fn five_hundred_apps_cost_no_more_than_fifty() {
    // A grid is gone through a line at a time, one long line a card at a time.
    let ways = [("grid", Config::default(), Key::Down, 6), ("one line", demo::one_line(), Key::Right, 1)];
    let busiest = |count: usize, cfg: &Config, onward: Key, stride: usize| {
        let mut d = Headless::with(1920, 1080, cfg.clone());
        d.launcher.set_apps(d.now, demo::crowd(count));
        d.settle();
        for _ in 0..2 {
            d.press(Key::PageDown, false).unwrap();
        }
        let mut worst = (0, 0, 0);
        for _ in 0..count / stride {
            d.press(onward, false).unwrap();
            let v = d.view().unwrap();
            worst = (worst.0.max(v.quads), worst.1.max(v.draws), worst.2.max(v.art));
        }
        assert_ne!(d.view().unwrap().focus, "Channel 001", "never got anywhere");
        assert!(worst.2 <= d.launcher.art_limit(), "kept {} textures", worst.2);
        worst
    };
    for (name, cfg, key, stride) in ways {
        let (small, large) = (busiest(50, &cfg, key, stride), busiest(500, &cfg, key, stride));
        println!("{name}: quads, draw calls and textures {small:?} with 50 apps, {large:?} with 500");
        assert!(large.0 <= small.0 + 20, "{name}: quads grew from {small:?} to {large:?}");
        assert!(large.1 <= small.1 + 2, "{name}: draw calls grew from {small:?} to {large:?}");
        assert!(large.0 < 500 && large.1 < 50, "{name}: too much work per frame: {large:?}");
    }
}

#[test]
fn a_tight_art_budget_never_loads_in_circles() {
    // As many cards on screen as there can be, and no memory for any others.
    let look = Look { cards: CardSize::Small, ..Look::default() };
    let mut d = Headless::with(1920, 1080, Config { look, ..Config::default() });
    d.launcher.set_host(HostInfo::default());
    d.launcher.set_apps(d.now, demo::crowd(300));
    // settle() panics if the launcher keeps finding work to do.
    for _ in 0..12 {
        for key in [Key::Down, Key::Down, Key::Down, Key::Up, Key::Right] {
            d.press(key, false).unwrap();
        }
    }
    let kept = d.view().unwrap().art;
    assert!((40..=d.launcher.art_limit()).contains(&kept), "kept {kept} textures");
}
