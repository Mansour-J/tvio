//! The apps and shows in the product page's pictures and film. The films are real ones whose
//! pictures anyone may use. The apps are real too: open-source ones have their own artwork,
//! Netflix, YouTube and Plex their logos, and the others only their names in plain letters.
//! Where each picture is from, and who has to be credited, is in `xtask/film/CREDITS.md`.

use crate::tools::{Res, root};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use tvio_core::model::{App, AppKind, More, PluginRow, Program};
use tvio_core::text::Fonts;
use tvio_testkit::{Catalogue, Picture, demo};

struct Film {
    /// What its pictures are called.
    file: &'static str,
    title: &'static str,
    year: &'static str,
    genre: &'static str,
    minutes: u32,
    summary: &'static str,
}

const fn film(
    file: &'static str,
    title: &'static str,
    year: &'static str,
    genre: &'static str,
    minutes: u32,
    summary: &'static str,
) -> Film {
    Film { file, title, year, genre, minutes, summary }
}

const FILMS: [Film; 11] = [
    film(
        "metropolis",
        "Metropolis",
        "1927",
        "Science fiction",
        153,
        "In a city of towers, the ruler's son discovers the workers who keep it running far below.",
    ),
    film(
        "the-general",
        "The General",
        "1926",
        "Comedy",
        79,
        "When his locomotive is stolen, an engine driver sets off after it on his own.",
    ),
    film(
        "sherlock-jr",
        "Sherlock Jr.",
        "1924",
        "Comedy",
        45,
        "A cinema projectionist dreams his way into the film and becomes a great detective.",
    ),
    film(
        "caligari",
        "The Cabinet of Dr. Caligari",
        "1920",
        "Horror",
        76,
        "A showman brings a sleepwalker to the fair, and the town's nights turn deadly.",
    ),
    film(
        "phantom",
        "The Phantom of the Opera",
        "1925",
        "Horror",
        93,
        "A masked figure below the Paris Opera will do anything to make a young singer a star.",
    ),
    film(
        "lost-world",
        "The Lost World",
        "1925",
        "Adventure",
        104,
        "An expedition climbs to a plateau where dinosaurs still live.",
    ),
    film(
        "big-buck-bunny",
        "Big Buck Bunny",
        "2008",
        "Animation",
        10,
        "A gentle giant of a rabbit has had enough of three small bullies.",
    ),
    film(
        "sintel",
        "Sintel",
        "2010",
        "Fantasy",
        15,
        "A young woman crosses the world to find the little dragon she once saved.",
    ),
    film(
        "tears-of-steel",
        "Tears of Steel",
        "2012",
        "Science fiction",
        12,
        "In a ruined Amsterdam, a team restages the past to stop an army of robots.",
    ),
    film(
        "cosmos-laundromat",
        "Cosmos Laundromat",
        "2015",
        "Fantasy",
        12,
        "On a lonely island, a sheep with no hope left meets a salesman with an unusual offer.",
    ),
    film("spring", "Spring", "2019", "Fantasy", 8, "A shepherd girl and her dog wake the spring."),
];

const FAVOURITES: usize = 6;

/// Apps in the order they are shown, with what their pictures are called. One without a
/// picture has its name in plain letters.
const APPS: [(&str, &str); 20] = [
    ("Netflix", "netflix"),
    ("Jellyfin", "jellyfin"),
    ("YouTube", "youtube"),
    ("VLC", "vlc"),
    ("Plex", "plex"),
    ("NOVA Video Player", "nova"),
    ("Disney+", ""),
    ("Moonlight", "moonlight"),
    ("Prime Video", ""),
    ("Kodi", ""),
    ("mpv", "mpv"),
    ("Spotify", ""),
    ("Streamyfin", "streamyfin"),
    ("Stremio", ""),
    ("Aerial Views", "aerialviews"),
    ("Twitch", ""),
    ("Just Player", "justplayer"),
    ("Emby", ""),
    ("LocalSend", "localsend"),
    ("Wholphin", "wholphin"),
];

fn app(name: &str) -> App {
    let short: String = name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    App {
        key: format!("demo.{short}/.Main"),
        label: name.into(),
        kind: AppKind::Tv,
        stamp: 1,
        builtin: false,
    }
}

/// The first few, as someone would put them first.
pub fn favourites() -> Vec<String> {
    APPS[..FAVOURITES].iter().map(|(name, _)| app(name).key).collect()
}

/// A film as a row shows it: how much has been watched, and the service it is on, if any.
fn title(file: &str, progress: Option<f32>, on: &str) -> Program {
    let f = FILMS.iter().find(|f| f.file == file).expect("a film of that name");
    let length = 60 * f.minutes;
    let at = (length as f32 * progress.unwrap_or(0.0)) as u32;
    let left = (length - at).div_ceil(60);
    let mut detail = match progress {
        Some(_) => format!("{} · {left} min left", f.year),
        None => format!("{} · {}", f.year, f.genre),
    };
    if !on.is_empty() {
        detail = format!("{detail} · {on}");
    }
    Program {
        id: format!("film/{file}"),
        package: "demo.jellyfin".into(),
        title: f.title.into(),
        detail,
        progress,
        poster: format!("film:{file}-wide"),
        intent: format!("demo-intent:{file}"),
        summary: f.summary.into(),
        more: More {
            tall: format!("film:{file}-tall"),
            art: format!("film:{file}-wide"),
            code: String::new(),
            episode: String::new(),
            tags: vec![f.year.into(), f.genre.to_uppercase()],
            length,
            at,
        },
    }
}

fn row(plugin: &str, id: &str, name: &str, spotlight: bool, films: Vec<Program>) -> PluginRow {
    let source = format!("{plugin}/{id}");
    let items = films.into_iter().map(|p| Program { id: format!("{source}/{}", p.id), ..p }).collect();
    PluginRow { source, title: name.into(), spotlight, items }
}

/// One of the pictures, unpacked by ffmpeg, which the film needs anyway.
fn picture(name: &str, (w, h): (u32, u32)) -> Res<Picture> {
    let file = root().join("xtask/film").join(name);
    let got = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&file)
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run ffmpeg, which unpacks the pictures: {e}"))?;
    if !got.status.success() || got.stdout.len() != (w * h * 4) as usize {
        return Err(format!("ffmpeg could not unpack {}", file.display()));
    }
    Ok(Picture { w, h, rgba: got.stdout })
}

pub fn catalogue() -> Res<Catalogue> {
    let mut pictures = HashMap::new();
    for f in &FILMS {
        for (kind, size) in [("wide", (1280, 720)), ("tall", (800, 1200))] {
            let name = format!("{}-{kind}", f.file);
            pictures.insert(format!("film:{name}"), picture(&format!("{name}.jpg"), size)?);
        }
    }
    let mut fonts = Fonts::new();
    for (name, file) in APPS {
        let (wide, icon) = if file.is_empty() {
            demo::lettered(&mut fonts, name)
        } else {
            let wide = picture(&format!("app-{file}-wide.png"), (640, 360))?;
            (wide, picture(&format!("app-{file}-icon.png"), (256, 256))?)
        };
        let key = app(name).key;
        pictures.insert(format!("{key}#icon"), icon);
        pictures.insert(key, wide);
    }
    let new = |files: [&str; 4]| files.map(|f| title(f, None, "")).to_vec();
    Ok(Catalogue {
        apps: APPS.iter().map(|(name, _)| app(name)).collect(),
        programs: vec![
            title("sintel", Some(0.62), ""),
            title("metropolis", Some(0.35), ""),
            title("the-general", Some(0.12), ""),
        ],
        rows: vec![
            row(
                demo::PLUGIN,
                "up-next",
                "Up next",
                true,
                new(["big-buck-bunny", "phantom", "cosmos-laundromat", "sherlock-jr"]),
            ),
            row(
                demo::PLUGIN,
                "list",
                "My list",
                false,
                new(["spring", "lost-world", "tears-of-steel", "caligari"]),
            ),
            row(
                demo::WATCHED,
                "lately",
                "Watched Lately",
                true,
                vec![
                    title("metropolis", Some(0.62), "Jellyfin"),
                    title("big-buck-bunny", Some(0.34), "Plex"),
                    title("caligari", Some(0.81), "Kodi"),
                    title("cosmos-laundromat", Some(0.27), "Emby"),
                    title("phantom", Some(0.22), "Stremio"),
                ],
            ),
            row(
                demo::WATCHED,
                "next",
                "Next up",
                false,
                vec![
                    title("sherlock-jr", None, "Plex"),
                    title("spring", None, "Jellyfin"),
                    title("lost-world", None, "Kodi"),
                    title("tears-of-steel", None, "Stremio"),
                ],
            ),
        ],
        pictures,
    })
}
