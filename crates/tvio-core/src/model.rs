//! What there is to show: apps, inputs and part-watched programmes.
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
        records(tsv)
            .filter_map(|f| {
                let [id, package, title, detail, watched, poster, intent] = f[..] else { return None };
                Some(Program {
                    id: id.into(),
                    package: package.into(),
                    title: title.into(),
                    detail: detail.into(),
                    progress: watched
                        .parse::<f32>()
                        .ok()
                        .filter(|p| p.is_finite() && *p >= 0.0)
                        .map(|p| p.min(1.0)),
                    poster: poster.into(),
                    intent: intent.into(),
                })
            })
            .collect()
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
        }
    }

    pub fn program(p: &Program) -> Tile {
        Tile {
            id: hash(&["program", &p.id]),
            label: p.title.clone(),
            detail: p.detail.clone(),
            progress: p.progress,
            stamp: hash(&[&p.poster]),
            what: What::Program {
                package: p.package.clone(),
                intent: p.intent.clone(),
                poster: p.poster.clone(),
            },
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
    fn ids_separate_kinds_and_boundaries() {
        assert_ne!(hash(&["app", "x"]), hash(&["input", "x"]));
        assert_ne!(hash(&["ab", "c"]), hash(&["a", "bc"]));
        // Computed independently: a change here would orphan every cached card.
        assert_eq!(hash(&["app", "x"]), 0x195492412f2ee2fc);
    }
}
