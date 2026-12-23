//! What a host tells the launcher: that the screen changed, that text it cannot draw is
//! ready, that something went wrong.

use tvio_core::config::{Config, Look, Wall};
use tvio_core::frame::{Backdrop, Upload};
use tvio_core::model::App;
use tvio_core::{Effect, Key, Launcher, Phase, Stats};
use tvio_testkit::{Driver, Headless, demo};

fn launcher() -> Launcher {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    demo::fill(&mut l, 0.0);
    l.frame(0.0);
    l
}

#[test]
fn another_screen_size_lays_everything_out_again() {
    let mut d = Headless::new(1280, 720);
    let before = d.view().unwrap().card.unwrap();
    d.launcher.resize(d.now, 1280, 720);
    assert_eq!(d.view().unwrap().card.unwrap(), before);
    d.launcher.resize(d.now, 1920, 1080);
    d.settle();
    assert_eq!((d.launcher.current().width, d.launcher.current().height), (1920, 1080));
    let after = d.view().unwrap().card.unwrap();
    assert!((after[2] - before[2] * 1.5).abs() < 4.0, "{before:?} became {after:?}");
}

#[test]
fn another_language_changes_the_words() {
    let mut l = launcher();
    let title = l.view(0.0).rows[0].title.clone();
    l.set_locale(1.0, "en-US");
    l.frame(1.0);
    assert_eq!(l.view(1.0).rows[0].title, title);
}

#[test]
fn a_picture_for_the_wall_arrives_or_does_not() {
    let mut l = launcher();
    l.use_picture(1.0);
    assert_eq!(l.config().look.wall, Wall::Picture);
    assert!(l.take_effects().contains(&Effect::NeedWallpaper { w: 1280, h: 720 }));
    l.set_wallpaper(1.0, None);
    assert_eq!(l.view(1.1).toast.as_deref(), Some("No picture found. Put one at wallpaper.png"));
    l.set_wallpaper(2.0, Some(demo::wallpaper(1280, 720)));
    assert!(matches!(l.frame(2.0).backdrop, Backdrop::Picture(_)));
    // Another one frees the first.
    l.take_uploads();
    l.use_picture(3.0);
    assert!(l.take_uploads().iter().any(|u| matches!(u, Upload::Delete { .. })));
    // One of the wrong size is no picture.
    l.set_wallpaper(4.0, Some(vec![0; 16]));
    assert!(l.view(4.1).toast.unwrap().starts_with("No picture found"));
}

#[test]
fn trouble_is_put_into_words() {
    let mut l = launcher();
    let mut said = |f: &dyn Fn(&mut Launcher)| {
        f(&mut l);
        l.view(0.1).toast.unwrap()
    };
    assert_eq!(said(&|l| l.unreadable(0.0)), "Tvio could not use that file");
    assert_eq!(said(&|l| l.failed(0.0)), "That is not available on this TV");
    assert_eq!(said(&|l| l.backup_saved(0.0, None)), "The backup could not be saved");
    assert_eq!(said(&|l| l.restore(0.0, Some("not a backup"))), "No backup to restore");
}

#[test]
fn being_offline_is_marked_until_it_is_over() {
    let mut d = Headless::new(1280, 720);
    let online = d.picture().unwrap();
    d.launcher.set_online(d.now, false);
    d.settle();
    let off = d.picture().unwrap();
    assert!(off.difference(&online, 24).crowd > 20);
    d.launcher.set_online(d.now, true);
    d.settle();
    assert!(d.picture().unwrap() == online);
}

#[test]
fn art_is_kept_only_for_what_is_on_the_screen_when_memory_is_short() {
    let mut d = Headless::new(1280, 720);
    let first = d.view().unwrap().art;
    d.press(Key::PageDown, false).unwrap();
    d.press(Key::PageDown, false).unwrap();
    d.press(Key::PageDown, false).unwrap();
    let seen = d.view().unwrap().art;
    assert!(seen > first);
    d.launcher.trim();
    assert!(d.view().unwrap().art < seen);
    d.settle();
    d.picture().unwrap();
}

#[test]
fn a_new_graphics_context_is_filled_again() {
    let mut d = Headless::new(1280, 720);
    let before = d.picture().unwrap();
    d.launcher.context_lost();
    assert_eq!(d.view().unwrap().art, 0);
    d.canvas = Box::new(tvio_soft::Soft::new(1280, 720));
    d.settle();
    assert!(d.picture().unwrap() == before);
}

/// An app whose name the bundled fonts have no letters for.
fn foreign(i: usize) -> App {
    App {
        key: format!("demo.far{i}/.Main"),
        label: format!("\u{30c6}\u{30ec}\u{30d3} {i}"),
        ..demo::apps()[0].clone()
    }
}

#[test]
fn text_the_fonts_cannot_draw_is_asked_for_once_and_shown() {
    let mut l = launcher();
    l.set_apps(0.0, (0..3).map(foreign).collect());
    l.set_programs(0.0, Vec::new());
    l.set_inputs(0.0, Vec::new());
    l.frame(0.1);
    let texts = |l: &mut Launcher| -> Vec<(u64, String)> {
        let text = |e| match e {
            Effect::NeedText { id, text, .. } => Some((id, text)),
            _ => None,
        };
        l.take_effects().into_iter().filter_map(text).collect()
    };
    let asked = texts(&mut l);
    assert!(asked.iter().any(|t| t.1.ends_with('0')), "{asked:?}");
    l.frame(0.2);
    assert!(texts(&mut l).is_empty(), "asked twice");
    let without = l.view(0.2).quads;
    for (id, _) in &asked {
        l.set_text(*id, 60, 20, 16.0, vec![255; 60 * 20 * 4]);
        // A second answer changes nothing.
        l.set_text(*id, 1, 1, 1.0, vec![255; 4]);
    }
    l.frame(0.3);
    assert!(l.view(0.3).quads > without);
}

#[test]
fn old_foreign_text_makes_room_for_new() {
    let mut l = launcher();
    let (mut made, mut freed) = (Vec::new(), 0);
    for round in 0..30 {
        let now = round as f64;
        l.set_apps(now, (round * 100..round * 100 + 24).map(foreign).collect());
        l.key(now, Key::PageDown, Phase::Down);
        l.frame(now + 0.5);
        for e in l.take_effects() {
            if let Effect::NeedText { id, .. } = e {
                l.set_text(id, 13, 7, 5.0, vec![255; 13 * 7 * 4]);
            }
        }
        l.frame(now + 0.9);
        for u in l.take_uploads() {
            match u {
                Upload::Create { id, w: 13, h: 7, .. } => made.push(id),
                Upload::Delete { id } if made.contains(&id) => freed += 1,
                _ => {}
            }
        }
    }
    assert!(made.len() > 240, "only {} texts, too few to tell", made.len());
    assert!(freed >= 240 && made.len() - freed <= 264, "{} made, {freed} freed", made.len());
}

#[test]
fn the_overlay_shows_what_the_host_measured() {
    let mut l = launcher();
    let quads = l.view(0.0).quads;
    l.set_stats(Stats { cpu_ms: 1.5, worst_ms: 3.0, frames: 7, missed: 1 });
    l.key(0.1, Key::Hud, Phase::Down);
    l.frame(0.1);
    assert!(l.view(0.1).quads > quads + 40);
}

#[test]
fn nothing_to_show_still_answers_every_button() {
    let mut l = Launcher::new(Config { look: Look::default(), ..Config::default() }, "en", 1280, 720);
    l.frame(0.0);
    for key in [Key::Left, Key::Right, Key::Down, Key::PageDown, Key::Menu, Key::Ok, Key::Back, Key::Home] {
        l.key(0.1, key, Phase::Down);
        l.key(0.1, key, Phase::Up);
    }
    assert_eq!(l.view(0.2).screen, "home");
    assert!(!l.take_effects().iter().any(|e| matches!(e, Effect::Launch { .. })));
}
