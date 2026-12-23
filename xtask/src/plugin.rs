//! Builds the plugins in `plugins/`. See docs/PLUGINS.md.
//!
//! - `sample`: offers Tvio two rows of the demo catalogue's made-up titles, with generated
//!   posters. A plugin to start from.
//! - `watched-lately`: what the user was watching on Plex, Jellyfin, Emby, Kodi and
//!   Stremio. Its core is plain Java, tested here against stand-ins for each service.

use crate::apk::{self, Flavour, Shell};
use crate::catalogue::encode;
use crate::device::Device;
use crate::tools::{Res, Run, Sdk, files, java, root, write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tvio_testkit::demo;

pub struct Plugin {
    /// Its folder in `plugins/`, and how commands name it.
    pub name: &'static str,
    pub package: &'static str,
    /// What the user switches on in Tvio.
    pub label: &'static str,
    /// Where the build puts it.
    pub file: &'static str,
}

pub const SAMPLE: Plugin =
    Plugin { name: "sample", package: demo::PLUGIN, label: "Sample library", file: "tvio-sample-plugin.apk" };
pub const WATCHED: Plugin = Plugin {
    name: "watched-lately",
    package: demo::WATCHED,
    label: "Watched Lately",
    file: "tvio-watched-lately.apk",
};
pub const ALL: [&Plugin; 2] = [&SAMPLE, &WATCHED];

/// The plugins a command names, or all of them.
pub fn pick(name: Option<&str>) -> Res<Vec<&'static Plugin>> {
    match name {
        None => Ok(ALL.to_vec()),
        Some(n) => ALL.iter().find(|p| p.name == n).map(|p| vec![*p]).ok_or_else(|| {
            let names: Vec<_> = ALL.iter().map(|p| p.name).collect();
            format!("no plugin called {n:?}; there are {}", names.join(" and "))
        }),
    }
}

/// Builds a plugin and returns where it is. A release is signed with the release key, as
/// Tvio's own release is.
pub fn build(p: &Plugin, flavour: Flavour) -> Res<PathBuf> {
    let sdk = Sdk::find()?;
    let assets = if p.name == SAMPLE.name {
        let dir = root().join("target/apk/sample-plugin-assets");
        catalogue(&dir)?;
        Some(dir)
    } else {
        None
    };
    let app = Shell {
        source: root().join("plugins").join(p.name),
        package: p.package,
        label: None,
        assets,
        play: false,
    };
    let work = apk::workshop(&format!("{}-plugin", p.name));
    let zip = apk::shell(&sdk, &app, &work)?;
    let plain = work.join("unsigned.apk");
    write(&plain, zip.finish())?;
    let done = root().join("out").join(p.file);
    apk::sign(&sdk, flavour, &plain, &done)?;
    let zipalign = sdk.build_tools()?.join("zipalign");
    Command::new(zipalign).args(["-c", "-P", "16", "4"]).arg(&done).read()?;
    Ok(done)
}

/// Builds plugins and puts them on a device. Tvio shows nothing from one until it is
/// switched on in Settings, Plugins.
pub fn install(d: &Device, which: &[&Plugin]) -> Res {
    for p in which {
        d.install(&build(p, Flavour::Dev)?)?;
        println!("Installed. In Tvio: Settings, Plugins, then switch on {:?}.", p.label);
    }
    Ok(())
}

/// Watched Lately's core, against stand-ins for each service, on this computer's Java.
pub fn test() -> Res {
    java("java").arg("-cp").arg(core()?).arg("app.tvio.watchedlately.core.Tests").go()
}

/// Stand-in Jellyfin and Kodi servers with made-up titles, for trying Watched Lately on an
/// emulator, which reaches this computer as 10.0.2.2. Runs until stopped.
pub fn stand() -> Res {
    let mut c = java("java");
    c.arg("-Djava.awt.headless=true").arg("-cp").arg(core()?).arg("app.tvio.watchedlately.core.Stand").go()
}

/// Watched Lately's core and its tests, compiled for this computer.
fn core() -> Res<PathBuf> {
    let source = root().join("plugins/watched-lately");
    let classes = root().join("target/watched-lately-test");
    if classes.exists() {
        std::fs::remove_dir_all(&classes).map_err(|e| format!("cannot clear {}: {e}", classes.display()))?;
    }
    let mut c = java("javac");
    c.args(["--release", "11", "-encoding", "UTF-8", "-proc:none", "-Xlint:all,-options", "-Werror", "-d"]);
    c.arg(&classes)
        .args(files(&source.join("java/app/tvio/watchedlately/core")))
        .args(files(&source.join("test")));
    c.read()?;
    Ok(classes)
}

/// The sample's titles, from the demo catalogue, so the tests and the plugin show the same.
fn catalogue(dir: &Path) -> Res {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("cannot clear {}: {e}", dir.display()))?;
    }
    // Posters are made at this size; Tvio fits them to its cards.
    const POSTER: (u32, u32) = (960, 540);
    let mut tsv = String::new();
    let ours = format!("{}/", SAMPLE.package);
    for row in demo::plugin_rows().into_iter().filter(|r| r.source.starts_with(&ours)) {
        let id = row.source.rsplit('/').next().unwrap_or_default();
        let style = if row.spotlight { "spotlight" } else { "" };
        tsv += &format!("row\t{id}\t{}\t{style}\n", row.title);
        for p in &row.items {
            let item = p.id.rsplit('/').next().unwrap_or_default();
            let progress = p.progress.map(|v| v.to_string()).unwrap_or_default();
            tsv += &format!("item\t{item}\t{}\t{}\t{progress}\t{}\n", p.title, p.detail, p.summary);
            let (w, h) = POSTER;
            let png = encode(&demo::poster(&p.title, w, h), w, h)?;
            write(&dir.join(format!("posters/{item}.png")), png)?;
        }
    }
    write(&dir.join("catalogue.tsv"), tsv)
}
