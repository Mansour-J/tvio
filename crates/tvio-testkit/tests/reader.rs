//! What a screen reader is asked to say.

use tvio_core::config::Config;
use tvio_core::{Effect, Key, Launcher, Phase};
use tvio_testkit::demo;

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
