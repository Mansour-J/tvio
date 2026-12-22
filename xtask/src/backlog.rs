//! The backlog: `docs/BACKLOG.md` is written by hand, and `docs/backlog.html` is made from
//! it as a board to open in a browser.

use crate::tools::{Res, read, root, write};

const REPO: &str = "https://github.com/Mansour-J/tvio";

#[derive(Debug, PartialEq)]
struct Item {
    title: String,
    /// What it is, as written: may hold `code`, [links](url) and #12.
    text: String,
    area: String,
    size: Option<String>,
    refs: Vec<u32>,
}

#[derive(Debug, PartialEq)]
struct Column {
    name: String,
    items: Vec<Item>,
}

/// Writes the board, or with `check` only says whether it is up to date.
pub fn run(check: bool) -> Res {
    let source = root().join("docs/BACKLOG.md");
    let text = String::from_utf8(read(&source)?).map_err(|e| e.to_string())?;
    let html = render(&parse(&text.replace("\r\n", "\n"))?);
    let path = root().join("docs/backlog.html");
    if check {
        let now = read(&path).map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")).unwrap_or_default();
        return if now == html {
            Ok(())
        } else {
            Err("docs/backlog.html is out of date; run `cargo xtask backlog`".into())
        };
    }
    write(&path, html)?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn parse(md: &str) -> Res<Vec<Column>> {
    let mut columns: Vec<Column> = Vec::new();
    for (n, line) in md.lines().enumerate() {
        let at = |what: &str| format!("docs/BACKLOG.md line {}: {what}", n + 1);
        if let Some(name) = line.strip_prefix("## ") {
            columns.push(Column { name: name.trim().into(), items: Vec::new() });
            continue;
        }
        let Some(rest) = line.strip_prefix("- ") else { continue };
        let column = columns.last_mut().ok_or_else(|| at("an item before the first ## heading"))?;
        let rest = rest.strip_prefix("**").ok_or_else(|| at("an item starts with its title in **bold**"))?;
        let (title, rest) = rest.split_once("**").ok_or_else(|| at("the title's ** is not closed"))?;
        let rest = rest.strip_prefix(" — ").ok_or_else(|| at("put \" — \" after the title"))?;
        // Tags and references sit at the end of the line, after what the item is.
        let mut words: Vec<&str> = rest.split(' ').collect();
        let mut tags = Vec::new();
        let mut refs = Vec::new();
        while let Some(&last) = words.last() {
            if let Some(tag) = last.strip_prefix('`').and_then(|t| t.strip_suffix('`')) {
                tags.push(tag.to_string());
            } else if let Some(r) = last.strip_prefix('#').and_then(|r| r.parse().ok()) {
                refs.push(r);
            } else {
                break;
            }
            words.pop();
        }
        tags.reverse();
        refs.reverse();
        let mut tags = tags.into_iter();
        let area =
            tags.next().ok_or_else(|| at("end the item with its area in backticks, such as `core`"))?;
        if !AREAS.contains(&area.as_str()) {
            return Err(at(&format!("{area:?} is not an area; use one of {}", AREAS.join(", "))));
        }
        let size = tags.next();
        if let Some(s) = &size
            && !SIZES.contains(&s.as_str())
        {
            return Err(at(&format!("{s:?} is not a size; use small, medium or large")));
        }
        if let Some(extra) = tags.next() {
            return Err(at(&format!("one area and one size at most; {extra:?} is one too many")));
        }
        column.items.push(Item { title: title.into(), text: words.join(" "), area, size, refs });
    }
    if columns.is_empty() {
        return Err("docs/BACKLOG.md has no ## sections".into());
    }
    Ok(columns)
}

const AREAS: [&str; 7] = ["core", "android", "plugins", "site", "ci", "bench", "docs"];
const SIZES: [&str; 3] = ["small", "medium", "large"];

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The little Markdown an item may hold: `code`, [links](url) and #12.
fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some((code, tail)) = after.split_once('`')
        {
            out += &format!("<code>{}</code>", escape(code));
            rest = tail;
        } else if let Some(after) = rest.strip_prefix('[')
            && let Some((text, tail)) = after.split_once("](")
            && let Some((url, tail)) = tail.split_once(')')
        {
            out += &format!("<a href=\"{}\">{}</a>", escape(url), escape(text));
            rest = tail;
        } else if let Some(after) = rest.strip_prefix('#')
            && let Some(len) =
                after.find(|c: char| !c.is_ascii_digit()).or(Some(after.len())).filter(|&l| l > 0)
        {
            let n = &after[..len];
            out += &format!("<a href=\"{REPO}/issues/{n}\">#{n}</a>");
            rest = &after[len..];
        } else {
            let c = rest.chars().next().unwrap_or_default();
            out += &escape(&c.to_string());
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn render(columns: &[Column]) -> String {
    let total: usize = columns.iter().map(|c| c.items.len()).sum();
    let areas: Vec<&str> = AREAS.iter().copied().filter(|a| columns_have(columns, a)).collect();
    let mut h = String::new();
    let mut line = |s: &str| {
        h += s;
        h.push('\n');
    };
    line("<!DOCTYPE html>");
    line("<!-- Made by `cargo xtask backlog` from docs/BACKLOG.md. Edit that file, not this one. -->");
    line("<html lang=\"en\">");
    line("<head>");
    line("<meta charset=\"utf-8\">");
    line("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    line("<title>Tvio backlog</title>");
    line("<style>");
    line(STYLE.trim());
    for a in &areas {
        line(&format!(
            "body:has(#area-{a}:checked) .item:not([data-area=\"{a}\"]) {{ display: none; }}\n\
             body:has(#area-{a}:checked) label[for=\"area-{a}\"] {{ background: var(--lamp); color: var(--ink); }}"
        ));
    }
    line("</style>");
    line("</head>");
    line("<body>");
    line("<header>");
    line("  <p class=\"kicker\">Tvio</p>");
    line("  <h1>Backlog</h1>");
    line(&format!(
        "  <p class=\"lede\">{total} items. Made from <a href=\"{REPO}/blob/main/docs/BACKLOG.md\">docs/BACKLOG.md</a>; \
         change that file and run <code>cargo xtask backlog</code>.</p>"
    ));
    line("</header>");
    line("<fieldset class=\"filters\">");
    line("  <legend>Show</legend>");
    line(
        "  <input type=\"radio\" name=\"area\" id=\"area-all\" checked><label for=\"area-all\">Everything</label>",
    );
    for a in &areas {
        line(&format!(
            "  <input type=\"radio\" name=\"area\" id=\"area-{a}\"><label for=\"area-{a}\">{a}</label>"
        ));
    }
    line("</fieldset>");
    line("<main class=\"board\">");
    for c in columns {
        let id = c.name.to_lowercase().replace(' ', "-");
        line(&format!("  <section class=\"column {id}\" aria-labelledby=\"col-{id}\">"));
        line(&format!(
            "    <h2 id=\"col-{id}\">{} <span class=\"count\">{}</span></h2>",
            escape(&c.name),
            c.items.len()
        ));
        if c.items.is_empty() {
            line("    <p class=\"none\">Nothing here at the moment.</p>");
            line("  </section>");
            continue;
        }
        line("    <ul>");
        for i in &c.items {
            line(&format!("      <li class=\"item\" data-area=\"{}\">", i.area));
            line(&format!("        <h3>{}</h3>", escape(&i.title)));
            line(&format!("        <p>{}</p>", inline(&i.text)));
            let mut tags = format!("<span class=\"tag area\">{}</span>", i.area);
            if let Some(s) = &i.size {
                tags += &format!("<span class=\"tag size {s}\">{s}</span>");
            }
            for r in &i.refs {
                tags += &format!("<a class=\"tag ref\" href=\"{REPO}/issues/{r}\">#{r}</a>");
            }
            line(&format!("        <p class=\"tags\">{tags}</p>"));
            line("      </li>");
        }
        line("    </ul>");
        line("  </section>");
    }
    line("</main>");
    line("</body>");
    line("</html>");
    h
}

fn columns_have(columns: &[Column], area: &str) -> bool {
    columns.iter().flat_map(|c| &c.items).any(|i| i.area == area)
}

const STYLE: &str = r#"
:root {
  --wall: #0f0e0e; --sheet: #1c1b1c; --line: #2e2c2d; --text: #f3efe8; --muted: #a9a29a;
  --lamp: #ffb454; --ink: #18140e; --radius: 14px;
  color-scheme: dark;
}
* { box-sizing: border-box; }
body {
  margin: 0; padding: 48px clamp(16px, 4vw, 56px) 64px; background: var(--wall); color: var(--text);
  font: 16px/1.5 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
}
a { color: var(--lamp); }
code { font: 0.9em ui-monospace, "Cascadia Code", Menlo, monospace; background: #ffffff12; padding: 1px 5px; border-radius: 5px; }
header { max-width: 900px; margin-bottom: 28px; }
.kicker { color: var(--lamp); font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; font-size: 13px; margin: 0; }
h1 { font-size: clamp(32px, 5vw, 48px); margin: 4px 0 8px; letter-spacing: -0.02em; }
.lede { color: var(--muted); margin: 0; }
.filters { border: 0; padding: 0; margin: 0 0 28px; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
.filters legend { float: left; color: var(--muted); margin-right: 8px; font-size: 14px; }
.filters input { position: absolute; opacity: 0; pointer-events: none; }
.filters label { cursor: pointer; padding: 6px 14px; border: 1px solid var(--line); border-radius: 999px; font-size: 14px; }
.filters input:focus-visible + label { outline: 2px solid var(--lamp); outline-offset: 2px; }
body:has(#area-all:checked) label[for="area-all"] { background: var(--lamp); color: var(--ink); }
.board { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 20px; align-items: start; }
.column { background: var(--sheet); border: 1px solid var(--line); border-radius: var(--radius); padding: 18px; }
.column h2 { font-size: 15px; text-transform: uppercase; letter-spacing: 0.08em; margin: 0 0 14px; display: flex; justify-content: space-between; }
.column.now h2 { color: var(--lamp); }
.column.done { opacity: 0.8; }
.count { color: var(--muted); font-weight: 400; }
.none { color: var(--muted); margin: 0; }
ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 12px; }
.item { background: #ffffff08; border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; }
.item h3 { font-size: 16px; margin: 0 0 6px; }
.item p { margin: 0; color: var(--muted); font-size: 14px; }
.tags { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px !important; }
.tag { font-size: 12px; padding: 2px 9px; border-radius: 999px; background: #ffffff10; color: var(--text); text-decoration: none; }
.tag.area { background: #ffb45422; color: var(--lamp); }
.tag.size.large { background: #ff7e6722; color: #ff9d8a; }
.tag.size.medium { background: #7abeff22; color: #9ccfff; }
.tag.size.small { background: #76dbaa22; color: #8fe6bc; }
@media (prefers-color-scheme: light) {
  :root { --wall: #f6f3ee; --sheet: #ffffff; --line: #e4ded5; --text: #1d1a17; --muted: #5f5850; --lamp: #b86a00; color-scheme: light; }
  .item { background: #00000005; }
  .tag { background: #00000010; }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_items_tags_and_references() {
        let c = parse(
            "## Now\n\n- **Plugins** — Rows from `apps`, see [Halo](https://x). `plugins` `large` #4\n",
        )
        .unwrap();
        let i = &c[0].items[0];
        assert_eq!((c[0].name.as_str(), i.title.as_str()), ("Now", "Plugins"));
        assert_eq!(i.text, "Rows from `apps`, see [Halo](https://x).");
        assert_eq!(
            (i.area.as_str(), i.size.as_deref(), i.refs.as_slice()),
            ("plugins", Some("large"), &[4][..])
        );
        let html = inline(&i.text);
        assert!(html.contains("<code>apps</code>") && html.contains("<a href=\"https://x\">Halo</a>"));
    }

    #[test]
    fn says_what_is_wrong_and_where() {
        let e = parse("## Now\n- **A** — no tags\n").unwrap_err();
        assert!(e.contains("line 2") && e.contains("area"), "{e}");
        let e = parse("## Now\n- **A** — x `cooking`\n").unwrap_err();
        assert!(e.contains("not an area"), "{e}");
        assert!(parse("- **A** — x `core`\n").unwrap_err().contains("before the first"));
    }

    #[test]
    fn escapes_what_it_shows() {
        assert_eq!(inline("a <b> & #7"), format!("a &lt;b&gt; &amp; <a href=\"{REPO}/issues/7\">#7</a>"));
    }

    #[test]
    fn the_backlog_reads() {
        let text = String::from_utf8(read(&root().join("docs/BACKLOG.md")).unwrap()).unwrap();
        let columns = parse(&text.replace("\r\n", "\n")).unwrap();
        assert!(columns.iter().any(|c| c.name == "Now"));
        assert!(columns.iter().any(|c| !c.items.is_empty()));
    }
}
