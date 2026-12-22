//! Builds the Android app by calling the SDK's tools directly. There is so little Java here
//! that a build system would be most of the project, and most of the waiting.

use crate::tools::{MIN_SDK, Res, Run, Sdk, TARGET_SDK, cargo, files, java, read, root, write};
use crate::zip::Zip;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub struct Abi {
    /// What Android calls it.
    pub name: &'static str,
    /// What Rust calls it.
    pub rust: &'static str,
    /// What the C compiler calls it.
    clang: &'static str,
}

pub const ABIS: [Abi; 4] = [
    // Most televisions run a 32-bit system, even on 64-bit chips. All of them have NEON.
    Abi { name: "armeabi-v7a", rust: "thumbv7neon-linux-androideabi", clang: "armv7a-linux-androideabi" },
    Abi { name: "arm64-v8a", rust: "aarch64-linux-android", clang: "aarch64-linux-android" },
    Abi { name: "x86", rust: "i686-linux-android", clang: "i686-linux-android" },
    Abi { name: "x86_64", rust: "x86_64-linux-android", clang: "x86_64-linux-android" },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flavour {
    /// Quick to build, can be driven from a computer, and sits beside a released copy.
    Dev,
    /// The same, compiled as carefully as a release, for measuring.
    Bench,
    Release,
}

impl Flavour {
    pub fn package(self) -> &'static str {
        if self == Flavour::Release { "app.tvio" } else { "app.tvio.dev" }
    }

    fn profile(self) -> &'static str {
        if self == Flavour::Dev { "device" } else { "release" }
    }

    fn name(self) -> &'static str {
        match self {
            Flavour::Dev => "tvio-dev",
            Flavour::Bench => "tvio-bench",
            Flavour::Release => concat!("tvio-", env!("CARGO_PKG_VERSION")),
        }
    }
}

/// Where a build for every kind of processor puts the files it makes along the way.
pub fn workshop(name: &str) -> PathBuf {
    root().join("target/apk").join(name)
}

/// Memory pages are 16 KB on newer devices, and a library laid out for less will not load.
const PAGE: usize = 16384;

/// Builds something for Android devices. Returns the folder each device's files end up in.
pub fn native(sdk: &Sdk, abis: &[&Abi], profile: &str, what: &[&str]) -> Res<Vec<PathBuf>> {
    let clang = sdk.ndk()?.join(if cfg!(windows) { "clang.exe" } else { "clang" });
    let mut c = cargo();
    c.args(["build", "--profile", profile]).args(what);
    // Panic messages name source files. Without this they would name the builder's folders.
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| {
        let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        Some(PathBuf::from(user).join(".cargo"))
    });
    let hide = |from: &Path, to: &str| format!("'--remap-path-prefix={}={to}'", from.display());
    for abi in abis {
        let t = abi.rust;
        let mut flags = vec![
            format!("'-Clink-arg=--target={}{MIN_SDK}'", abi.clang),
            format!("'-Clink-arg=-Wl,-z,max-page-size={PAGE}'"),
            hide(root(), "tvio"),
        ];
        flags.extend(home.as_deref().map(|h| hide(h, "cargo")));
        c.args(["--target", t]);
        c.arg("--config").arg(format!("target.{t}.linker='{}'", clang.display()));
        c.arg("--config").arg(format!("target.{t}.rustflags=[{}]", flags.join(",")));
    }
    c.go()?;
    Ok(abis.iter().map(|a| root().join("target").join(a.rust).join(profile)).collect())
}

/// Builds the app for some kinds of processor and returns where it is.
pub fn build(flavour: Flavour, abis: &[&Abi]) -> Res<PathBuf> {
    let sdk = Sdk::find()?;
    let mut what = vec!["-p", "tvio-android"];
    if flavour != Flavour::Release {
        what.extend(["--features", "devlink"]);
    }
    let folders = native(&sdk, abis, flavour.profile(), &what)?;
    // Builds for different televisions can go on side by side, so they share no files.
    let mut name = flavour.name().to_string();
    if abis.len() < ABIS.len() {
        abis.iter().for_each(|a| name += &format!("-{}", a.name));
    }
    let work = workshop(&name);
    let app = Shell {
        source: root().join("android"),
        package: flavour.package(),
        // A different name, so that nobody mistakes one for the other.
        label: (flavour != Flavour::Release).then_some("Tvio (dev)"),
        assets: None,
    };
    let mut zip = shell(&sdk, &app, &work)?;
    for (abi, folder) in abis.iter().zip(folders) {
        let library = read(&folder.join("libtvio.so"))?;
        if let Some(align) = smallest_alignment(&library).filter(|a| *a < PAGE as u64) {
            return Err(format!("the {} library is aligned to {align} bytes, not {PAGE}", abi.name));
        }
        zip.add(&format!("lib/{}/libtvio.so", abi.name), &library, PAGE);
    }
    let plain = work.join("unsigned.apk");
    write(&plain, zip.finish())?;
    let done = root().join("out").join(format!("{name}.apk"));
    sign(&sdk, flavour, &plain, &done)?;
    let zipalign = sdk.build_tools()?.join("zipalign");
    Command::new(zipalign).args(["-c", "-P", "16", "4"]).arg(&done).read()?;
    Ok(done)
}

/// The part of an app that is not native code: a folder with `AndroidManifest.xml`, `res`
/// and `java` in it.
pub struct Shell<'a> {
    pub source: PathBuf,
    pub package: &'a str,
    /// Another name on the home screen than the manifest gives.
    pub label: Option<&'a str>,
    /// Files to pack as they are, for the app to open with its `AssetManager`.
    pub assets: Option<PathBuf>,
}

/// Everything in an app that is not native code: the manifest, resources, assets and Java.
pub fn shell(sdk: &Sdk, app: &Shell, work: &Path) -> Res<Zip> {
    let source = &app.source;
    let tools = sdk.build_tools()?;
    let jar = sdk.android_jar()?;
    // Left-overs from files that no longer exist would be packed as well.
    if work.exists() {
        std::fs::remove_dir_all(work).map_err(|e| format!("cannot clear {}: {e}", work.display()))?;
    }
    for d in ["linked", "classes", "dex"] {
        std::fs::create_dir_all(work.join(d)).map_err(|e| e.to_string())?;
    }

    let aapt = || Command::new(tools.join("aapt2"));
    let resources = work.join("resources.zip");
    aapt().args(["compile", "--dir"]).arg(source.join("res")).arg("-o").arg(&resources).read()?;
    let mut link = aapt();
    let archive = work.join("linked.zip");
    link.args(["link", "-o"]).arg(&archive);
    link.arg("-I").arg(&jar).arg("--manifest").arg(source.join("AndroidManifest.xml"));
    link.arg("--java").arg(work.join("java"));
    let version = env!("CARGO_PKG_VERSION");
    let numbers: Vec<u32> = version.split('.').filter_map(|n| n.parse().ok()).collect();
    let code = numbers.iter().fold(0, |all, n| all * 100 + n);
    let options = [
        ("--min-sdk-version", MIN_SDK.to_string()),
        ("--target-sdk-version", TARGET_SDK.to_string()),
        ("--version-code", code.to_string()),
        ("--version-name", version.to_string()),
        ("--rename-manifest-package", app.package.to_string()),
    ];
    link.args(options.iter().flat_map(|(k, v)| [*k, v]));
    if let Some(assets) = &app.assets {
        link.arg("-A").arg(assets);
    }
    if let Some(label) = app.label {
        let values = work.join("overlay/values/strings.xml");
        write(&values, format!("<resources><string name=\"app_name\">{label}</string></resources>"))?;
        let overlay = work.join("overlay.zip");
        aapt().args(["compile", "--dir"]).arg(work.join("overlay")).arg("-o").arg(&overlay).read()?;
        link.arg("-R").arg(overlay);
    }
    link.arg(&resources).read()?;
    // aapt2 can write a folder instead, except on Windows, where it trips over subfolders.
    java("jar").current_dir(work.join("linked")).arg("xf").arg(&archive).read()?;

    let classes = work.join("classes");
    let mut c = java("javac");
    c.args(["--release", "11", "-encoding", "UTF-8", "-proc:none", "-g:source,lines"]);
    c.args(["-Xlint:all,-deprecation,-classfile,-options", "-Werror", "-cp"]).arg(&jar);
    c.arg("-d").arg(&classes).args(files(&source.join("java"))).args(files(&work.join("java")));
    c.read()?;
    let mut d8 = java("java");
    d8.arg("-cp").arg(tools.join("lib/d8.jar")).args(["com.android.tools.r8.D8", "--release"]);
    d8.args(["--min-api", &MIN_SDK.to_string(), "--lib"]).arg(&jar);
    d8.arg("--output").arg(work.join("dex")).args(files(&classes)).read()?;

    let mut zip = Zip::new();
    for dir in ["linked", "dex"].map(|d| work.join(d)) {
        for f in files(&dir) {
            let name = f.strip_prefix(&dir).map_err(|e| e.to_string())?;
            zip.add(&name.to_string_lossy().replace('\\', "/"), &read(&f)?, 4);
        }
    }
    Ok(zip)
}

/// Signs a release with the key named in the environment. Anything else gets a key that
/// is made up on the spot, good only for trying things out.
pub fn sign(sdk: &Sdk, flavour: Flavour, from: &Path, to: &Path) -> Res {
    std::fs::create_dir_all(root().join("out")).map_err(|e| e.to_string())?;
    let mut c = java("java");
    c.arg("-jar").arg(sdk.build_tools()?.join("lib/apksigner.jar")).arg("sign");
    match std::env::var_os("TVIO_KEYSTORE").filter(|_| flavour == Flavour::Release) {
        Some(keystore) => {
            c.arg("--ks").arg(keystore).args(["--ks-pass", "env:TVIO_KEYSTORE_PASSWORD"]);
            // CI passes an empty value when the secret is not set.
            if let Some(alias) = std::env::var("TVIO_KEY_ALIAS").ok().filter(|a| !a.is_empty()) {
                c.args(["--ks-key-alias", &alias]);
            }
        }
        None => {
            if flavour == Flavour::Release {
                println!("Signed with this computer's test key: fine for your own TV, not for sharing.");
                println!("To sign a real release, set TVIO_KEYSTORE and TVIO_KEYSTORE_PASSWORD.");
            }
            c.arg("--ks").arg(test_key()?).args(["--ks-pass", "pass:android"]);
        }
    }
    c.arg("--out").arg(to).arg(from).read().map(drop)
}

/// Kept in the project folder and out of git. Losing it only means uninstalling the
/// development build before installing the next one.
pub fn test_key() -> Res<PathBuf> {
    let path = root().join("debug.keystore");
    if !path.exists() {
        let mut c = java("keytool");
        c.args(["-genkeypair", "-alias", "tvio", "-keyalg", "RSA", "-keysize", "2048"]);
        c.args(["-validity", "10000", "-dname", "CN=Tvio development build"]);
        c.args(["-storepass", "android", "-keypass", "android", "-keystore"]).arg(&path);
        c.read()?;
    }
    Ok(path)
}

/// The smallest alignment of any part of a library that gets mapped into memory.
fn smallest_alignment(elf: &[u8]) -> Option<u64> {
    let wide = *elf.get(4)? == 2;
    let number = |at: usize, len: usize| -> Option<u64> {
        let bytes = elf.get(at..at + len)?;
        Some(bytes.iter().rev().fold(0, |n, b| n << 8 | *b as u64))
    };
    let word = if wide { 8 } else { 4 };
    let table = number(if wide { 32 } else { 28 }, word)? as usize;
    let size = number(if wide { 54 } else { 42 }, 2)? as usize;
    let count = number(if wide { 56 } else { 44 }, 2)? as usize;
    const LOAD: u64 = 1;
    (0..count)
        .map(|i| table + i * size)
        .filter(|at| number(*at, 4) == Some(LOAD))
        .filter_map(|at| number(at + if wide { 48 } else { 28 }, word))
        .min()
}
