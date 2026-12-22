//! The Halo layout: titles in a ring, apps in a dock, and the picture shown as one opens.

use tvio_core::config::{Config, Layout, Look, Motion};
use tvio_core::{Effect, Key, Launcher, Next, Phase};
use tvio_testkit::{Driver, Headless, demo};

fn config(motion: Motion) -> Config {
    let look = Look { layout: Layout::Halo, motion, ..Look::default() };
    let mut cfg = Config { look, ..Config::default() };
    cfg.plugins.insert(demo::PLUGIN.into());
    cfg
}

fn halo() -> Headless {
    let mut d = Headless::with(1920, 1080, config(Motion::Full));
    d.settle();
    d
}

/// Draws until the launcher asks for something to be opened; how long that took.
fn opens(l: &mut Launcher, from: f64) -> Option<f64> {
    let mut now = from;
    while now < from + 5.0 {
        if l.take_effects().iter().any(|e| matches!(e, Effect::Launch { .. } | Effect::OpenProgram { .. })) {
            return Some(now - from);
        }
        now += 1.0 / 60.0;
        l.frame(now);
    }
    None
}

fn press(l: &mut Launcher, now: f64, key: Key) {
    l.key(now, key, Phase::Down);
    l.key(now, key, Phase::Up);
}

#[test]
fn a_title_opens_after_its_picture_has_come_up() {
    let mut d = halo();
    press(&mut d.launcher, d.now, Key::Ok);
    let took = opens(&mut d.launcher, d.now).expect("never opened");
    assert!((0.35..0.6).contains(&took), "opened after {took:.2} s");
}

#[test]
fn with_reduced_motion_it_opens_at_once() {
    let mut d = Headless::with(1920, 1080, config(Motion::Reduced));
    press(&mut d.launcher, d.now, Key::Ok);
    assert_eq!(opens(&mut d.launcher, d.now), Some(0.0));
}

#[test]
fn home_changes_its_mind_and_other_buttons_wait() {
    let mut d = halo();
    let before = d.view().unwrap().focus;
    press(&mut d.launcher, d.now, Key::Ok);
    press(&mut d.launcher, d.now, Key::Right);
    assert_eq!(d.view().unwrap().focus, before, "moved while something was opening");
    press(&mut d.launcher, d.now, Key::Home);
    assert_eq!(opens(&mut d.launcher, d.now), None, "opened anyway");
}

#[test]
fn an_app_that_never_comes_leaves_a_working_screen() {
    let mut d = halo();
    d.press(Key::Ok, false).unwrap();
    d.wait(5.0);
    assert_eq!(d.launcher.next_frame(d.now), Next::Idle);
    let before = d.view().unwrap().focus;
    d.press(Key::Right, false).unwrap();
    assert_ne!(d.view().unwrap().focus, before);
}

#[test]
fn each_app_and_title_is_there_once() {
    let mut d = halo();
    let v = d.view().unwrap();
    assert_eq!(v.rows.len(), 2);
    for r in &v.rows {
        let mut names = r.cards.clone();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), r.cards.len(), "{:?}", r.cards);
    }
}

#[test]
fn with_no_titles_the_apps_take_the_ring() {
    let mut d = Headless::with(1920, 1080, {
        let look = Look { layout: Layout::Halo, ..Look::default() };
        Config { look, ..Config::default() }
    });
    d.launcher.set_programs(d.now, Vec::new());
    d.settle();
    let v = d.view().unwrap();
    assert_eq!(v.rows.len(), 1);
    d.press(Key::Right, false).unwrap();
    assert_ne!(d.view().unwrap().focus, v.focus);
    d.picture().unwrap();
}

#[test]
fn going_offline_greys_it_and_coming_back_does_not() {
    let mut d = halo();
    let colour = |d: &mut Headless| {
        // How much colour there is in the poster in front.
        let p = d.picture().unwrap();
        let mut sum = 0u64;
        for y in 300..600 {
            for x in 420..680 {
                let i = (y * 1920 + x) * 4;
                let c = &p.rgba[i..i + 3];
                sum += (c.iter().max().unwrap() - c.iter().min().unwrap()) as u64;
            }
        }
        sum
    };
    let before = colour(&mut d);
    d.launcher.set_online(d.now, false);
    d.settle();
    let off = colour(&mut d);
    assert!(off * 3 < before, "{off} against {before}");
    d.launcher.set_online(d.now, true);
    d.settle();
    // A message says each way; the poster itself is as it was.
    assert!(colour(&mut d) * 10 > before * 9);
}
