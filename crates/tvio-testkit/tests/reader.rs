//! What a screen reader is asked to say.

use tvio_core::config::{Config, Look, Spotlight, Turn};
use tvio_core::{Effect, Key, Launcher, Next, Phase};
use tvio_testkit::{Driver, Headless, demo};

fn press(l: &mut Launcher, now: f64, key: Key) -> Vec<String> {
    l.key(now, key, Phase::Down);
    l.key(now + 0.05, key, Phase::Up);
    let said = |e| match e {
        Effect::Announce(t) => Some(t),
        _ => None,
    };
    l.take_effects().into_iter().filter_map(said).collect()
}

#[test]
fn every_move_is_spoken_and_so_is_where_a_menu_leaves_you() {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    demo::fill(&mut l, 0.0);
    l.frame(0.0);
    assert!(press(&mut l, 0.1, Key::Right).is_empty(), "silent without a screen reader");
    l.set_accessible(true);
    let card = press(&mut l, 0.2, Key::Right);
    assert_eq!(card.len(), 1, "{card:?}");
    let menu = press(&mut l, 0.3, Key::Menu);
    assert!(!menu.is_empty(), "the menu says what it is for");
    press(&mut l, 0.4, Key::Down);
    let back = press(&mut l, 0.5, Key::Back);
    assert_eq!(back, card, "back on the same card");
}

#[test]
fn what_catching_home_involves_is_heard_before_the_choice() {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    l.set_accessible(true);
    let mut now = 0.0;
    let mut go = |keys: &[Key]| {
        let mut said = Vec::new();
        for k in keys {
            now += 1.0;
            said = press(&mut l, now, *k);
        }
        said.join(" ")
    };
    go(&[Key::Settings]);
    let at = go(&[Key::Down, Key::Down, Key::Down]);
    assert!(at.starts_with("Home button"), "{at}");
    let said = go(&[Key::Ok, Key::Down, Key::Ok]);
    assert!(said.contains("which buttons you press"), "{said}");
    assert!(said.ends_with("Agree and continue"), "{said}");
}

#[test]
fn a_spotlight_with_focus_stays_put_for_a_screen_reader() {
    let look = Look { spotlight: Spotlight::On, turn: Turn::Five, ..Look::default() };
    let mut cfg = Config { look, ..Config::default() };
    cfg.plugins.insert(demo::PLUGIN.into());
    let mut d = Headless::with(1280, 720, cfg);
    d.launcher.set_accessible(true);
    d.settle();
    let front = |d: &mut Headless, row: &str| {
        let v = d.view().unwrap();
        let r = v.rows.iter().find(|r| r.title == row).unwrap();
        r.cards[r.index].clone()
    };
    // Continue watching has focus, and the spotlight below it is not wholly on screen:
    // nothing is left to turn, so nothing even wakes.
    assert_eq!(d.view().unwrap().row, "Continue watching");
    assert_eq!(d.launcher.next_frame(d.now), Next::Idle);
    assert_eq!(d.idle(30.0), 0, "drew for a spotlight that may not turn");
    assert_eq!(d.view().unwrap().focus, "The Lighthouse Keepers");
    // Focus on the row under Up next: that spotlight has no focus, so it still turns, and
    // the listener hears nothing about it.
    d.press(Key::Down, false).unwrap();
    d.press(Key::Down, false).unwrap();
    assert_eq!(d.view().unwrap().row, "New this week");
    d.launcher.take_effects();
    assert_eq!(front(&mut d, "Up next"), "Low Tide Radio");
    d.idle(6.0);
    assert_eq!(front(&mut d, "Up next"), "The Glass Orchard");
    assert_eq!(d.view().unwrap().focus, "Saltmarsh");
    assert!(!d.launcher.take_effects().iter().any(|e| matches!(e, Effect::Announce(_))));
}
