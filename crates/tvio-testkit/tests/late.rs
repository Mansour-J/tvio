//! On a device, pictures are made on other threads and turn up whenever they are ready,
//! which may be after the user has changed their mind.

use tvio_core::config::{Config, Corners, Look, Wall};
use tvio_core::text::Fonts;
use tvio_core::{Effect, Launcher, Source};
use tvio_testkit::demo;

fn launcher() -> Launcher {
    let mut l = Launcher::new(Config::default(), "en", 1280, 720);
    demo::fill(&mut l, 0.0);
    l.frame(0.0);
    l
}

/// The cards the launcher wants art for.
fn wanted(l: &mut Launcher) -> Vec<(u64, String)> {
    let source = |s| match s {
        Source::App(s) | Source::Poster(s) => s,
    };
    let art = |e| match e {
        Effect::NeedArt { tile, source: s, .. } => Some((tile, source(s))),
        _ => None,
    };
    l.take_effects().into_iter().filter_map(art).collect()
}

fn look(look: Look) -> Config {
    Config { look, ..Config::default() }
}

#[test]
fn artwork_with_the_old_corners_is_refused() {
    let mut l = launcher();
    let (old, first) = (*l.metrics(), wanted(&mut l));
    assert!(first.len() > 6);
    l.set_config(0.1, look(Look { corners: Corners::Square, ..Look::default() }));
    let mut fonts = Fonts::new();
    for (tile, source) in &first {
        l.set_art(0.2, *tile, Some(demo::art(&mut fonts, source, &old)));
    }
    l.frame(0.2);
    assert_eq!(l.view(0.2).art, 0, "kept cards with round corners");
    // They have been asked for again, and this time they fit.
    let again = wanted(&mut l);
    assert_eq!(again.len(), first.len());
    let new = *l.metrics();
    for (tile, source) in &again {
        l.set_art(0.3, *tile, Some(demo::art(&mut fonts, source, &new)));
    }
    assert_eq!(l.view(0.3).art, first.len());
}

#[test]
fn a_wallpaper_nobody_wants_any_more_is_not_kept() {
    let mut l = launcher();
    l.set_config(0.1, look(Look { wall: Wall::Picture, ..Look::default() }));
    assert!(l.take_effects().contains(&Effect::NeedWallpaper { w: 1280, h: 720 }));
    l.set_config(0.2, look(Look { wall: Wall::Solid, ..Look::default() }));
    l.take_uploads();
    l.set_wallpaper(0.3, Some(demo::wallpaper(1280, 720)));
    assert!(l.take_uploads().is_empty(), "sent it to the graphics chip anyway");
}
