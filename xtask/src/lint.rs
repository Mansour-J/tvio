//! Android's own checker for the Java, the manifest and the resources. Above all it catches
//! calls that older versions of Android do not have, which would only fail on somebody
//! else's television.

use crate::apk::workshop;
use crate::tools::{MIN_SDK, Res, Run, Sdk, TARGET_SDK, files, read, root, write};
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

/// What we do on purpose, or cannot change.
const FINE: &[&str] = &[
    // "Older devices" is the point: these are the calls that work there.
    "ObsoleteSdkInt",
    "OldTargetApi",
    // Televisions have two sizes of banner: one for 1080p and one for 4K menus.
    "IconMissingDensityFolder",
];

/// Tvio itself, and the plugins that have code of their own to check.
pub fn run() -> Res {
    module("tvio", &root().join("android"), "tvio-dev", "build the app first: cargo xtask apk")?;
    let watched = root().join("plugins/watched-lately");
    module(
        "watched-lately",
        &watched,
        "watched-lately-plugin",
        "build the plugin first: cargo xtask plugin watched-lately",
    )
}

/// One app: its folder, the build workshop holding its resource numbers, and what to do if
/// there is no build yet.
fn module(name: &str, source: &Path, built: &str, first: &str) -> Res {
    let sdk = Sdk::find()?;
    let lint = sdk.lint()?;
    let work = root().join("target/lint").join(name);
    let manifest = String::from_utf8_lossy(&read(&source.join("AndroidManifest.xml"))?).into_owned();
    // The build passes these on the command line, so the file itself does not have them.
    let version = "<manifest android:versionCode=\"1\" android:versionName=\"1\"";
    let android = format!(
        "<uses-sdk android:minSdkVersion=\"{MIN_SDK}\" android:targetSdkVersion=\"{TARGET_SDK}\" />\n    <application"
    );
    let manifest = manifest.replacen("<manifest", version, 1).replacen("<application", &android, 1);
    write(&work.join("AndroidManifest.xml"), manifest)?;

    let mut project =
        format!("<project>\n<sdk dir=\"{}\"/>\n<root dir=\"{}\"/>\n", at(&sdk.home), at(root()));
    // A file that is not listed is not checked, and nothing says so.
    let mut list = |line: std::fmt::Arguments| project.write_fmt(line).map_err(|e| e.to_string());
    list(format_args!(
        "<module name=\"{name}\" android=\"true\" library=\"false\" compile-sdk-version=\"android-{TARGET_SDK}\" desugar=\"default\">\n"
    ))?;
    list(format_args!("<manifest file=\"{}\"/>\n", at(&work.join("AndroidManifest.xml"))))?;
    for f in files(&source.join("res")) {
        list(format_args!("<resource file=\"{}\"/>\n", at(&f)))?;
    }
    // The numbers that stand for resources come from the last build.
    let made = workshop(built).join("java");
    let java: Vec<_> = files(&source.join("java")).into_iter().chain(files(&made)).collect();
    if java.iter().all(|f| f.file_name().is_none_or(|n| n != "R.java")) {
        return Err(first.into());
    }
    for f in java {
        list(format_args!("<src file=\"{}\"/>\n", at(&f)))?;
    }
    list(format_args!("<classpath jar=\"{}\"/>\n</module>\n</project>\n", at(&sdk.android_jar()?)))?;
    let description = work.join("project.xml");
    write(&description, project)?;

    let report = work.join("report.txt");
    let mut c = Command::new(lint);
    c.arg("--project").arg(&description).arg("--text").arg(&report);
    c.args(["--exitcode", "--offline", "--quiet", "-Werror", "--disable", &FINE.join(",")]);
    c.read().map(drop).map_err(|e| {
        let found = read(&report).map(|r| String::from_utf8_lossy(&r).into_owned());
        found.unwrap_or(e)
    })
}

/// Paths as lint likes them, on every system.
fn at(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}
