//! Every developer command, run for real against made-up tools and a made-up television, in
//! a copy of the project that is thrown away. No SDK, no device and no network is needed.

#[path = "fake/tv.rs"]
mod tv;

use std::collections::BTreeMap;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use tv::{Page, Tv};
use tvio_core::Phase;
use tvio_core::config::Config;
use tvio_testkit::link::{FrameStats, Hello, Request, json, pack_picture, serve};
use tvio_testkit::{Driver, Headless};

const TOOLS: [&str; 12] = [
    "adb",
    "cargo",
    "jar",
    "jarsigner",
    "javac",
    "java",
    "keytool",
    "curl",
    "rustc",
    "rustup",
    "python",
    "ffmpeg",
];

fn project() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for f in std::fs::read_dir(from).unwrap() {
            let f = f.unwrap();
            copy(&f.path(), &to.join(f.file_name()));
        }
    } else {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, std::fs::read(from).unwrap()).unwrap();
    }
}

/// A copy of the project with its own tools and its own television.
struct Bench {
    dir: PathBuf,
    env: BTreeMap<&'static str, String>,
}

struct Ran {
    ok: bool,
    said: String,
}

impl Bench {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bench-{}-{n}", std::process::id()));
        let b = Self { env: BTreeMap::new(), dir };
        for d in ["android", "plugins", "docs", "devices", "bench", "site", "scenarios/lock.tvio"] {
            copy(&project().join(d), &b.root().join(d));
        }
        for t in TOOLS {
            b.tool(&b.dir.join("bin"), t);
        }
        for t in ["aapt2", "zipalign"] {
            b.tool(&b.sdk().join("build-tools/36.0.0"), t);
            std::fs::create_dir_all(b.sdk().join("build-tools/34.0.0")).unwrap();
        }
        b.file("sdk/platforms/android-36/android.jar", "jar");
        b.tool(&b.sdk().join("ndk/27.2.1/toolchains/llvm/prebuilt/host/bin"), "clang");
        b.tool(&b.sdk().join("emulator"), "emulator");
        let lint = b.sdk().join("cmdline-tools/latest/bin");
        if cfg!(windows) {
            b.tool(&lint, "lint-fake");
            b.file("sdk/cmdline-tools/latest/bin/lint.bat", "@\"%~dp0lint-fake.exe\" %*\r\n");
        } else {
            b.tool(&lint, "lint");
        }
        b.file("sdk/system-images/android-34/google-tv/x86/kernel-ranchu", "");
        b.file("sdk/system-images/android-21/android-tv/x86/kernel-qemu", "");
        std::fs::create_dir_all(b.fake()).unwrap();
        Tv::default().save(&b.fake());
        b
    }

    fn root(&self) -> PathBuf {
        self.dir.join("project")
    }

    fn sdk(&self) -> PathBuf {
        self.dir.join("sdk")
    }

    fn fake(&self) -> PathBuf {
        self.dir.join("fake")
    }

    fn tool(&self, folder: &Path, name: &str) {
        std::fs::create_dir_all(folder).unwrap();
        let to = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let fake = env!("CARGO_BIN_EXE_fake-tool");
        // One file with many names, where the disk can do that.
        if std::fs::hard_link(fake, &to).is_err() {
            std::fs::copy(fake, &to).unwrap();
        }
    }

    fn file(&self, name: &str, text: &str) {
        let path = self.dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.root().join(name)).unwrap_or_default().replace("\r\n", "\n")
    }

    fn change(&self, f: impl FnOnce(&mut Tv)) {
        let mut tv = self.tv();
        f(&mut tv);
        tv.save(&self.fake());
    }

    fn tv(&self) -> Tv {
        Tv::load(&self.fake())
    }

    /// From now on, any call with `part` in it says `text` and ends with `code`.
    /// `times` limits how often; 0 is always.
    fn rule(&self, part: &str, code: i32, times: u32, text: &str) {
        self.later(part, code, times, 0, text);
    }

    /// The same, once `after` such calls have gone by as usual.
    fn later(&self, part: &str, code: i32, times: u32, after: u32, text: &str) {
        let mut f =
            std::fs::OpenOptions::new().create(true).append(true).open(self.fake().join("rules")).unwrap();
        writeln!(f, "{part}|{code}|{times}+{after}|{}", text.replace('\n', "\\n")).unwrap();
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.fake().join("calls")).unwrap_or_default()
    }

    fn run(&self, line: &str) -> Ran {
        self.with(&line.split_whitespace().collect::<Vec<_>>())
    }

    fn with(&self, args: &[&str]) -> Ran {
        let bin = self.dir.join("bin");
        let path = std::env::join_paths(
            [bin.clone()].into_iter().chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        );
        let mut c = Command::new(env!("CARGO_BIN_EXE_xtask"));
        c.args(args).env("PATH", path.unwrap());
        for v in [
            "JAVA_HOME",
            "ANDROID_SDK_ROOT",
            "ANDROID_SERIAL",
            "TVIO_KEYSTORE",
            "TVIO_KEY_ALIAS",
            "TVIO_BUNDLETOOL",
        ] {
            c.env_remove(v);
        }
        c.env("TVIO_ROOT", self.root()).env("TVIO_FAKE", self.fake()).env("ANDROID_HOME", self.sdk());
        c.env("CARGO", bin.join("cargo"));
        // These start hundreds of processes; when coverage is measured they share files.
        if let Ok(profile) = std::env::var("LLVM_PROFILE_FILE") {
            c.env("LLVM_PROFILE_FILE", profile.replace("%p", "commands"));
        }
        c.envs(&self.env);
        let out = c.output().unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        Ran { ok: out.status.success(), said: said.replace("\r\n", "\n") }
    }

    /// Runs something that must work, and returns what it said.
    #[track_caller]
    fn good(&self, line: &str) -> String {
        let r = self.run(line);
        assert!(r.ok, "`{line}` failed:\n{}\ncalls:\n{}", r.said, self.calls());
        r.said
    }

    /// Runs something that must fail with a message that has `why` in it.
    #[track_caller]
    fn bad(&self, line: &str, why: &str) {
        let r = self.run(line);
        assert!(!r.ok, "`{line}` worked:\n{}", r.said);
        assert!(r.said.contains(why), "`{line}` should say {why:?}, but said:\n{}", r.said);
    }

    #[track_caller]
    fn called(&self, part: &str) {
        assert!(self.calls().contains(part), "nothing called {part:?}:\n{}", self.calls());
    }

    /// Has a development build answer on the television, drawn by the reference renderer.
    fn answering(&self, on_screen: bool, wrong: bool) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        self.change(|tv| tv.port = listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut d = Headless::new(640, 360);
                let mut left = Instant::now();
                let _ = serve(stream.unwrap(), |r| {
                    match r {
                        Request::Hello => {
                            return json(&Hello {
                                version: "Tvio 9.9".into(),
                                device: "Made-up box".into(),
                                gpu: "Made-up chip".into(),
                                width: 640,
                                height: 360,
                                hz: 60.0,
                                on_screen,
                            });
                        }
                        Request::Press { key, hold } => d.press(key, hold)?,
                        Request::Key(key, phase) => {
                            d.launcher.key(d.now, key, phase);
                            if phase == Phase::Up {
                                d.settle();
                            }
                        }
                        Request::View => return json(&d.view()?),
                        Request::Asked => return json(&d.launched()?),
                        Request::Snap => {
                            let mut p = d.picture()?;
                            if wrong {
                                p.rgba.iter_mut().for_each(|v| *v = !*v);
                            }
                            return Ok(pack_picture(p.w, p.h, &p.rgba));
                        }
                        Request::Demo(_) => d = Headless::new(640, 360),
                        Request::ResetStats => left = Instant::now(),
                        Request::Stats => {
                            let frames = d.idle(left.elapsed().as_secs_f64());
                            return json(&FrameStats { frames, missed: 1, typical_ms: 1.25, worst_ms: 2.5 });
                        }
                        Request::SetConfig(text) => {
                            d = Headless::with(640, 360, Config::parse(&text).map_err(|e| e.to_string())?);
                        }
                        Request::Config => {}
                    }
                    Ok(Vec::new())
                });
            }
        });
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        // Something may still be running from it; what is left goes with `target`.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn help_and_mistakes() {
    let b = Bench::new();
    assert!(b.good("").contains("On a television"));
    assert!(b.good("--help").contains("cargo xtask <command>"));
    b.bad("dance", "there is no command \"dance\"");
    b.bad("apk now", "did not expect \"now\"");
    b.bad("emu", "missing the Android API level");
    b.bad("emu fourteen", "the API level is a number");
    b.bad("tv", "missing what to do");
    b.bad("tv -s", "-s needs a value");
    b.bad("tv dance", "there is no command \"dance\"");
    b.bad("tv compare --rounds many", "--rounds is a number");
    b.bad("tv home sideways", "set or restore, not \"sideways\"");
    b.bad("plugin nonsense", "no plugin called \"nonsense\"; there are sample and watched-lately");
}

#[test]
fn commands_that_hand_over_to_cargo() {
    let b = Bench::new();
    b.good("sim --size 640x360");
    b.called("cargo run --release -p tvio-desktop -- --size 640x360");
    b.good("probe 64x64");
    b.called("-p tvio-probe -- 64x64");
    b.good("accept");
    b.called("cargo test -p tvio-testkit --test scenarios");
    b.rule("cargo run", 1, 0, "no");
    b.bad("sim", "cargo failed");
}

#[test]
fn doctor_says_what_is_missing() {
    let mut b = Bench::new();
    b.bad(
        "doctor",
        "rustup target add thumbv7neon-linux-androideabi aarch64-linux-android i686-linux-android",
    );
    b.rule(
        "rustup",
        0,
        0,
        "thumbv7neon-linux-androideabi\naarch64-linux-android\ni686-linux-android\nx86_64-linux-android",
    );
    let said = b.good("doctor");
    assert!(said.contains("all four processors") && said.contains("1.0.41") && !said.contains("MISSING"));
    std::fs::remove_dir_all(b.sdk().join("ndk")).unwrap();
    b.rule("javac", 1, 0, "no");
    b.bad("doctor", "sdkmanager \"ndk;");
    b.bad("doctor", "2 missing");
    for v in ["ANDROID_HOME", "LOCALAPPDATA", "HOME"] {
        b.env.insert(v, b.dir.join("nowhere").display().to_string());
    }
    b.bad("doctor", "no Android SDK found");
    // Without an SDK, the rest is still checked.
    assert!(b.good("check").contains("The rest was skipped"));
}

#[test]
fn check_goes_through_everything() {
    let b = Bench::new();
    assert!(b.good("check").contains("All good."));
    for part in
        ["cargo fmt", "cargo clippy --workspace", "cargo test --workspace", "core.Tests", "lint --project"]
    {
        b.called(part);
    }
    b.rule("cargo clippy", 1, 0, "");
    b.bad("check", "cargo failed");
}

#[test]
fn coverage_has_a_floor() {
    let b = Bench::new();
    b.good("coverage");
    b.called("cargo llvm-cov --workspace --fail-under-lines 95 -- --skip");
    b.rule("--fail-under-lines", 1, 0, "");
    b.bad("coverage", "cargo failed");
    b.rule("llvm-cov --version", 1, 0, "no such command");
    b.bad("coverage", "cargo install cargo-llvm-cov");
}

#[test]
fn pages_are_remade_and_checked() {
    let b = Bench::new();
    for (command, page) in [
        ("matrix", "docs/DEVICES.md"),
        ("benchmark", "docs/BENCHMARK.md"),
        ("backlog", "docs/backlog.html"),
        ("site", "site/index.html"),
    ] {
        let check = format!("{command} --check");
        b.good(&check);
        let right = b.text(page);
        let stale = right.replace("Tvio", "Tvoi");
        b.file(&format!("project/{page}"), &stale);
        b.bad(&check, "out of date");
        b.good(command);
        if command != "site" {
            assert!(b.text(page) == right, "{page} was not made the same again");
        }
        b.good(&check);
    }
    // The site must not link to what is not there.
    std::fs::remove_file(b.root().join("site/style.css")).unwrap();
    b.bad("site --check", "index.html: /style.css");
}

#[test]
fn pages_refuse_what_they_cannot_read() {
    let b = Bench::new();
    b.file("project/devices/odd.toml", "name = 3");
    b.bad("matrix", "odd.toml");
    b.file("project/bench/results/odd.toml", "name = 3");
    b.bad("benchmark", "odd.toml");
    b.file("project/bench/launchers.toml", "nothing = 1");
    b.bad("benchmark", "launchers.toml");
    b.file("project/docs/BACKLOG.md", "no sections");
    b.bad("backlog", "has no ## sections");
    b.file("project/site/index.html", "<p>");
    b.bad("site", "site/index.html has no <header");
    std::fs::remove_file(b.root().join("site/index.html")).unwrap();
    b.bad("site", "cannot read");
}

#[test]
fn apps_are_built_and_signed() {
    let mut b = Bench::new();
    assert!(b.good("apk").contains("for every kind of processor"));
    assert_eq!(b.text("out/tvio-dev.apk"), "signed");
    b.called("--features devlink");
    b.called("pass:android");
    // Made once, then kept.
    b.good("apk");
    assert_eq!(b.calls().matches("keytool").count(), 1);

    assert!(b.good("apk --release").contains("this computer's test key"));
    b.env.insert("TVIO_KEYSTORE", "real.keystore".into());
    b.env.insert("TVIO_KEY_ALIAS", "me".into());
    b.good("apk --release");
    b.called("--ks real.keystore --ks-pass env:TVIO_KEYSTORE_PASSWORD --ks-key-alias me");

    b.env.insert("FAKE_ALIGN", "4096".into());
    b.bad("apk", "aligned to 4096 bytes, not 16384");
    b.env.remove("FAKE_ALIGN");
    b.rule("javac --release", 1, 0, "Tvio.java:1: error");
    b.bad("apk", "Tvio.java:1: error");
}

#[test]
fn a_bundle_is_built_for_google_play() {
    let mut b = Bench::new();
    b.bad("bundle", "set TVIO_BUNDLETOOL");
    b.env.insert("TVIO_BUNDLETOOL", "bundletool.jar".into());
    assert!(b.good("bundle").contains("Google Play will not take it"));
    b.called("--proto-format");
    b.called("BundleToolMain build-bundle --modules=");
    let made = b.text("target/apk/tvio-play/AndroidManifest.xml");
    assert!(made.contains(r#""android.software.leanback" android:required="true""#));

    b.env.insert("TVIO_KEYSTORE", "real.keystore".into());
    b.bad("bundle", "TVIO_KEY_ALIAS");
    b.env.insert("TVIO_KEY_ALIAS", "me".into());
    b.good("bundle");
    b.called("jarsigner -keystore real.keystore -storepass:env TVIO_KEYSTORE_PASSWORD -signedjar");

    let manifest = b.text("android/AndroidManifest.xml").replace("leanback", "lean");
    b.file("project/android/AndroidManifest.xml", &manifest);
    b.bad("bundle", "leanback");
}

#[test]
fn plugins_are_built_tested_and_installed() {
    let b = Bench::new();
    b.good("plugin");
    assert_eq!(b.text("out/tvio-sample-plugin.apk"), "signed");
    assert_eq!(b.text("out/tvio-watched-lately.apk"), "signed");
    assert!(b.text("target/apk/sample-plugin-assets/catalogue.tsv").starts_with("row\t"));
    b.good("plugin test");
    // Again, over what the last one left.
    b.good("plugin test");
    b.good("plugin stand");
    b.called("core.Stand");
    assert!(b.good("tv plugin sample").contains("switch on \"Sample library\""));
    b.called("install -r");
}

#[test]
fn lint_passes_on_what_it_finds() {
    let b = Bench::new();
    b.bad("lint", "build the app first");
    b.good("apk");
    b.bad("lint", "build the plugin first");
    b.good("plugin watched-lately");
    assert!(b.good("lint").contains("Nothing to complain about."));
    assert!(b.text("target/lint/tvio/project.xml").contains("R.java"));
    b.rule("--project", 1, 0, "lint found something");
    b.bad("lint", "lint found something");
    b.file("project/target/lint/tvio/report.txt", "NewApi: too new");
    b.bad("lint", "NewApi: too new");
}

#[test]
fn pictures_are_drawn_and_handed_to_python() {
    let b = Bench::new();
    assert!(b.good("pictures").contains("drew watched-lately"));
    assert!(b.root().join("target/pictures/options.png").exists());
    b.called("pictures.py");
    b.rule("python", 1, 0, "no module named PIL");
    b.bad("pictures", "pip install pillow");
}

#[test]
fn the_film_is_played_and_handed_to_python() {
    let b = Bench::new();
    assert!(b.good("film --draft").contains("filmed options"));
    // Six pictures a second, 320 by 180, for as long as the captions say.
    let film = std::fs::metadata(b.root().join("target/film/linen.mkv")).unwrap().len();
    assert_eq!(film % (320 * 180 * 4), 0, "whole pictures");
    b.called(&format!("linen|{}|Linen", film / (320 * 180 * 4)));
    b.called("film.py");
    b.rule("python", 1, 1, "no module named PIL");
    b.bad("film --draft", "pip install pillow");
    b.rule("sintel-tall.jpg", 1, 1, "bad picture");
    b.bad("film --draft", "sintel-tall.jpg");
    b.rule("halo.mkv", 1, 0, "disk full");
    b.bad("film --draft", "ffmpeg");
}

#[test]
fn choosing_a_device() {
    let mut b = Bench::new();
    assert!(b.good("devices").contains("Test Box"));
    b.good("tv connect 10.0.0.9");
    b.called("adb connect 10.0.0.9:5555");
    b.good("tv connect 10.0.0.9:37000");
    b.called("adb connect 10.0.0.9:37000");
    b.good("tv log");
    b.called("logcat -v time -s tvio:V");

    b.bad("tv -s other log", "other is not connected");
    b.change(|tv| tv.devices = "a device model:A\nemulator-5628 offline\nc unauthorized\n".into());
    assert!(b.good("devices").contains("allow this computer"));
    b.bad("tv log", "choose one with -s");
    b.bad("tv -s 34 log", "emulator-5628 is offline");
    b.bad("tv -s c log", "look at the television");
    b.env.insert("ANDROID_SERIAL", "a".into());
    b.good("tv log");
    b.env.clear();
    b.change(|tv| tv.devices.clear());
    assert!(b.good("devices").contains("Nothing is connected"));
    b.bad("tv log", "nothing is connected");
}

#[test]
fn emulators_start_and_stop() {
    let b = Bench::new();
    b.bad("emu 30", "no television image for Android API 30");
    b.bad("emu 21", "too old for today's emulator");
    b.change(|tv| tv.devices = "emulator-5628 device\n".into());
    assert!(b.good("emu 34").contains("Ready after"));
    assert!(b.text("target/avd/tvio-34.avd/config.ini").contains("image.sysdir.1=system-images/android-34/"));
    b.called("-no-window");
    b.good("emu 34 --window");
    assert!(b.good("emu stop").contains("Stopped emulator-5628"));
    b.called("emu kill");
    b.rule("avd name", 0, 0, "somebody-elses");
    assert!(b.good("emu stop").contains("None of Tvio's emulators"));
    b.rule("emulator -avd", 1, 0, "no");
    b.change(|tv| tv.devices.clear());
    b.bad("emu 34", "the emulator stopped");
}

#[test]
fn an_emulator_that_never_gets_ready() {
    let b = Bench::new();
    b.change(|tv| tv.devices.clear());
    b.bad("emu 34", "emulator");
}

#[test]
fn running_on_a_television() {
    let b = Bench::new();
    assert!(b.good("tv run").contains("Opened in 321 ms"));
    assert!(b.root().join("out/tvio-dev-x86_64.apk").exists());
    b.change(|tv| tv.awake = false);
    b.bad("tv run", "the television is asleep");
    b.good("tv run --wake --release");
    assert!(b.tv().awake);
    b.rule("LEANBACK_LAUNCHER -n", 0, 1, "Error: nothing");
    b.bad("tv run", "Tvio did not open");
    b.rule("install -r", 1, 1, "INSTALL_FAILED_UPDATE_INCOMPATIBLE");
    b.bad("tv run", "signed with another key");
    b.rule("install -r", 1, 1, "no room");
    b.bad("tv run", "no room");
    b.change(|tv| drop(tv.props.insert("ro.product.cpu.abilist".into(), "mips".into())));
    b.bad("tv run", "no build for this kind of processor: mips");
}

#[test]
fn scenarios_on_a_television() {
    let b = Bench::new();
    b.bad("tv test nothing", "no scenario called nothing");
    b.answering(true, false);
    let said = b.good("tv test lock");
    assert!(said.contains("Made-up chip at 640x360, 60 Hz") && said.contains("ok      lock"), "{said}");
    let shot = b.dir.join("shot.png");
    assert!(b.with(&["tv", "shot", shot.to_str().unwrap()]).ok && shot.exists());
    b.file("settings.json", &Config::default().save());
    let settings = b.dir.join("settings.json").display().to_string();
    assert!(b.with(&["tv", "config", &settings]).ok);
    b.file("settings.json", "not settings");
    assert!(!b.with(&["tv", "config", &settings]).ok);
}

#[test]
fn wrong_pictures_are_kept() {
    let b = Bench::new();
    b.answering(true, true);
    b.bad("tv test lock", "WRONG   lock");
    assert!(std::fs::read_dir(b.root().join("out/failed/tv_5555")).unwrap().count() >= 3);
}

#[test]
fn a_scenario_that_cannot_be_played() {
    let b = Bench::new();
    b.file("project/scenarios/lost.tvio", "expect screen nowhere\nsnap never\n");
    b.answering(true, false);
    let r = b.run("tv test lost");
    assert!(!r.ok, "{}", r.said);
}

#[test]
fn a_television_that_does_not_answer() {
    let b = Bench::new();
    b.answering(false, false);
    b.bad("tv shot x.png", "something else is on the screen");
    // Nobody listens on port 1.
    b.change(|tv| tv.port = 1);
    b.bad("tv shot x.png", "");
}

#[test]
fn measuring_and_reporting() {
    let b = Bench::new();
    let ours = "app.tvio.dev/app.tvio.HomeKeyService";
    b.answering(true, false);
    b.change(|tv| {
        tv.installed.insert("app.tvio.dev".into(), "1".into());
        tv.services = format!("reader/.Reader:{ours}");
    });
    let said = b.good("tv bench");
    for part in ["along a row", "opening a menu", "321 ms typical", "30 MB", "Switched back on"] {
        assert!(said.contains(part), "no {part:?} in:\n{said}");
    }
    assert_eq!(b.tv().services, format!("reader/.Reader:{ours}"));

    b.bad("tv report", "name the device");
    b.bad("tv report Big_Box", "lower-case letters");
    // A real device's page needs a source, which only a person can give.
    b.bad("tv report test-box", "without a source");
    let report = b.text("devices/results/test-box.toml");
    assert!(report.contains("hardware = true") && report.contains("model = \"Maker Box\""), "{report}");
    assert!(b.text("devices/test-box.toml").contains("memory = \"2.0 GB\""));
    let facts =
        b.text("devices/test-box.toml").replace("sources = []", "sources = [\"https://example.com\"]");
    b.file("project/devices/test-box.toml", &facts);
    b.good("matrix");
    let page = b.text("docs/DEVICES.md");
    assert!(page.contains("Report of ") && page.contains("Verified on hardware: [test-box](#test-box)"));

    // An emulator needs no name; this one has been described already.
    b.change(|tv| tv.devices = "emulator-5628 device\n".into());
    b.good("tv report");
    assert!(b.text("devices/results/emulator-api-34.toml").contains("hardware = false"));
}

#[test]
fn odd_answers_while_measuring() {
    let b = Bench::new();
    b.answering(true, false);
    // Nothing of Tvio's is in the list of processes.
    b.bad("tv bench", "app.tvio.dev is not running");
    b.change(|tv| drop(tv.installed.insert("app.tvio.dev".into(), "1".into())));
    // Before Android 7, `ps` puts the name last.
    b.rule("ps -A", 0, 0, "USER PID PPID NAME");
    b.rule("shell ps", 0, 0, "USER PID PPID NAME\nu0 77 1 app.tvio.dev\nu0 78 1 app.tvio.device");
    b.rule("dumpsys meminfo", 0, 1, "nothing");
    b.bad("tv bench", "cannot read the memory use");
    b.called("cat /proc/77/stat;");
    assert!(!b.calls().contains("/proc/78/"));
}

#[test]
fn the_graphics_probe() {
    let b = Bench::new();
    assert!(b.good("tv probe 64x64").contains("GPU: made up"));
    b.called("./tvio-probe 64x64");
    b.change(|tv| tv.probe = "GPU: made up\nexit 1".into());
    b.bad("tv probe", "draws something wrong");
    b.called("pull /data/local/tmp/tvio-probe/out/probe/.");
    b.change(|tv| tv.probe = "Killed".into());
    b.bad("tv probe", "the probe did not finish: Killed");
    assert!(b.calls().trim_end().ends_with("rm -rf /data/local/tmp/tvio-probe"), "it cleans up");
}

#[test]
fn the_home_screen_is_changed_and_brought_back() {
    let b = Bench::new();
    assert!(b.good("tv home restore").contains("nothing to bring back"));
    assert!(b.good("tv home set").contains("The Home button opens Tvio."));
    assert_eq!(b.tv().home, "app.tvio.dev/app.tvio.HomeActivity");
    b.change(|tv| tv.services = "reader/.Reader".into());
    b.good("tv home set --button");
    assert_eq!(b.tv().services, "reader/.Reader:app.tvio.dev/app.tvio.HomeKeyService");
    assert!(b.good("tv home restore").contains("com.google.home/.Home again"));
    assert_eq!((b.tv().home.as_str(), b.tv().services.as_str()), ("com.google.home/.Home", "reader/.Reader"));

    b.good("tv home set");
    b.good("tv remove");
    b.called("uninstall app.tvio.dev");
    assert_eq!(b.tv().home, "com.google.home/.Home");

    b.change(|tv| tv.stubborn = true);
    b.bad("tv home set", "keeps its own home screen");
    b.good("tv home set --button");
    b.good("tv home restore");
    assert_eq!(b.tv().services, "reader/.Reader");
    b.change(|tv| tv.services = "null".into());
    b.good("tv home set --button");
    b.good("tv home restore");
    assert_eq!(b.tv().services, "null");
    b.good("tv home set --button");
    b.file("project/out/home/tv_5555", "another/.Home");
    b.bad("tv home restore", "the home screen is still com.google.home/.Home");
    b.rule("resolve-activity", 0, 0, "No activity found");
    b.bad("tv home set", "no home screen at all?");
}

#[test]
fn an_old_television_cannot_say_what_home_opens() {
    let b = Bench::new();
    b.change(|tv| drop(tv.props.insert("ro.build.version.sdk".into(), "23".into())));
    b.bad("tv home set", "before Android 7");
    b.good("tv home set --button");
    b.change(|tv| drop(tv.props.insert("ro.build.version.sdk".into(), "odd".into())));
    b.bad("tv home set", "odd Android version");
}

/// The checksum of the launcher's file, `made-up launcher`.
const FETCHED: &str = "03b8601b4a07973ff9a5a0eae663d3a50762a6f576950660c2e83b31449c1bc6";

/// Two launchers to compare with. Their files are fetched from this computer: Windows finds
/// its own curl before the made-up one, and no test may use the network.
fn launchers(b: &Bench, sha: &str) -> String {
    b.file("launcher.apk", "made-up launcher");
    let from = b.dir.join("launcher.apk").display().to_string().replace('\\', "/");
    let from = from.trim_start_matches('/');
    let one = |id: &str, more: &str| {
        format!(
            "[[launcher]]\nid = \"{id}\"\nname = \"{id}\"\npackage = \"{id}.launcher\"\nversion = \"2\"\n\
             licence = \"MIT\"\npage = \"https://example.com/{id}\"\n\
             files.any = {{ url = \"file:///{from}\", sha256 = \"{sha}\" }}\n{more}\n"
        )
    };
    one("a", "") + &one("b", "add_apps = \"Add App\"")
}

#[test]
fn launchers_are_compared() {
    let b = Bench::new();
    b.file("project/bench/launchers.toml", &launchers(&b, FETCHED));
    let page = |app: &str, buttons: &[&str]| Page {
        app: app.into(),
        buttons: buttons.iter().map(|s| s.to_string()).collect(),
        ..Page::default()
    };
    b.change(|tv| {
        tv.devices = "emulator-5628 device\n".into();
        tv.installed = ["app.tvio", "a.launcher", "b.launcher"].map(|p| (p.into(), "1".into())).into();
        tv.pages = vec![
            page("a.launcher", &["Allow", "Don&#39;t allow"]),
            page("a.launcher", &["Continue"]),
            page("b.launcher", &["Add App"]),
        ];
        // On its own home screen, but with no apps on it yet.
        tv.pages[2].home = true;
        let boxes = Page { boxes: vec![false; 3], room: 2, home: true, ..page("b.launcher", &["Done"]) };
        tv.pages.push(boxes);
    });
    b.rule("bg-dexopt -f a.launcher", 0, 1, "Failure: too busy");
    let said = b.good("tv compare --rounds 2");
    for part in ["answered \"Don't allow\"", "it took 2 apps", "Failure: too busy", "Round 2 of 2: b"] {
        assert!(said.contains(part), "no {part:?} in:\n{said}");
    }
    assert!(b.tv().pages.is_empty());
    b.called("install-multi-package -r");
    let results = b.text("bench/results/emulator-api-34.toml");
    assert!(results.contains("apps_on_screen = 2") && results.contains("screen = \"1920x1080, 60 Hz\""));
    // 90 pictures on time and 10 a refresh late, twice as long as they should be.
    assert!(results.contains("smooth_percent = [90.9, 90.9]"), "{results}");
    assert!(b.text("docs/BENCHMARK.md").contains("b shows only the apps picked for it, and took 2"));

    // What was fetched is kept, but only if it is what it should be.
    assert!(said.contains("Fetching file:///"));
    assert!(!b.good("tv compare --rounds 1 --only a --name again").contains("Fetching"));
    b.file("project/bench/launchers.toml", &launchers(&b, &"0".repeat(64)));
    b.bad("tv compare --only a", "is not the file bench/launchers.toml expects");
    b.file("project/bench/launchers.toml", &launchers(&b, FETCHED).replace("files.any", "files.mips"));
    b.bad("tv compare --only a", "has no a for x86_64 processors");
    b.bad("tv compare --only nobody", "--only names none of the launchers");
    b.bad("tv compare --name Bad_Name", "a name is lower-case letters");
}

#[test]
fn installed_launchers_are_compared_as_they_are() {
    let b = Bench::new();
    b.change(|tv| drop(tv.installed.insert("a.launcher".into(), "7".into())));
    // The first start stalls, and something else gets in the way of the first round.
    b.later("am start -W -n a.launcher/.Home", 0, 1, 1, "Status: timeout");
    b.later("topResumedActivity", 0, 1, 1, "ActivityRecord{1f u0 other.app/.Popup t5}");
    let said = b.good("tv compare --rounds 1 a.launcher");
    assert!(said.contains("did not open within Android's ten seconds"), "{said}");
    assert!(said.contains("measuring a.launcher again"), "{said}");
    assert!(said.contains("a.launcher 7") && said.contains("2.0 MB"), "{said}");
    assert!(b.text("bench/results/tv.toml").is_empty(), "only the usual set is kept");
    b.bad("tv compare b.launcher", "b.launcher is not installed");
    b.bad("tv compare", "name the device");
    b.change(|tv| drop(tv.props.insert("ro.build.version.sdk".into(), "30".into())));
    b.bad("tv compare a.launcher", "needs Android 12");
}
