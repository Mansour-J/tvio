//! Scenario files: a remote control, written down.
//!
//! ```text
//! # Add the first app to Favourites.
//! press down
//! hold ok
//! press down
//! press ok
//! expect card "Favourites" "Lantern"
//! snap favourite-added
//! # Leave the remote alone for six seconds, during which nothing may be drawn.
//! wait 6 still
//! ```

use crate::picture::Picture;
use std::path::Path;
use tvio_core::{Key, View};

/// Anything that can be operated with a remote and looked at.
pub trait Driver {
    /// Presses a button and waits until the screen is still.
    fn press(&mut self, key: Key, hold: bool) -> Result<(), String>;
    /// Presses a button and moves on at once, the way people do when they know the way.
    fn tap(&mut self, key: Key) -> Result<(), String>;
    /// Leaves the remote alone for a while. Returns how many frames were drawn meanwhile.
    fn wait(&mut self, seconds: f64) -> Result<u32, String>;
    fn view(&mut self) -> Result<View, String>;
    /// Takes the last request made to the system, such as `launch lantern`.
    fn launched(&mut self) -> Result<Option<String>, String>;
    fn picture(&mut self) -> Result<Picture, String>;
    fn size(&self) -> (u32, u32);
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Press {
        key: Key,
        times: u32,
        hold: bool,
    },
    /// Moves down (or up) a menu until the named item has focus, then presses OK.
    Choose(String),
    Expect(Check),
    Snap(String),
    /// Leaves the remote alone. `still` means nothing may be drawn meanwhile.
    Wait {
        seconds: f64,
        still: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Check {
    Screen(String),
    Focus(String),
    Row(String),
    Card(String, String),
    NoCard(String, String),
    /// The card a row is at: the one with focus, or a spotlight's front card.
    Front(String, String),
    Order(String, Vec<String>),
    Panel(String),
    Item(String, Option<String>),
    NoItem(String),
    Toast(String),
    Asked(String),
    NothingAsked,
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    steps: Vec<(usize, Step)>,
}

/// Splits a line into words, keeping "quoted phrases" together.
fn words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        let (word, tail) = match rest.strip_prefix('"') {
            Some(r) => r.split_once('"').ok_or("missing closing quote")?,
            None => rest.split_once(' ').unwrap_or((rest, "")),
        };
        out.push(word.to_string());
        rest = tail.trim_start();
    }
    Ok(out)
}

fn parse_step(line: &str) -> Result<Step, String> {
    let w = words(line)?;
    let w: Vec<&str> = w.iter().map(String::as_str).collect();
    let key = |name: &str| Key::from_name(name).ok_or_else(|| format!("unknown button {name:?}"));
    let s = |v: &str| v.to_string();
    Ok(match w[..] {
        ["press", k] => Step::Press { key: key(k)?, times: 1, hold: false },
        ["press", k, n] => {
            let times = n.strip_prefix('x').and_then(|n| n.parse().ok()).ok_or("expected a count like x3")?;
            Step::Press { key: key(k)?, times, hold: false }
        }
        ["hold", k] => Step::Press { key: key(k)?, times: 1, hold: true },
        ["choose", item] => Step::Choose(s(item)),
        ["snap", name] => Step::Snap(s(name)),
        ["wait", t, ref still @ ..] if matches!(still, [] | ["still"]) => {
            let seconds = t.parse().ok().filter(|t: &f64| *t >= 0.0).ok_or("expected seconds, like 2.5")?;
            Step::Wait { seconds, still: !still.is_empty() }
        }
        ["expect", "screen", v] => Step::Expect(Check::Screen(s(v))),
        ["expect", "focus", v] => Step::Expect(Check::Focus(s(v))),
        ["expect", "row", v] => Step::Expect(Check::Row(s(v))),
        ["expect", "card", row, v] => Step::Expect(Check::Card(s(row), s(v))),
        ["expect", "no", "card", row, v] => Step::Expect(Check::NoCard(s(row), s(v))),
        ["expect", "front", row, v] => Step::Expect(Check::Front(s(row), s(v))),
        ["expect", "order", row, ref list @ ..] => {
            Step::Expect(Check::Order(s(row), list.iter().map(|v| s(v)).collect()))
        }
        ["expect", "panel", v] => Step::Expect(Check::Panel(s(v))),
        ["expect", "item", v] => Step::Expect(Check::Item(s(v), None)),
        ["expect", "item", v, value] => Step::Expect(Check::Item(s(v), Some(s(value)))),
        ["expect", "no", "item", v] => Step::Expect(Check::NoItem(s(v))),
        ["expect", "toast", v] => Step::Expect(Check::Toast(s(v))),
        ["expect", "asked", v] => Step::Expect(Check::Asked(s(v))),
        ["expect", "nothing", "asked"] => Step::Expect(Check::NothingAsked),
        _ => return Err(format!("cannot understand {line:?}")),
    })
}

impl Scenario {
    pub fn parse(name: &str, text: &str) -> Result<Scenario, String> {
        let steps = text
            .lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l.trim()))
            .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
            .map(|(n, l)| parse_step(l).map(|s| (n, s)).map_err(|e| format!("{name}:{n}: {e}")))
            .collect::<Result<_, _>>()?;
        Ok(Scenario { name: name.into(), steps })
    }

    /// Reads every scenario in a folder, in name order.
    pub fn load_all(dir: &Path) -> Result<Vec<Scenario>, String> {
        let read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .map_err(read)?
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "tvio"))
            .collect();
        files.sort();
        if files.is_empty() {
            return Err(format!("no scenarios in {}", dir.display()));
        }
        files
            .iter()
            .map(|p| {
                let name = p.file_stem().unwrap_or_default().to_string_lossy();
                Scenario::parse(&name, &std::fs::read_to_string(p).map_err(read)?)
            })
            .collect()
    }

    /// Plays the scenario and returns its screenshots, by name.
    pub fn pictures(&self, d: &mut dyn Driver) -> Result<Vec<(String, Picture)>, String> {
        let mut all = Vec::new();
        self.run(d, &mut |name, picture| {
            all.push((name.to_string(), picture));
            Ok(())
        })?;
        Ok(all)
    }

    /// Plays the scenario. `snap` receives each named screenshot and decides if it is right.
    pub fn run(
        &self,
        d: &mut dyn Driver,
        snap: &mut dyn FnMut(&str, Picture) -> Result<(), String>,
    ) -> Result<(), String> {
        for (line, step) in &self.steps {
            self.step(d, step, snap).map_err(|e| format!("{}:{line}: {e}", self.name))?;
        }
        Ok(())
    }

    fn step(
        &self,
        d: &mut dyn Driver,
        step: &Step,
        snap: &mut dyn FnMut(&str, Picture) -> Result<(), String>,
    ) -> Result<(), String> {
        match step {
            Step::Press { key, times, hold } => {
                for _ in 1..*times {
                    d.tap(*key)?;
                }
                d.press(*key, *hold)
            }
            Step::Choose(item) => {
                let p = d.view()?.panel.ok_or("no menu is open")?;
                let want = p.items.iter().position(|i| i.0 == *item);
                let want = want.ok_or_else(|| format!("no {item:?} in {:?}", labels(&p.items)))?;
                let key = if want > p.index { Key::Down } else { Key::Up };
                for _ in 0..want.abs_diff(p.index) {
                    d.press(key, false)?;
                }
                let focus = d.view()?.focus;
                if focus != *item {
                    return Err(format!("wanted {item:?} but landed on {focus:?}"));
                }
                d.press(Key::Ok, false)
            }
            Step::Snap(name) => {
                let picture = d.picture()?;
                snap(&format!("{}-{name}", self.name), picture)
            }
            Step::Wait { seconds, still } => match d.wait(*seconds)? {
                n if *still && n > 0 => Err(format!("drew {n} frames while left alone")),
                _ => Ok(()),
            },
            Step::Expect(c) => check(d, c),
        }
    }
}

fn labels(items: &[(String, String)]) -> Vec<&str> {
    items.iter().map(|i| i.0.as_str()).collect()
}

fn same(what: &str, want: &str, got: &str) -> Result<(), String> {
    if want == got { Ok(()) } else { Err(format!("expected {what} {want:?}, found {got:?}")) }
}

fn check(d: &mut dyn Driver, c: &Check) -> Result<(), String> {
    match c {
        Check::Asked(want) => {
            return same("a request to", want, &d.launched()?.unwrap_or_else(|| "nothing".into()));
        }
        Check::NothingAsked => {
            return d.launched()?.map_or(Ok(()), |got| Err(format!("did not expect {got:?}")));
        }
        _ => {}
    }
    let v = d.view()?;
    let row = |title: &str| {
        v.rows.iter().find(|r| r.title == title).map(|r| r.cards.as_slice()).unwrap_or_default()
    };
    let panel = || v.panel.as_ref().ok_or("no menu is open".to_string());
    match c {
        Check::Screen(s) => same("screen", s, &v.screen),
        Check::Focus(s) => same("focus on", s, &v.focus),
        Check::Row(s) => same("row", s, &v.row),
        Check::Card(r, c) if row(r).contains(c) => Ok(()),
        Check::Card(r, c) => Err(format!("no {c:?} in {r:?}, which has {:?}", row(r))),
        Check::NoCard(r, c) if !row(r).contains(c) => Ok(()),
        Check::NoCard(r, c) => Err(format!("{c:?} should not be in {r:?}")),
        Check::Front(r, c) => {
            let at = v.rows.iter().find(|row| row.title == *r).and_then(|row| row.cards.get(row.index));
            same(&format!("{r:?} to be at"), c, at.map_or("nothing", String::as_str))
        }
        Check::Order(r, want) => {
            let got = row(r);
            // Only the start needs spelling out for a long row.
            let same = got.len() >= want.len() && got[..want.len()] == want[..];
            if same { Ok(()) } else { Err(format!("{r:?} should start {want:?}, but is {got:?}")) }
        }
        Check::Panel(s) => same("menu", s, &panel()?.title),
        Check::Item(label, value) => {
            let p = panel()?;
            let found = p.items.iter().find(|i| i.0 == *label);
            let found = found.ok_or_else(|| format!("no {label:?} in {:?}", labels(&p.items)))?;
            value.as_ref().map_or(Ok(()), |want| same(label, want, &found.1))
        }
        Check::NoItem(label) if panel()?.items.iter().all(|i| i.0 != *label) => Ok(()),
        Check::NoItem(label) => Err(format!("{label:?} should not be offered")),
        Check::Toast(s) => same("message", s, v.toast.as_deref().unwrap_or("none")),
        Check::Asked(_) | Check::NothingAsked => unreachable!("handled above"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_check_says_what_it_found() {
        let menu = "press down x2\npress menu\n";
        for (steps, why) in [
            ("choose \"X\"", "no menu is open"),
            ("expect panel \"X\"", "no menu is open"),
            ("expect card \"Apps\" \"X\"", "no \"X\" in \"Apps\", which has [\"Cabin\""),
            ("expect no card \"Apps\" \"Cabin\"", "\"Cabin\" should not be in \"Apps\""),
            ("expect toast \"X\"", "expected message \"X\", found \"none\""),
            ("expect asked \"X\"", "expected a request to \"X\", found \"nothing\""),
            ("press down x2\npress ok\nexpect nothing asked", "did not expect \"launch cabin\""),
            (&format!("{menu}choose \"X\""), "no \"X\" in [\"Open\""),
            (&format!("{menu}expect item \"X\""), "no \"X\" in [\"Open\""),
            (&format!("{menu}expect no item \"Open\""), "\"Open\" should not be offered"),
        ] {
            let mut d = crate::Headless::new(640, 360);
            let e = Scenario::parse("x", steps).unwrap().run(&mut d, &mut |_, _| Ok(())).unwrap_err();
            assert!(e.contains(why), "{steps}: {e}");
        }
        let e = Scenario::load_all(Path::new(env!("CARGO_MANIFEST_DIR"))).err().unwrap();
        assert!(e.starts_with("no scenarios in"), "{e}");
    }

    #[test]
    fn mistakes_name_the_line() {
        let e = Scenario::parse("x", "press down\n\n# fine\npress sideways").unwrap_err();
        assert_eq!(e, "x:4: unknown button \"sideways\"");
        assert!(Scenario::parse("x", "expect focus \"Lan").unwrap_err().contains("closing quote"));
        assert!(Scenario::parse("x", "press down 3").is_err());
        assert!(Scenario::parse("x", "dance").is_err());
        assert!(
            Scenario::parse("x", "wait soon").is_err() && Scenario::parse("x", "wait 2 quietly").is_err()
        );
        assert!(Scenario::parse("x", "wait -1").is_err());
    }

    #[test]
    fn waits_say_how_long_and_whether_anything_may_move() {
        let s = Scenario::parse("x", "wait 2.5\nwait 6 still").unwrap();
        assert_eq!(s.steps[0].1, Step::Wait { seconds: 2.5, still: false });
        assert_eq!(s.steps[1].1, Step::Wait { seconds: 6.0, still: true });
    }

    #[test]
    fn quoted_phrases_stay_whole() {
        let s = Scenario::parse("x", "expect card \"Phone apps\" \"Pocket Atlas\"").unwrap();
        assert_eq!(s.steps[0].1, Step::Expect(Check::Card("Phone apps".into(), "Pocket Atlas".into())));
    }
}
