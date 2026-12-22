//! Interface text, kept in `i18n/*.txt` so translators never have to touch code.

use std::collections::HashMap;

/// To add a language: copy `en.txt`, translate the right-hand sides, add a line here.
/// Regional files only need the entries that differ. Anything missing falls back to `en`.
const FILES: &[(&str, &str)] =
    &[("en", include_str!("../i18n/en.txt")), ("en-us", include_str!("../i18n/en-us.txt"))];

pub struct Strings(HashMap<&'static str, &'static str>);

fn entries(file: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    file.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (k.trim(), v.trim()))
}

impl Strings {
    /// `locale` is a tag such as `en-NZ` or `fr`.
    pub fn new(locale: &str) -> Self {
        let tag = locale.replace('_', "-").to_ascii_lowercase();
        let language = tag.split('-').next().unwrap_or("en");
        let mut map = HashMap::new();
        for want in ["en", language, &tag] {
            if let Some((_, file)) = FILES.iter().find(|f| f.0 == want) {
                map.extend(entries(file));
            }
        }
        Self(map)
    }

    /// An unknown key shows itself, which is ugly but never fatal.
    pub fn get(&self, key: &'static str) -> &'static str {
        self.0.get(key).copied().unwrap_or(key)
    }

    /// Fills the single `{}` in a string.
    pub fn with(&self, key: &'static str, value: &str) -> String {
        self.get(key).replacen("{}", value, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every quoted `group.name` literal in the source, which is how strings are looked up.
    fn used() -> BTreeSet<&'static str> {
        let groups: BTreeSet<_> =
            entries(FILES[0].1).filter_map(|(k, _)| k.split_once('.')).map(|(g, _)| g).collect();
        [
            include_str!("config.rs"),
            include_str!("draw.rs"),
            include_str!("halo.rs"),
            include_str!("launcher.rs"),
            include_str!("panel.rs"),
            include_str!("patterns.rs"),
        ]
        .iter()
        .flat_map(|src| src.split('"').skip(1).step_by(2))
        .filter(|s| {
            s.split_once('.').is_some_and(|(g, n)| {
                groups.contains(g) && n.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            })
        })
        .collect()
    }

    #[test]
    fn every_string_used_is_defined_and_every_definition_used() {
        let defined: BTreeSet<_> = entries(FILES[0].1).map(|(k, _)| k).collect();
        let used = used();
        assert_eq!(used.difference(&defined).collect::<Vec<_>>(), Vec::<&&str>::new(), "undefined");
        assert_eq!(defined.difference(&used).collect::<Vec<_>>(), Vec::<&&str>::new(), "unused");
    }

    #[test]
    fn translations_only_contain_known_keys_with_matching_blanks() {
        let base: HashMap<_, _> = entries(FILES[0].1).collect();
        for (tag, file) in FILES {
            for (k, v) in entries(file) {
                let en = base.get(k).unwrap_or_else(|| panic!("{tag}: unknown key {k}"));
                assert_eq!(en.matches("{}").count(), v.matches("{}").count(), "{tag}: {k}");
            }
        }
    }

    #[test]
    fn regional_spelling_wins_and_unknown_locales_get_english() {
        assert_eq!(Strings::new("en-NZ").get("row.favourites"), "Favourites");
        assert_eq!(Strings::new("en_US").get("row.favourites"), "Favorites");
        assert_eq!(Strings::new("tlh").get("row.apps"), "Apps");
        assert_eq!(Strings::new("").get("row.apps"), "Apps");
    }
}
