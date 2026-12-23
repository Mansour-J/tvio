//! What each menu does, and how the PIN keeps people out: the parts no scenario shows.

use tvio_core::config::{Config, Layout, Look, Motion, Sort, Spotlight, Wall};
use tvio_core::model::App;
use tvio_core::{Effect, HostInfo, Key, Next, Phase, WatchAccess};
use tvio_testkit::{Driver, Headless, Scenario, demo};

/// Plays a few lines written as in a scenario file.
#[track_caller]
fn play(d: &mut Headless, text: &str) {
    Scenario::parse("test", text).unwrap().run(d, &mut |_, _| Ok(())).unwrap();
}

fn tv() -> Headless {
    Headless::new(1280, 720)
}

fn halo() -> Config {
    Config { look: Look { layout: Layout::Halo, ..Look::default() }, ..Config::default() }
}

/// The effects the launcher asks for because of one press, before the host serves them.
fn asks(d: &mut Headless, key: Key) -> Vec<Effect> {
    d.launcher.take_effects();
    d.launcher.key(d.now, key, Phase::Down);
    d.launcher.key(d.now, key, Phase::Up);
    d.launcher.take_effects()
}

#[test]
fn a_cards_menu_acts_on_that_card() {
    let mut d = tv();
    play(
        &mut d,
        "press down x2\nhold ok\nchoose \"Open\"\nexpect asked \"launch cabin\"\nexpect screen home",
    );
    play(&mut d, "hold ok\nchoose \"App info\"\nexpect asked \"info cabin\"\nexpect screen home");
    // Cabin came with the television, so it cannot be removed; its neighbour can.
    play(&mut d, "hold ok\nexpect no item \"Uninstall\"\npress back\npress right\nhold ok");
    play(&mut d, "choose \"Uninstall\"\nexpect asked \"uninstall cartridge\"");
    play(&mut d, "hold ok\nchoose \"Add to Favourites\"\nexpect card \"Favourites\" \"Cartridge\"");
    play(&mut d, "hold ok\nchoose \"Remove from Favourites\"");
    assert!(d.view().unwrap().rows.iter().all(|r| r.title != "Favourites"), "an empty row is not shown");
}

#[test]
fn something_that_is_not_an_app_can_only_be_opened() {
    let mut d = tv();
    d.press(Key::Menu, false).unwrap();
    assert_eq!(d.view().unwrap().panel.unwrap().items.len(), 1);
    // Right has nothing to change here; left goes back.
    d.press(Key::Right, false).unwrap();
    d.press(Key::Red, false).unwrap();
    assert_eq!(d.view().unwrap().screen, "panel");
    d.press(Key::Left, false).unwrap();
    assert_eq!(d.view().unwrap().screen, "home");
}

#[test]
fn a_row_of_ones_own_is_filled_and_emptied() {
    let mut d = tv();
    play(
        &mut d,
        "press settings\nchoose \"Rows\"\nchoose \"New row\"\nchoose \"Movies\"\nexpect panel \"Rows\"",
    );
    play(&mut d, "press back x2\npress down x2\nhold ok\nchoose \"Add to a row\"\nchoose \"Movies\"");
    play(&mut d, "expect card \"Movies\" \"Cabin\"\npress home\nexpect row \"Movies\"");
    play(&mut d, "hold ok\nchoose \"Remove from this row\"");
    assert!(d.view().unwrap().rows.iter().all(|r| r.title != "Movies"));
}

#[test]
fn sorting_and_moving_rows() {
    let mut d = tv();
    play(
        &mut d,
        "press settings\nchoose \"Rows\"\nchoose \"Sort apps\"\nexpect item \"Sort apps\" \"Most used\"",
    );
    play(&mut d, "press back x2\npress down x2\npress right x2\npress ok");
    let used = d.view().unwrap().focus;
    // The order changes only once nobody can see it.
    let first = |d: &mut Headless| {
        let v = d.view().unwrap();
        v.rows.iter().find(|r| r.title == "Apps").unwrap().cards[0].clone()
    };
    assert_ne!(first(&mut d), used);
    d.launcher.paused(d.now);
    d.launcher.resumed();
    d.settle();
    assert_eq!(first(&mut d), used);
    assert_eq!(d.launcher.config().sort, Sort::Used);
}

#[test]
fn an_app_carried_out_of_one_row_of_ones_own_lands_in_the_next() {
    let mut cfg = Config::default();
    cfg.favourites().extend(["demo.cabin/.Main".into(), "demo.quarry/.Main".into()]);
    let mut d = Headless::with(1280, 720, cfg);
    play(
        &mut d,
        "press down x3\nexpect row \"Apps\"\nhold ok\nchoose \"Add to a row\"\nchoose \"New row\"\nchoose \"Kids\"",
    );
    let row = |d: &mut Headless, title: &str| {
        d.view().unwrap().rows.into_iter().find(|r| r.title == title).map(|r| r.cards).unwrap_or_default()
    };
    let kids = row(&mut d, "Kids");
    assert_eq!(kids.len(), 1);
    d.press(Key::Home, false).unwrap();
    while d.view().unwrap().row != "Favourites" {
        d.press(Key::Down, false).unwrap();
    }
    play(&mut d, "press right\nexpect focus \"Quarry\"\nhold ok\nchoose \"Move\"\nexpect screen move");
    // A button that means nothing here leaves it in hand.
    play(&mut d, "press red\nexpect screen move\npress down\nexpect focus \"Quarry\"\nexpect row \"Kids\"");
    play(&mut d, "press up\nexpect row \"Favourites\"\npress down\npress back\nexpect screen home");
    assert_eq!(row(&mut d, "Favourites"), ["Cabin"]);
    assert!(row(&mut d, "Kids").contains(&"Quarry".to_string()));
}

#[test]
fn moving_within_a_grid_goes_line_by_line() {
    let mut d = tv();
    play(&mut d, "press down x2\nhold ok\nchoose \"Move\"\npress left\nexpect focus \"Cabin\"");
    let place = |d: &mut Headless| {
        let v = d.view().unwrap();
        v.rows.iter().find(|r| r.title == "Apps").unwrap().index
    };
    assert_eq!(place(&mut d), 0, "nowhere to go to the left of the first");
    d.press(Key::Down, false).unwrap();
    let line = place(&mut d);
    assert!(line > 1);
    for _ in 0..9 {
        d.press(Key::Down, false).unwrap();
    }
    assert_eq!(place(&mut d) % line, 0, "straight down");
    for _ in 1..line {
        d.press(Key::Right, false).unwrap();
    }
    d.press(Key::Up, false).unwrap();
    d.press(Key::Down, false).unwrap();
    assert_eq!(place(&mut d), 21, "the last place, even where the last line is short");
    d.press(Key::Home, false).unwrap();
    assert_eq!(d.view().unwrap().screen, "home");
    assert_eq!(d.launcher.config().sort, Sort::Manual);
}

#[test]
fn an_app_installed_later_can_be_moved_too() {
    let mut d = tv();
    d.launcher.set_config(d.now, Config { sort: Sort::Manual, ..Config::default() });
    d.settle();
    play(&mut d, "press down x2\nhold ok\nchoose \"Move\"\npress right\npress ok");
    assert_eq!(d.launcher.config().order.len(), 2);
}

#[test]
fn uninstalling_an_app_closes_the_menu_about_it() {
    let mut d = tv();
    play(&mut d, "press down x2\npress right\nhold ok\nexpect panel \"Cartridge\"");
    let left: Vec<App> = demo::apps().into_iter().filter(|a| a.label != "Cartridge").collect();
    d.launcher.set_apps(d.now, left);
    d.settle();
    assert_eq!(d.view().unwrap().screen, "home");
}

#[test]
fn calibration_pictures_go_round_and_back() {
    let mut d = tv();
    play(&mut d, "press settings\nchoose \"Screen tests\"\npress ok\nexpect screen pattern\npress left");
    let last = d.picture().unwrap();
    assert!(last.rgba.chunks_exact(4).all(|p| p == [0, 0, 0, 255]), "the last one is all black");
    d.press(Key::Left, false).unwrap();
    assert!(d.picture().unwrap().rgba.iter().all(|v| *v == 255), "before it, all white");
    play(&mut d, "press ok x2\npress red\nexpect screen pattern\npress back\nexpect screen panel");
    // On a 4K screen the circle is too large for the atlas and is drawn as dots.
    let mut d = Headless::new(3840, 2160);
    play(&mut d, "press settings\nchoose \"Screen tests\"\npress ok");
    let p = d.picture().unwrap();
    let r = (2160.0 * 0.32f32).round() as usize;
    let at = (1080 * 3840 + 1920 + r) * 4;
    assert_eq!(p.rgba[at..at + 3], [230; 3], "the circle's rightmost dot");
}

#[test]
fn diagnostics_say_what_this_is_and_show_the_overlay() {
    let mut d = tv();
    play(
        &mut d,
        "press settings\nchoose \"About and diagnostics\"\nexpect item \"Show performance\" \"Off\"",
    );
    let before = d.view().unwrap().quads;
    play(&mut d, "choose \"Show performance\"\nexpect item \"Show performance\" \"On\"");
    assert!(d.view().unwrap().quads > before + 40, "a line of text more");
    assert!(d.view().unwrap().art > 0);
    d.press(Key::Down, false).unwrap();
    let asked = asks(&mut d, Key::Ok);
    assert!(asked.contains(&Effect::ClearArt));
    assert_eq!(d.view().unwrap().art, 0);
    // The button for it does the same.
    d.press(Key::Home, false).unwrap();
    let on = d.view().unwrap().quads;
    d.press(Key::Hud, false).unwrap();
    assert!(d.view().unwrap().quads < on);
}

#[test]
fn watching_needs_permission_where_android_asks_for_it() {
    let mut d = tv();
    let host = |watch| HostInfo { watch, ..HostInfo::default() };
    d.launcher.set_host(host(WatchAccess::Ask));
    play(&mut d, "press settings\nchoose \"Rows\"\nexpect item \"Continue watching\" \"Needs permission\"");
    play(&mut d, "choose \"Continue watching\"\nchoose \"Allow\"\nexpect asked \"open watchaccess\"");
    d.launcher.set_host(host(WatchAccess::Missing));
    play(&mut d, "press back\nchoose \"Continue watching\"\nexpect no item \"Allow\"");
}

#[test]
fn the_home_button_page_says_how_things_stand() {
    for (is_home, caught) in [(true, false), (false, true)] {
        let mut d = tv();
        d.launcher.set_host(HostInfo { is_home, home_button_caught: caught, ..HostInfo::default() });
        play(&mut d, "press settings\nchoose \"Home button\"");
        let on = |v: bool| if v { "On" } else { "Off" };
        let items = d.view().unwrap().panel.unwrap().items;
        assert_eq!((items[0].1.as_str(), items[1].1.as_str()), (on(is_home), on(caught)));
        // Agreeing comes before switching it on, not before switching it off.
        play(&mut d, "choose \"Catch the Home button\"");
        let next = if caught { "expect asked \"open accessibility\"" } else { "expect nothing asked" };
        play(&mut d, next);
    }
}

#[test]
fn plugins_can_be_set_up_and_switched_off_again() {
    let mut d = tv();
    play(&mut d, "press settings\nchoose \"Plugins\"\nchoose \"Set up Watched Lately\"");
    play(&mut d, "expect asked \"setup app.tvio.watchedlately\"\nchoose \"Sample library\"");
    assert!(d.view().unwrap().rows.iter().any(|r| r.title == "Up next"));
    play(&mut d, "choose \"Sample library\"\nexpect item \"Sample library\" \"Off\"");
    assert!(d.view().unwrap().rows.iter().all(|r| r.title != "Up next"));
}

const SET: &str = "press settings\nchoose \"Lock\"\nchoose \"Set a PIN\"\npress 1\npress 2\npress 3\npress 4\n\
                   press 1\npress 2\npress 3\npress 4\nexpect screen panel\n";

/// Locks settings and an app, and comes back as someone who does not know the PIN.
fn locked() -> Headless {
    let mut d = tv();
    play(&mut d, SET);
    play(
        &mut d,
        "choose \"Ask for PIN to change things\"\npress home\npress down x2\nhold ok\nchoose \"Lock with PIN\"",
    );
    play(&mut d, "expect item \"Unlock\"\npress back");
    d.launcher.paused(d.now);
    d
}

#[test]
fn the_right_pin_opens_what_it_was_asked_for() {
    let mut d = locked();
    play(&mut d, "press ok\nexpect screen pin\nexpect nothing asked\npress 1\npress 2\npress 3\npress 4");
    play(&mut d, "expect asked \"launch cabin\"\nexpect screen home");
    d.launcher.paused(d.now);
    play(
        &mut d,
        "press settings\nexpect screen pin\npress 1\npress 2\npress 3\npress 4\nexpect panel \"Settings\"",
    );
    play(&mut d, "choose \"Lock\"\nchoose \"Remove PIN\"\nexpect item \"Set a PIN\"\npress home");
    d.launcher.paused(d.now);
    play(&mut d, "press down x2\npress ok\nexpect asked \"launch cabin\"");
    assert!(d.launcher.config().locked.is_empty());
}

#[test]
fn a_program_of_a_locked_app_is_locked_too() {
    let mut cfg = Config::default();
    cfg.locked.insert("demo.matinee/.Main".into());
    let mut d = Headless::with(1280, 720, cfg);
    play(&mut d, "press ok\nexpect screen pin");
}

#[test]
fn the_pin_can_be_picked_out_with_the_arrows() {
    let mut d = locked();
    // It starts on 5. Four presses: 1, 2, 3, then 4.
    play(
        &mut d,
        "press ok\npress up\npress left x2\npress ok\npress right\npress ok\npress right x2\npress ok",
    );
    play(&mut d, "press down\npress left x2\npress ok\nexpect asked \"launch cabin\"");
    // Zero is alone at the bottom. Back takes one digit away at a time, then gives up.
    d.launcher.paused(d.now);
    play(&mut d, "press ok\npress down x4\npress left\npress ok\npress red\npress back\nexpect screen pin");
    play(&mut d, "press back\nexpect screen home");
}

#[test]
fn guessing_is_slowed_down() {
    let mut d = locked();
    d.press(Key::Ok, false).unwrap();
    let digits = |d: &mut Headless, digits: [u8; 4]| {
        digits.iter().for_each(|n| d.press(Key::Digit(*n), false).unwrap());
    };
    for _ in 0..5 {
        digits(&mut d, [9, 9, 9, 9]);
        assert_eq!(d.view().unwrap().screen, "pin");
    }
    // Even the right one is not looked at now, and the screen counts down once a second.
    digits(&mut d, [1, 2, 3, 4]);
    assert_eq!(d.view().unwrap().screen, "pin");
    let Next::At(t) = d.launcher.next_frame(d.now) else { panic!("no countdown") };
    assert!(t - d.now <= 1.0, "{}", t - d.now);
    let drawn = d.idle(29.0);
    assert!((25..=40).contains(&drawn), "{drawn} frames for a countdown");
    d.wait(2.0);
    digits(&mut d, [1, 2, 3, 4]);
    assert_eq!(d.launched().unwrap().as_deref(), Some("launch cabin"));
}

#[test]
fn every_setting_of_the_look_can_be_changed_both_ways() {
    let mut d = tv();
    play(&mut d, "press settings\nchoose \"Appearance\"");
    let n = d.view().unwrap().panel.unwrap().items.len();
    for i in 0..n {
        let value = |d: &mut Headless| d.view().unwrap().panel.unwrap().items[i].1.clone();
        let before = value(&mut d);
        d.press(Key::Right, false).unwrap();
        let after = value(&mut d);
        assert_ne!(before, after, "item {i}");
        d.press(Key::Left, false).unwrap();
        assert_eq!(value(&mut d), before, "item {i}");
        d.press(Key::Down, false).unwrap();
    }
}

#[test]
fn a_menu_longer_than_the_screen_scrolls() {
    let mut d = tv();
    d.launcher.set_apps(d.now, demo::crowd(40));
    play(&mut d, "press settings\nchoose \"Open at start-up\"\npress down x40");
    assert_eq!(d.view().unwrap().focus, "Channel 040");
    d.picture().unwrap();
    play(&mut d, "press ok\nchoose \"Open at start-up\"\nexpect focus \"Channel 040\"");
    d.picture().unwrap();
}

#[test]
fn halo_shows_messages_locks_and_what_is_opening() {
    let mut cfg = halo();
    cfg.locked.extend(demo::apps().into_iter().map(|a| a.key));
    let mut d = Headless::with(1280, 720, cfg);
    let quiet = d.picture().unwrap();
    d.launcher.failed(d.now);
    d.settle();
    assert_eq!(d.view().unwrap().toast.as_deref(), Some("That is not available on this TV"));
    let said = d.picture().unwrap();
    assert!(said.difference(&quiet, 24).crowd > 20, "the message is on the screen");
    d.wait(6.0);
    // An app opens with its icon on a dimmed screen.
    d.launcher.set_config(d.now, halo());
    d.settle();
    d.press(Key::Down, false).unwrap();
    d.launcher.set_online(d.now, false);
    d.launcher.key(d.now, Key::Ok, Phase::Down);
    d.launcher.key(d.now, Key::Ok, Phase::Up);
    for _ in 0..12 {
        d.serve();
        d.step();
    }
    let opening = d.picture().unwrap();
    assert!(opening.difference(&quiet, 24).crowd > 100);
    d.settle();
    assert!(d.launched().unwrap().unwrap().starts_with("launch "));
}

#[test]
fn halo_with_reduced_motion_and_other_walls() {
    let mut cfg = halo();
    cfg.look.motion = Motion::Reduced;
    cfg.look.wall = Wall::Solid;
    let mut d = Headless::with(1280, 720, cfg.clone());
    let plain = d.picture().unwrap();
    d.launcher.unreadable(d.now);
    d.settle();
    assert!(d.picture().unwrap().difference(&plain, 24).crowd > 20, "said at once");
    cfg.look.wall = Wall::Picture;
    d.launcher.set_config(d.now, cfg);
    d.settle();
    assert!(d.picture().unwrap().difference(&plain, 8).crowd > 20, "the picture is behind it");
}

#[test]
fn moving_an_app_in_halo_says_how() {
    let mut d = Headless::with(1280, 720, halo());
    play(&mut d, "press down\nhold ok\nchoose \"Move\"\nexpect screen move");
    let hint = d.picture().unwrap();
    play(&mut d, "press ok\nexpect screen home");
    assert!(d.picture().unwrap().difference(&hint, 24).crowd > 20);
}

#[test]
fn a_long_library_of_spotlights_forgets_old_line_breaks() {
    let mut cfg = Config::default();
    cfg.look.spotlight = Spotlight::On;
    cfg.plugins.insert(demo::PLUGIN.into());
    let many = |rows: &mut Vec<tvio_core::model::PluginRow>| {
        let one = rows[0].items[0].clone();
        rows[0].items = (0..90)
            .map(|i| tvio_core::model::Program {
                id: format!("{i}"),
                title: format!("A title with several words, number {i}"),
                summary: format!("Something to say about it that needs a line or two, number {i}."),
                ..one.clone()
            })
            .collect();
    };
    for &layout in Layout::ALL {
        cfg.look.layout = layout;
        let mut d = Headless::with(1280, 720, cfg.clone());
        let mut rows: Vec<_> =
            demo::plugin_rows().into_iter().filter(|r| r.source.starts_with(demo::PLUGIN)).collect();
        many(&mut rows);
        d.launcher.set_plugin_rows(d.now, rows);
        d.press(Key::Home, false).unwrap();
        if layout == Layout::Rows {
            d.press(Key::Down, false).unwrap();
        }
        for _ in 0..80 {
            d.press(Key::Right, false).unwrap();
        }
        assert!(d.view().unwrap().focus.ends_with("80"), "{}", d.view().unwrap().focus);
        d.picture().unwrap();
    }
}

#[test]
fn hidden_apps_are_listed_and_come_back() {
    let mut d = tv();
    play(
        &mut d,
        "press down x5\npress down\nexpect row \"Phone apps\"\nexpect focus \"Ledger\"\nhold ok\nchoose \"Hide\"",
    );
    play(&mut d, "expect no card \"Phone apps\" \"Ledger\"\npress settings\nchoose \"Rows\"");
    play(&mut d, "choose \"Hidden apps\"\nchoose \"Ledger\"\nexpect card \"Phone apps\" \"Ledger\"");
}
