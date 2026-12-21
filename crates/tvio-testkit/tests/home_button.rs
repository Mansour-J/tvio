//! Android switches the Home button service off, without a word, whenever Tvio is
//! force-stopped. The user should hear about it, once.

use tvio_core::config::Config;
use tvio_core::{Effect, HostInfo, Launcher};

fn host(is_home: bool, caught: bool) -> HostInfo {
    HostInfo { is_home, home_button_caught: caught, ..HostInfo::default() }
}

fn launcher(catch_home: bool) -> Launcher {
    Launcher::new(Config { catch_home, ..Config::default() }, "en", 1280, 720)
}

/// What the screen says after the host reports.
fn report(l: &mut Launcher, now: f64, h: HostInfo) -> Option<String> {
    l.set_host(h);
    l.check_home_button(now);
    l.view(now).toast
}

#[test]
fn losing_it_while_tvio_was_closed_is_said_once() {
    let mut l = launcher(true);
    let said = report(&mut l, 0.0, host(false, false)).expect("a word about it");
    assert!(said.contains("Home button"), "{said}");
    assert!(l.view(9.0).toast.is_some(), "long enough to read");
    assert!(!l.config().catch_home);
    assert_eq!(report(&mut l, 20.0, host(false, false)), None, "only once");
    // The next start knows it is off.
    let mut next = Launcher::new(l.config().clone(), "en", 1280, 720);
    assert_eq!(report(&mut next, 0.0, host(false, false)), None);
}

#[test]
fn switching_it_off_while_tvio_is_open_is_the_users_own_doing() {
    let mut l = launcher(false);
    assert_eq!(report(&mut l, 0.0, host(false, false)), None, "never caught, so nothing was lost");
    assert_eq!(report(&mut l, 1.0, host(false, true)), None);
    assert!(l.config().catch_home);
    assert_eq!(report(&mut l, 2.0, host(false, false)), None);
    assert!(!l.config().catch_home);
}

#[test]
fn the_home_app_needs_no_catching() {
    let mut l = launcher(true);
    assert_eq!(report(&mut l, 0.0, host(true, false)), None);
}

#[test]
fn it_belongs_to_the_device_not_to_backups() {
    let mut l = launcher(false);
    report(&mut l, 0.0, host(false, true));
    let saved =
        |e: &Effect| matches!(e, Effect::Save(s) if s.replace(' ', "").contains("\"catch_home\":true"));
    assert!(l.take_effects().iter().any(saved), "remembered across restarts");
    assert!(!l.config().backup().replace(' ', "").contains("\"catch_home\":true"));
    l.restore(1.0, Some(&Config::default().backup()));
    assert!(l.config().catch_home, "a backup from elsewhere does not change it");
}
