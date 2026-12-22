//! Forty made-up apps with banners, so that every launcher measured has the same library to
//! show and scroll through. They have no code of their own: opening one shows an empty
//! screen. Their names and pictures are invented, like the rest of Tvio's demo catalogue.

use crate::apk::test_key;
use crate::device::Device;
use crate::tools::{Res, Run, Sdk, files, java, read, root, write};
use crate::zip::Zip;
use std::path::{Path, PathBuf};
use std::process::Command;
use tvio_core::text::Fonts;
use tvio_testkit::demo;

pub const NAMES: [&str; 40] = [
    "Amber", "Birch", "Cedar", "Delta", "Ember", "Fjord", "Grove", "Harbor", "Iris", "Juniper", "Kelp",
    "Lagoon", "Maple", "Nectar", "Olive", "Pebble", "Quartz", "Raven", "Sable", "Thistle", "Umber", "Violet",
    "Willow", "Xenon", "Yarrow", "Zephyr", "Acorn", "Basalt", "Coral", "Dune", "Elm", "Fern", "Garnet",
    "Heron", "Indigo", "Jade", "Kestrel", "Larch", "Moss", "Nettle",
];

const PREFIX: &str = "bench.app.";

fn package(name: &str) -> String {
    format!("{PREFIX}{}", name.to_lowercase())
}

/// Puts any of the apps that are missing on the device.
pub fn install(d: &Device) -> Res {
    let listed = d.shell(&format!("pm list packages {PREFIX}"))?;
    let have: Vec<&str> = listed.lines().filter_map(|l| l.trim().strip_prefix("package:")).collect();
    let missing: Vec<PathBuf> = NAMES
        .iter()
        .filter(|n| !have.contains(&package(n).as_str()))
        .map(|n| folder().join(format!("{n}.apk")))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    build()?;
    println!("Installing {} made-up apps, so every launcher has the same ones to show", missing.len());
    if d.api()? >= 29 {
        // One install session for all of them, instead of one each.
        d.adb(&["install-multi-package", "-r"]).args(&missing).read().map(drop)
    } else {
        missing.iter().try_for_each(|apk| d.install(apk))
    }
}

fn folder() -> PathBuf {
    root().join("target/bench/apps")
}

/// Makes the apps, once; they never change.
fn build() -> Res {
    let out = folder();
    if NAMES.iter().all(|n| out.join(format!("{n}.apk")).exists()) {
        return Ok(());
    }
    let sdk = Sdk::find()?;
    let tools = sdk.build_tools()?;
    let jar = sdk.android_jar()?;
    let key = test_key()?;
    let mut fonts = Fonts::new();
    let work = root().join("target/bench/work");
    for n in NAMES {
        let png = encode(&demo::banner(&mut fonts, n), 320, 180)?;
        write(&work.join(n).join("res/drawable-xhdpi/banner.png"), png)?;
        write(&work.join(n).join("AndroidManifest.xml"), manifest(n))?;
    }
    println!("Making {} made-up apps in {}", NAMES.len(), out.display());
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // Each step starts a program, most of them Java, so several at once saves a lot of time.
    std::thread::scope(|s| {
        let jobs: Vec<_> = NAMES
            .chunks(NAMES.len().div_ceil(8))
            .map(|some| {
                let (work, out, tools, jar, key) = (&work, &out, &tools, &jar, &key);
                s.spawn(move || some.iter().try_for_each(|n| one(n, &work.join(n), out, tools, jar, key)))
            })
            .collect();
        jobs.into_iter().try_for_each(|j| j.join().map_err(|_| "a thread failed".to_string())?)
    })?;
    let _ = std::fs::remove_dir_all(work);
    Ok(())
}

fn one(name: &str, work: &Path, out: &Path, tools: &Path, jar: &Path, key: &Path) -> Res {
    let aapt = || Command::new(tools.join("aapt2"));
    let compiled = work.join("res.zip");
    aapt().args(["compile", "--dir"]).arg(work.join("res")).arg("-o").arg(&compiled).read()?;
    let linked = work.join("linked.apk");
    let mut link = aapt();
    link.args(["link", "-o"]).arg(&linked).arg("-I").arg(jar);
    link.arg("--manifest").arg(work.join("AndroidManifest.xml"));
    link.args(["--min-sdk-version", "21", "--target-sdk-version", "36"]).arg(&compiled).read()?;

    // Repacked the way Android wants it: nothing compressed, everything aligned.
    let unpacked = work.join("unpacked");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    java("jar").current_dir(&unpacked).arg("xf").arg(&linked).read()?;
    let mut zip = Zip::new();
    for f in files(&unpacked) {
        let at = f.strip_prefix(&unpacked).map_err(|e| e.to_string())?;
        zip.add(&at.to_string_lossy().replace('\\', "/"), &read(&f)?, 4);
    }
    let plain = work.join("unsigned.apk");
    write(&plain, zip.finish())?;

    let mut c = java("java");
    c.arg("-jar").arg(tools.join("lib/apksigner.jar")).arg("sign");
    c.arg("--ks").arg(key).args(["--ks-pass", "pass:android", "--v4-signing-enabled", "false"]);
    c.arg("--out").arg(out.join(format!("{name}.apk"))).arg(&plain).read().map(drop)
}

/// A television app: a banner, a name, and an entry in the list of apps. Android's own
/// Activity stands in for the app's screen, so there is no code to compile.
fn manifest(name: &str) -> String {
    format!(
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{}" android:versionCode="1" android:versionName="1">
    <uses-feature android:name="android.software.leanback" android:required="false" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="false" />
    <application android:label="{name}" android:icon="@drawable/banner" android:banner="@drawable/banner" android:hasCode="false">
        <activity android:name="android.app.Activity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
                <category android:name="android.intent.category.LEANBACK_LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
        package(name)
    )
}

pub fn encode(rgba: &[u8], w: u32, h: u32) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut writer = e.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}
