//! Where the Back button leads. Google Play asks that it always leads out of an app.

use tvio_core::config::Config;
use tvio_core::{Effect, HostInfo, Key, Launcher, Phase, System};
use tvio_testkit::demo;

fn launcher(is_home: bool, home_button_caught: bool) -> Launcher {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    demo::fill(&mut l, 0.0);
    l.set_host(HostInfo { is_home, home_button_caught, ..HostInfo::default() });
    l.frame(0.0);
    l
}

/// Whether pressing this leaves Tvio for the television's own home screen.
fn leaves(l: &mut Launcher, now: f64, key: Key) -> bool {
    l.key(now, key, Phase::Down);
    l.key(now + 0.05, key, Phase::Up);
    l.take_effects().contains(&Effect::Open(System::Home))
}

#[test]
fn it_goes_to_the_first_card_and_then_out() {
    let mut l = launcher(false, false);
    for (i, key) in [Key::Right, Key::Down, Key::Down].into_iter().enumerate() {
        assert!(!leaves(&mut l, 0.2 * i as f64, key));
    }
    let mut presses = 1;
    while !leaves(&mut l, 1.0 + 0.2 * presses as f64, Key::Back) {
        presses += 1;
        assert!(presses < 5, "Back never leads out");
    }
    assert!(presses > 1, "the first card comes before the way out");
}

#[test]
fn a_menu_closes_first() {
    let mut l = launcher(false, false);
    leaves(&mut l, 0.1, Key::Settings);
    assert!(!leaves(&mut l, 0.5, Key::Back));
    assert!(leaves(&mut l, 1.0, Key::Back));
}

#[test]
fn there_is_a_way_out_with_nothing_on_screen() {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    assert!(leaves(&mut l, 0.0, Key::Back));
}

#[test]
fn the_home_screen_stays() {
    for (is_home, caught) in [(true, false), (false, true)] {
        let mut l = launcher(is_home, caught);
        for i in 0..3 {
            assert!(!leaves(&mut l, 0.2 * i as f64, Key::Back));
        }
    }
}
