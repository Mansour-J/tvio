//! Builds the sample plugin in `plugins/sample`: an app that offers Tvio two rows of the
//! demo catalogue's made-up titles, with generated posters. See docs/PLUGINS.md.

use crate::apk::{self, Flavour, Shell};
use crate::catalogue::encode;
use crate::device::Device;
use crate::tools::{Res, Run, Sdk, root, write};
use std::path::PathBuf;
use std::process::Command;
use tvio_testkit::demo;

pub const PACKAGE: &str = demo::PLUGIN;

/// Posters are made at this size; Tvio fits them to its cards.
const POSTER: (u32, u32) = (960, 540);

/// Builds the plugin and returns where it is.
pub fn build() -> Res<PathBuf> {
    let sdk = Sdk::find()?;
    let assets = root().join("target/apk/sample-plugin-assets");
    catalogue(&assets)?;
    let app =
        Shell { source: root().join("plugins/sample"), package: PACKAGE, label: None, assets: Some(assets) };
    let work = apk::workshop("sample-plugin");
    let zip = apk::shell(&sdk, &app, &work)?;
    let plain = work.join("unsigned.apk");
    write(&plain, zip.finish())?;
    let done = root().join("out/tvio-sample-plugin.apk");
    apk::sign(&sdk, Flavour::Dev, &plain, &done)?;
    let zipalign = sdk.build_tools()?.join("zipalign");
    Command::new(zipalign).args(["-c", "-P", "16", "4"]).arg(&done).read()?;
    Ok(done)
}

/// Builds the plugin and puts it on a device. Tvio shows nothing from it until it is
/// switched on in Settings, Plugins.
pub fn install(d: &Device) -> Res {
    let apk = build()?;
    d.install(&apk)?;
    println!("Installed. In Tvio: Settings, Plugins, then switch on {:?}.", demo::plugins()[0].label);
    Ok(())
}

/// The plugin's titles, from the demo catalogue, so the tests and the plugin show the same.
fn catalogue(dir: &std::path::Path) -> Res {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("cannot clear {}: {e}", dir.display()))?;
    }
    let mut tsv = String::new();
    for row in demo::plugin_rows() {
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
