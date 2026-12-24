//! Tvio's developer commands. `cargo xtask` lists them.

mod apk;
mod backlog;
mod catalogue;
mod compare;
mod device;
mod emulator;
mod film;
mod films;
mod firstrun;
mod lint;
mod matrix;
mod pictures;
mod plugin;
mod site;
mod tools;
mod tv;
mod zip;

use apk::{ABIS, Flavour};
use device::Device;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use tools::{Res, Run, Sdk, cargo, java};

const HELP: &str = "\
Tvio's developer commands: cargo xtask <command>

On this computer
  doctor                  check what is installed, and how to get what is missing
  check                   formatting, lints and tests, as run for every change
  coverage                how much of the code the tests run; fails below 95% of lines
  lint                    only Android's checks of the Java, manifest and resources
  sim [options]           Tvio in a window, with the keyboard as the remote; --help for more
  probe [WxH ...]         check this computer's graphics card against the reference pictures
  accept [scenario]       take the current pictures as the right ones
  matrix [--check]        make docs/DEVICES.md from what devices/ knows
  benchmark [--check]     make docs/BENCHMARK.md from what bench/ knows
  backlog [--check]       make docs/backlog.html from docs/BACKLOG.md
  site [--check]          write the shared menu and footer into every page of site/
  pictures                draw the product page's pictures into site/img (needs Pillow)
  film [--draft]          film the product page's video into site/ (needs Pillow and ffmpeg);
                          --draft is a small, quick one into target/film

Building and connecting
  apk [--release]         build the app into out/
  bundle                  build the released app for Google Play into out/ (needs bundletool)
  plugin [name] [--release]  build the plugins into out/, or one: sample, watched-lately
  plugin test             test Watched Lately against stand-ins for each service
  plugin stand            stand-in Jellyfin and Kodi servers, to try Watched Lately on an emulator
  devices                 list what is connected
  emu <api> [--window]    start a television emulator, set up on first use
  emu stop                switch off the emulators started here
  tv connect <address>    connect to a television over the network

On a television (-s <name> chooses one, --wake turns its screen on)
  tv run [--release]      build, install and open
  tv plugin [name]        build and install the plugins, or one of them
  tv test [scenario]      play the scenarios on its screen and compare every picture
  tv bench                measure start-up, smoothness, memory and idle use
  tv compare              measure Tvio against other launchers; see docs/BENCHMARK.md
  tv compare <app> ...    measure installed launchers the same way, by package name
  tv report [name]        test and measure, and add the outcome to the device matrix
  tv probe [WxH ...]      check its graphics chip, even while it is asleep
  tv shot <file.png>      save what Tvio is showing
  tv config <file.json>   try out some settings in the development build
  tv log                  follow Tvio's messages
  tv home set [--button]  make Tvio the home screen; --button if the television refuses
  tv home restore         bring back the home screen from before
  tv remove               uninstall the development build
";

/// What was typed, taken apart a piece at a time so that left-overs can be reported.
struct Args(Vec<String>);

impl Args {
    fn flag(&mut self, name: &str) -> bool {
        let at = self.0.iter().position(|a| a == name);
        at.map(|i| self.0.remove(i)).is_some()
    }

    fn value(&mut self, name: &str) -> Res<Option<String>> {
        let Some(i) = self.0.iter().position(|a| a == name) else { return Ok(None) };
        self.0.remove(i);
        if i < self.0.len() { Ok(Some(self.0.remove(i))) } else { Err(format!("{name} needs a value")) }
    }

    fn word(&mut self) -> Option<String> {
        if self.0.is_empty() { None } else { Some(self.0.remove(0)) }
    }

    fn need(&mut self, what: &str) -> Res<String> {
        self.word().ok_or_else(|| format!("missing {what}; `cargo xtask` lists the commands"))
    }

    fn done(self) -> Res {
        match self.0.first() {
            None => Ok(()),
            Some(extra) => Err(format!("did not expect {extra:?}; `cargo xtask` lists the commands")),
        }
    }
}

fn main() -> ExitCode {
    match run(Args(std::env::args().skip(1).collect())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn flavour(args: &mut Args) -> Flavour {
    if args.flag("--release") { Flavour::Release } else { Flavour::Dev }
}

fn run(mut args: Args) -> Res {
    let Some(command) = args.word() else {
        print!("{HELP}");
        return Ok(());
    };
    match command.as_str() {
        "doctor" => doctor(),
        "check" => check(),
        "coverage" => {
            args.done()?;
            coverage()
        }
        "lint" => lint::run().map(|()| println!("Nothing to complain about.")),
        "sim" => cargo().args(["run", "--release", "-p", "tvio-desktop", "--"]).args(args.0).go(),
        "probe" => cargo().args(["run", "--release", "-p", "tvio-probe", "--"]).args(args.0).go(),
        "accept" => {
            cargo().env("TVIO_ACCEPT", "1").args(["test", "-p", "tvio-testkit", "--test", "scenarios"]).go()
        }
        "apk" => {
            let flavour = flavour(&mut args);
            args.done()?;
            let out = apk::build(flavour, &ABIS.each_ref())?;
            let size = std::fs::metadata(&out).map_err(|e| e.to_string())?.len();
            println!("{} ({:.1} MB, for every kind of processor)", out.display(), size as f64 / 1e6);
            Ok(())
        }
        "bundle" => {
            args.done()?;
            println!("{}", apk::bundle()?.display());
            Ok(())
        }
        "plugin" => {
            let flavour = flavour(&mut args);
            let which = args.word();
            args.done()?;
            match which.as_deref() {
                Some("test") => return plugin::test(),
                Some("stand") => return plugin::stand(),
                _ => {}
            }
            for p in plugin::pick(which.as_deref())? {
                println!("{}", plugin::build(p, flavour)?.display());
            }
            Ok(())
        }
        "devices" => device::list(),
        "benchmark" => {
            let check = args.flag("--check");
            args.done()?;
            compare::page(check)
        }
        "pictures" => {
            args.done()?;
            pictures::run()
        }
        "film" => {
            let draft = args.flag("--draft");
            args.done()?;
            film::run(draft)
        }
        "backlog" => {
            let check = args.flag("--check");
            args.done()?;
            backlog::run(check)
        }
        "site" => {
            let check = args.flag("--check");
            args.done()?;
            site::run(check)
        }
        "matrix" => {
            let check = args.flag("--check");
            args.done()?;
            matrix::run(check)
        }
        "emu" => {
            let windowed = args.flag("--window");
            let api = args.need("the Android API level, such as 34")?;
            args.done()?;
            if api == "stop" {
                return emulator::stop();
            }
            emulator::start(api.parse().map_err(|_| "the API level is a number, such as 34")?, windowed)
        }
        "tv" => on_tv(args),
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("there is no command {other:?}; `cargo xtask` lists them")),
    }
}

fn on_tv(mut args: Args) -> Res {
    let wake = args.flag("--wake");
    let wanted = args.value("-s")?;
    let command = args.need("what to do")?;
    if command == "connect" {
        let address = args.need("the television's address, such as 192.168.1.20")?;
        let address = if address.contains(':') { address } else { format!("{address}:5555") };
        return Command::new(Sdk::adb()).args(["connect", &address]).go();
    }
    let d = Device::pick(wanted)?;
    match command.as_str() {
        "run" => {
            let flavour = flavour(&mut args);
            args.done()?;
            tv::run(&d, flavour, wake)
        }
        "plugin" => {
            let which = args.word();
            args.done()?;
            plugin::install(&d, &plugin::pick(which.as_deref())?)
        }
        "test" => {
            let only = args.word();
            args.done()?;
            let t = tv::test(&d, only.as_deref(), wake)?;
            println!("{} of {} pictures are right", t.right, t.pictures);
            if t.right == t.pictures { Ok(()) } else { Err("something is wrong; see above".into()) }
        }
        "bench" => {
            args.done()?;
            d.keeping_services(|| tv::bench(&d, wake))?.print();
            Ok(())
        }
        "compare" => {
            let rounds =
                args.value("--rounds")?.map_or(Ok(3), |r| r.parse()).map_err(|_| "--rounds is a number")?;
            let only = args.value("--only")?.map(|o| o.split(',').map(String::from).collect());
            let name = args.value("--name")?;
            let packages = std::mem::take(&mut args.0);
            tv::ready(&d, wake)?;
            let options = compare::Options { rounds, only, name, packages };
            d.keeping_services(|| compare::run(&d, &options))
        }
        "report" => {
            let name = args.word();
            args.done()?;
            matrix::report(&d, name, wake)
        }
        "probe" => match tv::probe(&d, &args.0)? {
            true => Ok(()),
            false => Err("this graphics chip draws something wrong; see above".into()),
        },
        "shot" => {
            let to = PathBuf::from(args.need("the file to save to")?);
            args.done()?;
            tv::shot(&d, &to)
        }
        "config" => {
            let file = PathBuf::from(args.need("the settings file")?);
            args.done()?;
            tv::configure(&d, &file)
        }
        "log" => tv::log(&d),
        "home" => {
            let button = args.flag("--button");
            let flavour = flavour(&mut args);
            match args.need("set or restore")?.as_str() {
                "set" => tv::set_home(&d, flavour, button),
                "restore" => tv::restore_home(&d),
                other => Err(format!("set or restore, not {other:?}")),
            }
        }
        "remove" => tv::remove(&d),
        other => Err(format!("there is no command {other:?}; `cargo xtask` lists them")),
    }
}

/// Looks for everything the other commands need.
fn doctor() -> Res {
    let mut missing = 0;
    let mut say = |what: &str, found: Res<String>| match found {
        Ok(v) => println!("  ok       {what:<22} {v}"),
        Err(e) => {
            missing += 1;
            println!("  MISSING  {what:<22} {e}");
        }
    };
    println!("For the simulator and the tests");
    say("Rust", Command::new("rustc").arg("--version").read().map(|v| v.trim().into()));

    println!("For the Android app");
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).read().unwrap_or_default();
    let absent: Vec<&str> =
        ABIS.iter().map(|a| a.rust).filter(|t| !targets.lines().any(|l| l == *t)).collect();
    say(
        "Rust for Android",
        if absent.is_empty() {
            Ok("all four processors".into())
        } else {
            Err(format!("rustup target add {}", absent.join(" ")))
        },
    );
    say(
        "Java compiler",
        java("javac")
            .arg("-version")
            .read()
            .map(|v| v.trim().into())
            .map_err(|_| "install a Java development kit, version 17 or later, and set JAVA_HOME".into()),
    );
    let show = |p: PathBuf| p.display().to_string();
    match Sdk::find() {
        Err(e) => say("Android SDK", Err(e)),
        Ok(sdk) => {
            say("Android SDK", Ok(show(sdk.home.clone())));
            say("Android platform", sdk.android_jar().map(show));
            say("Android build tools", sdk.build_tools().map(show));
            say("Android NDK", sdk.ndk().map(show));
        }
    }
    say("adb", Command::new(Sdk::adb()).arg("version").read().map(|v| v.lines().next().unwrap_or("").into()));
    if missing == 0 { Ok(()) } else { Err(format!("{missing} missing")) }
}

/// Runs the tests once more, counting the lines they reach. One is left out: it presses
/// random buttons for a minute, takes many times that while being counted, and what it
/// happens to reach is no sign that anything is checked. `check` runs it.
fn coverage() -> Res {
    cargo().args(["llvm-cov", "--version"]).read().map_err(|_| {
        "measuring needs cargo-llvm-cov: rustup component add llvm-tools, then cargo install cargo-llvm-cov"
    })?;
    let mut c = cargo();
    c.args(["llvm-cov", "--workspace", "--fail-under-lines", "95"]);
    c.args(["--", "--skip", "no_sequence_of_buttons_breaks_it"]).go()
}

fn check() -> Res {
    cargo().args(["fmt", "--all", "--check"]).go()?;
    cargo().args(["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]).go()?;
    cargo().args(["test", "--workspace"]).go()?;
    matrix::run(true)?;
    compare::page(true)?;
    backlog::run(true)?;
    site::run(true)?;
    if let Err(e) = Sdk::find() {
        println!("Everything that can be checked without the Android SDK is fine. The rest was skipped: {e}");
        return Ok(());
    }
    let android = ["clippy", "-p", "tvio-android", "--features", "devlink", "--target", ABIS[1].rust];
    cargo().args(android).args(["--", "-D", "warnings"]).go()?;
    apk::build(Flavour::Dev, &ABIS.each_ref())?;
    plugin::test()?;
    plugin::build(&plugin::WATCHED, Flavour::Dev)?;
    lint::run()?;
    println!("All good.");
    Ok(())
}
