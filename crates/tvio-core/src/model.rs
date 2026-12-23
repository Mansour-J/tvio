//! What there is to show: apps, inputs, part-watched programmes, and titles from plugins.
//!
//! Hosts supply these as plain tab-separated lines. The same text is saved as the start-up
//! snapshot, so the first frame can be drawn before the system has been asked anything.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    Tv,
    Phone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// `package/activity` on Android.
    pub key: String,
    pub label: String,
    pub kind: AppKind,
    /// Changes whenever the app is updated, which is when its art may have changed.
    pub stamp: u64,
    /// Part of the television's own software, so it cannot be uninstalled.
    pub builtin: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub id: String,
    /// Package that published it, so locking an app also locks what it recommends.
    pub package: String,
    pub title: String,
    pub detail: String,
    /// Fraction watched, if known.
    pub progress: Option<f32>,
    pub poster: String,
    pub intent: String,
    /// A sentence or two about it, for the spotlight. Often empty.
    pub summary: String,
    pub more: More,
}

/// What the Halo layout can show about a title besides. All of it is optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    /// An upright poster.
    pub tall: String,
    /// A wide picture to light the room with.
    pub art: String,
    /// Which episode, such as `S02·E15`, and its own name.
    pub code: String,
    pub episode: String,
    /// Year, genres and rating, in capitals, in the order to show them.
    pub tags: Vec<String>,
    /// How long it runs and how far in it was left, in seconds.
    pub length: u32,
    pub at: u32,
}

/// An app that offers rows of titles to Tvio. See docs/PLUGINS.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    pub package: String,
    pub label: String,
    /// What it shows, in its own words.
    pub about: String,
    /// It has a screen of its own for setting it up, such as signing in to a service.
    pub setup: bool,
}

/// One of a plugin's rows.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginRow {
    /// `package/row`.
    pub source: String,
    pub title: String,
    /// The plugin would like this row shown as a spotlight. It only is if the user agrees.
    pub spotlight: bool,
    pub items: Vec<Program>,
}

fn records(tsv: &str) -> impl Iterator<Item = Vec<&str>> {
    tsv.lines().filter(|l| !l.is_empty()).map(|l| l.split('\t').collect())
}

impl App {
    pub fn parse(tsv: &str) -> Vec<App> {
        records(tsv)
            .filter_map(|f| {
                let [key, label, kind, stamp, builtin] = f[..] else { return None };
                let kind = if kind == "tv" { AppKind::Tv } else { AppKind::Phone };
                (!key.is_empty()).then(|| App {
                    key: key.into(),
                    label: if label.is_empty() { key.into() } else { label.into() },
                    kind,
                    stamp: stamp.parse().unwrap_or(0),
                    builtin: builtin == "builtin",
                })
            })
            .collect()
    }
}

impl Input {
    pub fn parse(tsv: &str) -> Vec<Input> {
        records(tsv)
            .filter_map(|f| {
                let [id, label] = f[..] else { return None };
                Some(Input { id: id.into(), label: label.into() })
            })
            .collect()
    }
}

impl Program {
    pub fn parse(tsv: &str) -> Vec<Program> {
        records(tsv).filter_map(|f| Program::from_fields(&f)).collect()
    }

    /// Seven fields; an eighth, the summary, if there is one; and seven more, for [`More`],
    /// all or none.
    fn from_fields(f: &[&str]) -> Option<Program> {
        if !matches!(f.len(), 7 | 8 | 15) {
            return None;
        }
        let [id, package, title, detail, watched, poster, intent] = f[..7] else { return None };
        let summary = f.get(7);
        let more = match f.get(8..) {
            Some(&[tall, art, code, episode, tags, length, at]) => More {
                tall: tall.into(),
                art: art.into(),
                code: code.into(),
                episode: episode.into(),
                tags: tags.split('|').filter(|t| !t.is_empty()).map(str::to_uppercase).collect(),
                length: length.parse().unwrap_or(0),
                at: at.parse().unwrap_or(0),
            },
            _ => More::default(),
        };
        Some(Program {
            id: id.into(),
            package: package.into(),
            title: title.into(),
            detail: detail.into(),
            progress: watched.parse::<f32>().ok().filter(|p| p.is_finite() && *p >= 0.0).map(|p| p.min(1.0)),
            poster: poster.into(),
            intent: intent.into(),
            summary: summary.map_or_else(String::new, |s| s.replace("\\n", "\n")),
            more,
        })
    }
}

impl Plugin {
    pub fn parse(tsv: &str) -> Vec<Plugin> {
        records(tsv)
            .filter_map(|f| {
                let (package, label, about, setup) = match f[..] {
                    [package, label, about] => (package, label, about, ""),
                    [package, label, about, setup] => (package, label, about, setup),
                    _ => return None,
                };
                (!package.is_empty()).then(|| Plugin {
                    package: package.into(),
                    label: if label.is_empty() { package.into() } else { label.into() },
                    about: about.into(),
                    setup: !setup.is_empty(),
                })
            })
            .collect()
    }
}

impl PluginRow {
    /// A line `row`, `package/row`, `title`, `style`, separated by tabs, starts a row; each
    /// line after it until the next is one of its titles, laid out as for [`Program::parse`].
    /// The host writes the package itself, from the plugin it asked, so no plugin can pose
    /// as another.
    pub fn parse(tsv: &str) -> Vec<PluginRow> {
        let mut rows: Vec<PluginRow> = Vec::new();
        for f in records(tsv) {
            match f[..] {
                ["row", source, title, style] => {
                    let ok = source.split_once('/').is_some_and(|(p, r)| !p.is_empty() && !r.is_empty());
                    if ok && rows.iter().all(|r| r.source != source) {
                        rows.push(PluginRow {
                            source: source.into(),
                            title: title.into(),
                            spotlight: style == "spotlight",
                            items: Vec::new(),
                        });
                    }
                }
                ["item", ref rest @ ..] => {
                    if let (Some(row), Some(p)) = (rows.last_mut(), Program::from_fields(rest)) {
                        // Each title's id is kept apart from every other row's.
                        let id = format!("{}/{}", row.source, p.id);
                        row.items.push(Program { id, ..p });
                    }
                }
                _ => {}
            }
        }
        rows.retain(|r| !r.items.is_empty());
        rows
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    App(String),
    Input(String),
    Program { package: String, intent: String, poster: String },
}

/// One card.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Stable identity, used to find the card's art and keep focus on it across updates.
    pub id: u64,
    pub label: String,
    pub detail: String,
    pub progress: Option<f32>,
    pub stamp: u64,
    pub what: What,
    pub summary: String,
    pub more: More,
}

impl Tile {
    pub fn app(a: &App) -> Tile {
        Tile {
            id: hash(&["app", &a.key]),
            label: a.label.clone(),
            detail: String::new(),
            progress: None,
            stamp: a.stamp,
            what: What::App(a.key.clone()),
            summary: String::new(),
            more: More::default(),
        }
    }

    pub fn input(i: &Input) -> Tile {
        Tile {
            id: hash(&["input", &i.id]),
            label: i.label.clone(),
            detail: String::new(),
            progress: None,
            stamp: 0,
            what: What::Input(i.id.clone()),
            summary: String::new(),
            more: More::default(),
        }
    }

    pub fn program(p: &Program) -> Tile {
        Tile {
            id: hash(&["program", &p.id]),
            label: p.title.clone(),
            detail: p.detail.clone(),
            progress: p.progress,
            // Its art changes when any of its pictures does.
            stamp: hash(&[&p.poster, &p.more.tall, &p.more.art]),
            what: What::Program {
                package: p.package.clone(),
                intent: p.intent.clone(),
                poster: p.poster.clone(),
            },
            summary: p.summary.clone(),
            more: p.more.clone(),
        }
    }

    pub fn app_key(&self) -> Option<&str> {
        match &self.what {
            What::App(k) => Some(k),
            _ => None,
        }
    }
}

/// FNV-1a. Stable across runs and platforms, which `DefaultHasher` does not promise, and
/// the art cache on disk depends on that.
pub fn hash(parts: &[&str]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        for b in p.bytes().chain([0]) {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apps_and_skips_damaged_lines() {
        let apps = App::parse(
            "a/b\tLantern\ttv\t12\t\n\nbroken line\nc/d\t\tphone\tx\tbuiltin\n\tNo key\ttv\t1\t\n",
        );
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[0].label.as_str(), apps[0].kind, apps[0].stamp), ("Lantern", AppKind::Tv, 12));
        assert_eq!((apps[1].label.as_str(), apps[1].stamp), ("c/d", 0));
        assert!(apps[1].builtin && !apps[0].builtin);
    }

    #[test]
    fn programme_progress_is_sane() {
        let p = |w: &str| Program::parse(&format!("1\tpkg\tT\tD\t{w}\tp\ti"))[0].progress;
        assert_eq!(p("0.5"), Some(0.5));
        assert_eq!(p("7"), Some(1.0));
        assert_eq!((p("-1"), p("NaN"), p("")), (None, None, None));
    }

    #[test]
    fn a_programme_may_have_a_summary() {
        let p = Program::parse("1\tpkg\tT\tD\t\tp\ti\tTwo lines:\\nhere\n2\tpkg\tT\tD\t\tp\ti\n");
        assert_eq!(p[0].summary, "Two lines:\nhere");
        assert_eq!(p[1].summary, "");
        assert!(Program::parse("1\tpkg\tT\tD\t\tp\ti\ts\textra\n").is_empty());
    }

    #[test]
    fn inputs_without_both_fields_are_skipped() {
        let i = Input::parse("hdmi1\tHDMI 1\nbroken\nhdmi2\tHDMI 2\textra\n");
        assert_eq!(i, [Input { id: "hdmi1".into(), label: "HDMI 1".into() }]);
    }

    #[test]
    fn a_programme_may_say_more_about_itself() {
        let p = Program::parse(
            "1\tpkg\tT\tD\t0.5\tp\ti\ts\ttall\tart\tS02·E15\tFrost\tSeries|Science fiction||PG\t3120\t1560\n",
        );
        let m = &p[0].more;
        assert_eq!((m.tall.as_str(), m.art.as_str(), m.code.as_str()), ("tall", "art", "S02·E15"));
        assert_eq!(m.tags, ["SERIES", "SCIENCE FICTION", "PG"]);
        assert_eq!((m.length, m.at), (3120, 1560));
    }

    #[test]
    fn plugin_rows_keep_to_their_own_plugin() {
        let rows = PluginRow::parse(
            "row\tapp.x/resume\tResume\tspotlight\n\
             item\t7\tapp.player\tLow Orbit\tS1 E2\t0.4\tcontent://x/7\tplay:7\tA station.\n\
             item\tbroken\n\
             row\tapp.x/resume\tAgain\tstrip\n\
             row\tnoslash\tBad\tstrip\n\
             row\tapp.x/empty\tEmpty\tstrip\n",
        );
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!((r.source.as_str(), r.title.as_str(), r.spotlight), ("app.x/resume", "Resume", true));
        assert_eq!(r.items[0].id, "app.x/resume/7");
        assert_eq!((r.items[0].package.as_str(), r.items[0].summary.as_str()), ("app.player", "A station."));
        assert_eq!(Plugin::parse("app.x\t\tAbout\n\tNo package\tx\n")[0].label, "app.x");
        // A fourth field says the plugin has a set-up screen; plugins from before had three.
        let both = Plugin::parse("app.x\tX\tAbout\tsetup\napp.y\tY\tAbout\t\napp.z\tZ\tAbout\n");
        assert_eq!(both.iter().map(|p| p.setup).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn ids_separate_kinds_and_boundaries() {
        assert_ne!(hash(&["app", "x"]), hash(&["input", "x"]));
        assert_ne!(hash(&["ab", "c"]), hash(&["a", "bc"]));
        // Computed independently: a change here would orphan every cached card.
        assert_eq!(hash(&["app", "x"]), 0x195492412f2ee2fc);
    }
}
