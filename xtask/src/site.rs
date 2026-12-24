//! The product site in `site/`: plain pages written by hand, sharing one header, menu and
//! footer. `cargo xtask site` writes those into every page, so they can't drift apart, and
//! `cargo xtask check` fails when a page's copy is out of date or a page links to a file or
//! page that isn't there.

use crate::tools::{Res, read, root, write};
use std::path::Path;

/// The pages, in menu order: file, menu label. Home is in the menu on small screens only;
/// on wide ones the brand is the way home.
const PAGES: [(&str, &str); 6] = [
    ("index.html", "Home"),
    ("features.html", "Features"),
    ("themes.html", "Themes"),
    ("plugins.html", "Plugins"),
    ("speed.html", "Speed"),
    ("developers.html", "Developers"),
];

const INSTALL: &str = "install.html";
/// Linked from the footer only. Google Play and Tvio itself name its address, so it stays put.
const PRIVACY: &str = "privacy.html";
const REPO: &str = "https://github.com/Mansour-J/tvio";

const BRAND: &str = r##"<svg viewBox="0 0 64 64" aria-hidden="true"><rect width="64" height="64" rx="14" fill="#211E1C"/><g fill="#FFB454" transform="translate(32 32) scale(0.9) translate(-54.5 -54)"><path d="M41,33h9a5,5 0,0 1,0,10h-9a5,5 0,0 1,0,-10z"/><path d="M41,49h27a5,5 0,0 1,0,10h-27a5,5 0,0 1,0,-10z"/><path d="M41,65h9a5,5 0,0 1,0,10h-9a5,5 0,0 1,0,-10z"/></g></svg>"##;

fn href(file: &str) -> String {
    if file == "index.html" { "/".into() } else { format!("/{file}") }
}

fn link(file: &str, label: &str, page: &str) -> String {
    let current = if file == page { r#" aria-current="page""# } else { "" };
    format!(r#"<a href="{}"{current}>{label}</a>"#, href(file))
}

fn header(page: &str) -> String {
    let wide: Vec<String> =
        PAGES.iter().filter(|(f, _)| *f != "index.html").map(|(f, l)| link(f, l, page)).collect();
    let mut all: Vec<String> = PAGES.iter().map(|(f, l)| link(f, l, page)).collect();
    all.insert(5, link(INSTALL, "Install", page));
    let install_current = if page == INSTALL { r#" aria-current="page""# } else { "" };
    format!(
        r#"<header class="top">
  <div class="wrap">
    <a class="brand" href="/" aria-label="Tvio, home">
      {BRAND}
      Tvio
    </a>
    <nav class="pages" aria-label="Pages">
      {wide}
    </nav>
    <a class="button primary small" href="/{INSTALL}"{install_current}>Install</a>
    <details class="menu">
      <summary><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>Menu</summary>
      <nav aria-label="Pages">
        {all}
      </nav>
    </details>
  </div>
</header>
"#,
        wide = wide.join("\n      "),
        all = all.join("\n        "),
    )
}

fn footer() -> String {
    let pages: Vec<String> = PAGES
        .iter()
        .map(|(f, l)| (f, l))
        .chain([(&INSTALL, &"Install")])
        .map(|(f, l)| format!(r#"<li><a href="{}">{l}</a></li>"#, href(f)))
        .collect();
    format!(
        r#"<footer>
  <div class="wrap foot">
    <div class="about">
      <a class="brand" href="/" aria-label="Tvio, home">{BRAND}Tvio</a>
      <p>A free launcher for Android TV and Google TV. No ads, sign-up or tracking.</p>
    </div>
    <nav aria-label="Site">
      <h2>Tvio</h2>
      <ul>
        {pages}
      </ul>
    </nav>
    <nav aria-label="Project">
      <h2>Project</h2>
      <ul>
        <li><a href="{REPO}">Source on GitHub</a></li>
        <li><a href="{REPO}/blob/main/CONTRIBUTING.md#reporting-a-problem">Report a problem</a></li>
        <li><a href="{REPO}/blob/main/devices/README.md">Add your TV</a></li>
        <li><a href="{REPO}/blob/main/docs/BACKLOG.md">What's next</a></li>
        <li><a href="/{PRIVACY}">Privacy policy</a></li>
      </ul>
    </nav>
  </div>
  <div class="wrap legal">
    <p>© 2026 Tvio contributors. <a href="{REPO}/blob/main/LICENSE-MIT">MIT</a> or <a href="{REPO}/blob/main/LICENSE-APACHE">Apache-2.0</a>.</p>
    <p>An independent project. The pictures are drawn by Tvio itself, with real films and apps as examples (<a href="/#credits">credits</a>). Tvio isn't connected with, or endorsed by, any of them. Android TV and Google TV are trademarks of Google LLC; other names and logos belong to their owners. Typeface: Atkinson Hyperlegible Next (<a href="/fonts/OFL.txt">SIL OFL</a>).</p>
  </div>
</footer>
"#,
        pages = pages.join("\n        "),
    )
}

/// Replaces from `start` up to and including `end` with `with`.
fn replace(text: &str, start: &str, end: &str, with: &str, file: &str) -> Res<String> {
    let a = text.find(start).ok_or(format!("site/{file} has no {start}"))?;
    let b = text[a..].find(end).ok_or(format!("site/{file} has no {end}"))? + a + end.len();
    let b = if text[b..].starts_with('\n') { b + 1 } else { b };
    Ok(format!("{}{}{}", &text[..a], with, &text[b..]))
}

/// Every `href="/..."`, `src="/..."` and `poster="/..."` in a page names a file in `site/`.
fn missing(site: &Path, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["href=\"/", "src=\"/", "srcset=\"/", "poster=\"/"] {
        let mut rest = text;
        while let Some(i) = rest.find(attr) {
            rest = &rest[i + attr.len() - 1..];
            let value = &rest[..rest.find('"').unwrap_or(rest.len())];
            for part in value.split(',') {
                let path = part.split_whitespace().next().unwrap_or("");
                let path = path.split(['#', '?']).next().unwrap_or("");
                let file = if path == "/" { "index.html".to_string() } else { path[1..].to_string() };
                if !file.is_empty() && !site.join(&file).exists() {
                    out.push(path.to_string());
                }
            }
            rest = &rest[1..];
        }
    }
    out
}

/// Writes the shared parts into every page, or with `check` only says whether they're in
/// step and every link to the site's own files works.
pub fn run(check: bool) -> Res {
    let site = root().join("site");
    let mut files: Vec<&str> = PAGES.iter().map(|(f, _)| *f).collect();
    files.extend([INSTALL, PRIVACY]);
    let mut stale = Vec::new();
    let mut broken = Vec::new();
    for file in files {
        let path = site.join(file);
        let text = String::from_utf8(read(&path)?).map_err(|e| e.to_string())?.replace("\r\n", "\n");
        let new = replace(&text, "<header class=\"top\">", "</header>", &header(file), file)?;
        let new = replace(&new, "<footer>", "</footer>", &footer(), file)?;
        broken.extend(missing(&site, &new).into_iter().map(|p| format!("{file}: {p}")));
        if new != text {
            if check {
                stale.push(file);
            } else {
                write(&path, new)?;
                println!("Wrote site/{file}");
            }
        }
    }
    if !broken.is_empty() {
        return Err(format!("the site links to files that aren't there:\n  {}", broken.join("\n  ")));
    }
    if !stale.is_empty() {
        return Err(format!(
            "the menu or footer in site/{} is out of date; run `cargo xtask site`",
            stale.join(", site/")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_page_is_marked_in_both_menus() {
        let h = header("themes.html");
        assert_eq!(h.matches(r#"href="/themes.html" aria-current="page""#).count(), 2);
        assert_eq!(h.matches("aria-current").count(), 2);
        // Home is only in the small-screen menu.
        assert_eq!(h.matches(r#"href="/""#).count(), 2, "brand and menu");
    }

    #[test]
    fn install_is_the_button_and_in_the_menu() {
        let h = header("install.html");
        assert!(h.contains(r#"class="button primary small" href="/install.html" aria-current="page""#));
        assert!(h.contains(r#"<a href="/install.html" aria-current="page">Install</a>"#));
    }

    #[test]
    fn replacing_keeps_what_is_around() {
        let page = "a\n<footer>old</footer>\nb";
        assert_eq!(replace(page, "<footer>", "</footer>", "NEW\n", "x").unwrap(), "a\nNEW\nb");
    }
}
