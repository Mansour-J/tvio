//! Measures launchers side by side: Tvio and those in `bench/launchers.toml`, or any that
//! are installed, by package name. Only what Android itself reports is used, and the same
//! buttons are held for the same time, on a remote the device cannot tell from a real one.
//!
//! The results go to `bench/results/`, and `docs/BENCHMARK.md` is made from them.

use crate::apk::{self, Flavour};
use crate::catalogue;
use crate::device::Device;
use crate::firstrun;
use crate::matrix::today;
use crate::tools::{Res, Run, read, root, write};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Linux key codes, as sent by the hardware.
#[derive(Clone, Copy)]
enum Button {
    Up = 103,
    Left = 105,
    Right = 106,
    Down = 108,
}

/// A remote control made up by Android's own `uinput` tool, which came with Android 12.
struct Remote {
    tool: Child,
    line: ChildStdin,
}

impl Remote {
    fn new(d: &Device) -> Res<Self> {
        let mut c = d.adb(&["shell", "uinput", "-"]);
        c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut tool = c.spawn().map_err(|e| e.to_string())?;
        let line = tool.stdin.take().ok_or("no way to talk to the remote")?;
        let mut r = Self { tool, line };
        // 100 and 101 say which kinds of event it can send: keys, and these ones. The number
        // 1 belongs to no real product, which matters: Android has special layouts for some.
        r.send(
            r#"{"id":1,"command":"register","name":"Tvio measuring remote","vid":1,"pid":1,"bus":"bluetooth","configuration":[{"type":100,"data":[1]},{"type":101,"data":[103,105,106,108]}]}"#,
        )?;
        pause(2000);
        Ok(r)
    }

    fn send(&mut self, json: &str) -> Res {
        writeln!(self.line, "{json}").and_then(|()| self.line.flush()).map_err(|e| e.to_string())
    }

    /// Android repeats a held button by itself, as it does for a real remote.
    fn hold(&mut self, b: Button, ms: u64) -> Res {
        for down in [1, 0] {
            let events = format!("[1,{},{down},0,0,0]", b as u32);
            self.send(&format!(r#"{{"id":1,"command":"inject","events":{events}}}"#))?;
            pause(if down == 1 { ms } else { 400 });
        }
        Ok(())
    }

    /// Down first, so that every launcher gets off its top bar or banner.
    fn round(&mut self) -> Res {
        for b in [Button::Down, Button::Right, Button::Left, Button::Up] {
            self.hold(b, 1000)?;
        }
        Ok(())
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        let _ = self.tool.kill();
        let _ = self.tool.wait();
    }
}

/// A launcher to compare with, as `bench/launchers.toml` describes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rival {
    pub id: String,
    pub name: String,
    pub package: String,
    pub version: String,
    pub licence: String,
    pub page: String,
    pub files: BTreeMap<String, Source>,
    pub add_apps: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rivals {
    launcher: Vec<Rival>,
}

fn rivals() -> Res<Vec<Rival>> {
    let path = root().join("bench/launchers.toml");
    let text = String::from_utf8(read(&path)?).map_err(|e| e.to_string())?;
    let list: Rivals = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(list.launcher)
}

/// Everything one run found, as kept in `bench/results/`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    pub measured: String,
    pub device: String,
    /// For an emulator, the computer it ran on, which decides much of what it can do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    pub android: String,
    pub api: u32,
    pub abi: String,
    pub screen: String,
    /// The device's memory, in gigabytes.
    pub memory_gb: f32,
    pub rounds: u32,
    /// Made-up apps installed, so that each launcher has the same ones to show.
    pub apps: u32,
    /// Anything about the run worth knowing, added by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub launcher: Vec<Outcome>,
}

/// One launcher's results: one figure for each round, except for the starts, which are
/// all kept.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub id: String,
    pub name: String,
    pub version: String,
    pub starts_ms: Vec<u32>,
    pub smooth_percent: Vec<f32>,
    pub moving_ms_per_s: Vec<f32>,
    pub idle_ms_per_min: Vec<f32>,
    pub idle_frames_per_min: Vec<f32>,
    pub memory_mb: Vec<f32>,
    pub size_mb: f32,
    /// For a launcher whose apps have to be picked: how many it would take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apps_on_screen: Option<u32>,
    /// Starts that took longer than Android waits, and rounds that failed a check, done again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub repeated: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A launcher on the device, ready to be measured.
struct Contender {
    id: String,
    name: String,
    package: String,
    version: String,
    /// Its home screen, as package/.Class.
    home: String,
    add_apps: Option<String>,
}

pub struct Options {
    pub rounds: u32,
    pub only: Option<Vec<String>>,
    pub name: Option<String>,
    /// Packages already installed, measured as they are, instead of the usual set.
    pub packages: Vec<String>,
}

/// Seconds a button is held in total, once warmed up.
const HELD: f32 = 8.0;
/// Seconds a launcher is left alone to see what it does with nothing to do.
const IDLE: u64 = 20;

pub fn run(d: &Device, o: &Options) -> Res {
    let api = d.api()?;
    if api < 31 {
        return Err(format!(
            "comparing needs Android 12 or later, for its made-up remote; this has API {api}"
        ));
    }
    let emulated = d.emulated()?;
    let keep = o.packages.is_empty();
    let name = match &o.name {
        Some(n)
            if n.is_empty()
                || !n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') =>
        {
            return Err(format!("{n:?}: a name is lower-case letters, digits and dashes"));
        }
        Some(n) => n.clone(),
        None if emulated => format!("emulator-api-{api}"),
        None if keep => {
            return Err("name the device, such as `cargo xtask tv compare --name onn-4k-pro`".into());
        }
        None => String::new(),
    };

    let mut list = Vec::new();
    if keep {
        let wanted = |id: &str| o.only.as_ref().is_none_or(|only| only.iter().any(|w| w == id));
        if wanted("tvio") {
            println!("Building Tvio as released");
            d.install(&apk::build(Flavour::Release, &[d.abi()?])?)?;
            let package = Flavour::Release.package();
            let version = env!("CARGO_PKG_VERSION").to_string();
            list.push(contender(d, "tvio", "Tvio", package, version, None)?);
        }
        for r in rivals()?.into_iter().filter(|r| wanted(&r.id)) {
            if installed_version(d, &r.package)?.as_deref() != Some(r.version.as_str()) {
                println!("Installing {} {}", r.name, r.version);
                d.install(&fetch(&r, d.abi()?.name)?)?;
            }
            list.push(contender(d, &r.id, &r.name, &r.package, r.version, r.add_apps)?);
        }
    } else {
        for p in &o.packages {
            let version = installed_version(d, p)?.ok_or_else(|| format!("{p} is not installed"))?;
            list.push(contender(d, p, p, p, version, None)?);
        }
    }
    if list.is_empty() {
        return Err("nothing to measure: --only names none of the launchers".into());
    }

    catalogue::install(d)?;
    let mut on_screen = Vec::new();
    for c in &list {
        on_screen.push(prepare(d, c, keep)?);
    }

    // What each launcher showed at the end of each idle period, to tell what it was drawing.
    let shots = root().join("target/bench/idle").join(if name.is_empty() { "installed" } else { &name });
    let _ = std::fs::remove_dir_all(&shots);
    let mut remote = Remote::new(d)?;
    let period = 1000.0 / refresh_rate(d)?;
    let mut samples: Vec<Vec<Sample>> = list.iter().map(|_| Vec::new()).collect();
    let mut redone = vec![0; list.len()];
    for round in 0..o.rounds as usize {
        // Each round starts with a different launcher, so none is always first or last.
        for k in 0..list.len() {
            let i = (k + round) % list.len();
            println!("Round {} of {}: {}", round + 1, o.rounds, list[i].name);
            for (j, other) in list.iter().enumerate() {
                if j != i {
                    d.shell(&format!("am force-stop {}", other.package))?;
                }
            }
            let c = &list[i];
            let shot = shots.join(format!("{}-round-{}.png", c.id, round + 1));
            let s = match sample(d, c, &mut remote, period, &shot) {
                Ok(s) => s,
                Err(e) => {
                    // Once, after putting it back on its home screen: a stray message or a
                    // stall should not cost a whole run.
                    println!("  {e}\n  measuring {} again", c.name);
                    redone[i] += 1;
                    firstrun::settle(d, &c.package, &c.home)?;
                    sample(d, c, &mut remote, period, &shot)?
                }
            };
            samples[i].push(s);
        }
    }
    drop(remote);
    // The television's own home screen in front again, as it was.
    d.shell("am start -a android.intent.action.MAIN -c android.intent.category.HOME")?;

    let outcomes = list
        .iter()
        .zip(samples)
        .zip(on_screen)
        .zip(redone)
        .map(|(((c, s), shown), redone)| -> Res<Outcome> {
            let one = |f: fn(&Sample) -> f32| s.iter().map(|x| (f(x) * 10.0).round() / 10.0).collect();
            Ok(Outcome {
                id: c.id.clone(),
                name: c.name.clone(),
                version: c.version.clone(),
                starts_ms: s.iter().flat_map(|x| x.starts.iter().copied()).collect(),
                smooth_percent: one(|x| x.smooth),
                moving_ms_per_s: one(|x| x.moving),
                idle_ms_per_min: one(|x| x.idle),
                idle_frames_per_min: one(|x| x.idle_frames),
                memory_mb: one(|x| x.memory),
                size_mb: (size(d, &c.package)? * 10.0).round() / 10.0,
                apps_on_screen: shown,
                repeated: s.iter().map(|x| x.repeated).sum::<u32>() + redone,
            })
        })
        .collect::<Res<Vec<_>>>()?;
    print(&outcomes);
    println!("What each one showed while left alone is in {}", shots.display());
    if !keep {
        return Ok(());
    }

    let property = |p: &str| d.property(p);
    let android = property("ro.build.version.release")?;
    let screen = d.shell("wm size")?;
    let size =
        screen.lines().filter_map(|l| l.split(": ").nth(1)).next_back().unwrap_or("?").trim().to_string();
    let results = Results {
        measured: today(),
        device: if emulated {
            "Television emulator".to_string()
        } else {
            format!("{} {}", property("ro.product.manufacturer")?, property("ro.product.model")?)
        },
        computer: if emulated { computer() } else { None },
        android,
        api,
        abi: d.abi()?.name.to_string(),
        screen: format!("{size}, {:.0} Hz", 1000.0 / period),
        memory_gb: memory_gb(d)?,
        rounds: o.rounds,
        apps: catalogue::NAMES.len() as u32,
        note: None,
        launcher: outcomes,
    };
    let text = toml::to_string(&results).map_err(|e| e.to_string())?;
    let path = root().join("bench/results").join(format!("{name}.toml"));
    write(&path, format!("# Written by `cargo xtask tv compare`; see docs/BENCHMARK.md.\n{text}"))?;
    println!("\nWrote {}", path.display());
    page(false)
}

fn contender(
    d: &Device,
    id: &str,
    name: &str,
    package: &str,
    version: String,
    add: Option<String>,
) -> Res<Contender> {
    let find = |category: &str| {
        let line = format!(
            "cmd package resolve-activity --brief -a android.intent.action.MAIN -c {category} {package}"
        );
        let said = d.shell(&line).ok()?;
        said.lines().last().map(str::trim).filter(|l| l.contains('/')).map(String::from)
    };
    let home = find("android.intent.category.HOME")
        .or_else(|| find("android.intent.category.LEANBACK_LAUNCHER"))
        .ok_or_else(|| format!("{package} is not installed, or has no home screen"))?;
    let (id, name, package) = (id.into(), name.into(), package.into());
    Ok(Contender { id, name, package, version, home, add_apps: add })
}

fn installed_version(d: &Device, package: &str) -> Res<Option<String>> {
    // `|| true`: grep finds nothing for an app that isn't installed, and says so by failing.
    let text = d.shell(&format!("dumpsys package {package} | grep -m1 versionName= || true"))?;
    Ok(text.trim().strip_prefix("versionName=").map(String::from))
}

/// The same start for each: nothing kept from before, compiled as Android does overnight,
/// and past whatever it shows the first time. For a launcher whose apps have to be picked,
/// says how many it took.
fn prepare(d: &Device, c: &Contender, fresh: bool) -> Res<Option<u32>> {
    println!("Setting up {}", c.name);
    if fresh {
        d.shell(&format!("pm clear {}", c.package))?;
    }
    let said = d.shell(&format!("cmd package compile -r bg-dexopt -f {}", c.package))?;
    if !said.contains("Success") {
        println!("  could not be compiled beforehand, so it may do better in daily use: {}", said.trim());
    }
    let mut shown = None;
    if fresh {
        firstrun::settle(d, &c.package, &c.home)?;
        if let Some(button) = &c.add_apps {
            let n = firstrun::add_apps(d, button)?;
            println!("  it took {n} apps for its screen");
            shown = Some(n as u32);
        }
    }
    // Some launchers ask again the next time they start; they get the same answers until
    // they start without asking anything.
    for _ in 0..4 {
        d.stop(&c.package)?;
        pause(1500);
        if firstrun::settle(d, &c.package, &c.home)? == 0 {
            break;
        }
    }
    d.shell(&format!("am force-stop {}", c.package))?;
    Ok(shown)
}

struct Sample {
    starts: Vec<u32>,
    /// Starts that took longer than Android waits, and were done again.
    repeated: u32,
    /// Share of the screen's refreshes that had a new picture while a button was held.
    smooth: f32,
    /// Processor milliseconds used for each second of movement.
    moving: f32,
    idle: f32,
    idle_frames: f32,
    memory: f32,
}

fn sample(d: &Device, c: &Contender, remote: &mut Remote, period: f32, shot: &Path) -> Res<Sample> {
    let (mut starts, mut repeated) = (Vec::new(), 0);
    while starts.len() < 5 {
        d.stop(&c.package)?;
        pause(1500);
        let said = d.shell(&format!("am start -W -n {}", c.home))?;
        match said.lines().find_map(|l| l.trim().strip_prefix("TotalTime: ")?.parse().ok()) {
            Some(time) => starts.push(time),
            // Android stops waiting after ten seconds. Once in a while that is the emulator
            // or the computer stalling, so the start is tried again, and the page says so.
            None if repeated < 3 => {
                println!("  {} did not open within Android's ten seconds; starting it again", c.name);
                repeated += 1;
                pause(5000);
            }
            None => return Err(format!("{} did not open, four times:\n{said}", c.name)),
        }
        pause(1500);
    }
    // Whatever it fetches after its first picture, such as artwork, has arrived by now.
    pause(3000);
    let in_front = |when: &str| -> Res {
        if firstrun::showing_home(d, &c.package, &c.home)? {
            return Ok(());
        }
        let what = firstrun::front(d)?;
        Err(format!("{} was not in front {when} ({what} was), so it cannot be measured fairly", c.name))
    };
    in_front("after starting")?;

    // Once for practice: artwork loaded now stays loaded, as in daily use.
    remote.round()?;
    d.shell("dumpsys SurfaceFlinger --timestats -disable -clear -enable")?;
    let before = d.busy(&c.package)?;
    remote.round()?;
    remote.round()?;
    let moving = (d.busy(&c.package)? - before) / HELD;
    let stats = d.shell("dumpsys SurfaceFlinger --timestats -dump")?;
    let (shown, skipped) = frames(&stats, &c.package, period);
    in_front("after the buttons")?;

    pause(5000);
    d.shell("dumpsys SurfaceFlinger --timestats -disable -clear -enable")?;
    let before = d.busy(&c.package)?;
    pause(IDLE * 1000);
    let per_minute = 60.0 / IDLE as f32;
    let idle = (d.busy(&c.package)? - before) * per_minute;
    let stats = d.shell("dumpsys SurfaceFlinger --timestats -dump")?;
    d.shell("dumpsys SurfaceFlinger --timestats -disable -clear")?;
    let idle_frames = drawn(&stats, &c.package) as f32 * per_minute;
    // Taken once the idle period is over, so that it costs the launcher nothing.
    d.screenshot(shot)?;
    for (layer, n) in drawn_by(&stats, &c.package).filter(|&(_, n)| n > 0) {
        println!("  left alone, it drew {n} pictures in {layer}");
    }
    in_front("after being left alone")?;
    let smooth = 100.0 * shown as f32 / (shown + skipped).max(1) as f32;
    Ok(Sample { starts, repeated, smooth, moving, idle, idle_frames, memory: d.memory(&c.package)? })
}

fn refresh_rate(d: &Device) -> Res<f32> {
    let text = d.shell("dumpsys display | grep -m1 -o 'fps=[0-9.]*' || true")?;
    let rate = text.lines().find_map(|l| l.trim().strip_prefix("fps=")?.parse().ok());
    Ok(rate.unwrap_or(60.0))
}

fn memory_gb(d: &Device) -> Res<f32> {
    let text = d.shell("grep MemTotal /proc/meminfo")?;
    let kb: f32 = text.split_whitespace().nth(1).and_then(|k| k.parse().ok()).unwrap_or(0.0);
    Ok((kb / 1_048_576.0 * 10.0).round() / 10.0)
}

/// The space an app takes on the device, in megabytes.
fn size(d: &Device, package: &str) -> Res<f32> {
    let paths = d.shell(&format!("pm path {package}"))?;
    let files: Vec<&str> = paths.lines().filter_map(|l| l.trim().strip_prefix("package:")).collect();
    let sizes = d.shell(&format!("stat -c %s {}", files.join(" ")))?;
    Ok(sizes.lines().filter_map(|l| l.trim().parse::<f32>().ok()).sum::<f32>() / 1_048_576.0)
}

/// A launcher's file, from its maker, checked against the checksum it should have.
fn fetch(r: &Rival, abi: &str) -> Res<PathBuf> {
    let source = r.files.get(abi).or_else(|| r.files.get("any")).ok_or_else(|| {
        format!("bench/launchers.toml has no {} for {abi} processors; --only can leave it out", r.name)
    })?;
    let folder = root().join("target/bench/launchers");
    let file = folder.join(format!("{}-{}-{abi}.apk", r.id, r.version));
    if file.exists() && checksum(&file)? == source.sha256 {
        return Ok(file);
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let part = file.with_extension("part");
    println!("Fetching {}", source.url);
    Command::new("curl").args(["-fsSL", "--retry", "3", "-o"]).arg(&part).arg(&source.url).read()?;
    let got = checksum(&part)?;
    if got != source.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "{} is not the file bench/launchers.toml expects: its checksum is {got}",
            source.url
        ));
    }
    std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
    Ok(file)
}

fn checksum(file: &Path) -> Res<String> {
    let digest = Sha256::digest(read(file)?);
    Ok(digest.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

/// What processor the computer running an emulator has.
fn computer() -> Option<String> {
    let text = if cfg!(windows) {
        let key = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
        let said = Command::new("reg").args(["query", key, "/v", "ProcessorNameString"]).read().ok()?;
        said.lines().find_map(|l| l.split("REG_SZ").nth(1)).map(str::to_string)
    } else if cfg!(target_os = "macos") {
        Command::new("sysctl").args(["-n", "machdep.cpu.brand_string"]).read().ok()
    } else {
        let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        info.lines().find_map(|l| l.strip_prefix("model name")?.split(':').nth(1)).map(str::to_string)
    };
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    text.map(|t| format!("{}, {cores} threads", t.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// Counts what one app showed, from the system's record of the time between pictures.
fn frames(stats: &str, package: &str, period: f32) -> (u32, u32) {
    let (mut shown, mut skipped) = (0, 0);
    for layer in layers(stats, package) {
        let mut lines = layer.lines().skip_while(|l| !l.starts_with("present2present histogram"));
        for bucket in lines.nth(1).unwrap_or("").split_whitespace() {
            let Some((ms, count)) = bucket.split_once("ms=") else { continue };
            let (Ok(ms), Ok(count)) = (ms.parse::<f32>(), count.parse::<u32>()) else { continue };
            // Anything longer is a rest between movements, not a stumble in one.
            if ms < 300.0 {
                shown += count;
                skipped += count * ((ms / period).round() as u32).saturating_sub(1);
            }
        }
    }
    (shown, skipped)
}

/// Every picture one app put on the screen.
fn drawn(stats: &str, package: &str) -> u32 {
    drawn_by(stats, package).map(|(_, n)| n).sum()
}

/// The pictures one app put on the screen, for each of its layers, by name.
fn drawn_by<'a>(stats: &'a str, package: &'a str) -> impl Iterator<Item = (&'a str, u32)> {
    layers(stats, package).filter_map(|layer| {
        let total = layer.lines().find_map(|l| l.trim().strip_prefix("totalFrames = ")?.parse().ok())?;
        Some((layer.lines().next()?.trim(), total))
    })
}

/// Each layer's report starts with its name; one app may have several.
fn layers<'a>(stats: &'a str, package: &'a str) -> impl Iterator<Item = &'a str> {
    let named = move |layer: &&str| layer.lines().next().is_some_and(|name| name.contains(package));
    stats.split("layerName = ").skip(1).filter(named)
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    if v.is_empty() { f32::NAN } else { v[v.len() / 2] }
}

impl Outcome {
    fn start(&self) -> u32 {
        median(self.starts_ms.iter().map(|&s| s as f32).collect()) as u32
    }

    /// The middle value of each figure; for the ones that vary most, with the lowest and
    /// highest after it.
    fn cells(&self) -> [String; 7] {
        let m = |v: &[f32]| median(v.to_vec());
        let span = |v: &[f32]| {
            let low = v.iter().copied().fold(f32::INFINITY, f32::min);
            let high = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if v.len() > 1 { format!(" ({low:.0}\u{2013}{high:.0})") } else { String::new() }
        };
        let starts: Vec<f32> = self.starts_ms.iter().map(|&s| s as f32).collect();
        [
            format!("{} ms{}", self.start(), span(&starts)),
            format!("{:.1} %{}", m(&self.smooth_percent), span(&self.smooth_percent)),
            format!("{:.0} ms/s", m(&self.moving_ms_per_s)),
            format!("{:.0} ms/min", m(&self.idle_ms_per_min)),
            format!("{:.0}/min", m(&self.idle_frames_per_min)),
            format!("{:.0} MB", m(&self.memory_mb)),
            format!("{:.1} MB", self.size_mb),
        ]
    }
}

const HEADINGS: [&str; 7] =
    ["Opens in", "Smoothness", "Processor, moving", "Processor, idle", "Redraws, idle", "Memory", "Size"];

fn print(outcomes: &[Outcome]) {
    println!(
        "\n{:<24} {:>18} {:>16} {:>18} {:>16} {:>14} {:>7} {:>8}",
        "", HEADINGS[0], HEADINGS[1], HEADINGS[2], HEADINGS[3], HEADINGS[4], HEADINGS[5], HEADINGS[6]
    );
    for o in outcomes {
        let c = o.cells();
        let name = format!("{} {}", o.name, o.version);
        println!(
            "{name:<24} {:>18} {:>16} {:>18} {:>16} {:>14} {:>7} {:>8}",
            c[0], c[1], c[2], c[3], c[4], c[5], c[6]
        );
    }
    println!("\nMiddle values of all rounds; docs/BENCHMARK.md says what each one means.");
}

/// Writes `docs/BENCHMARK.md` from `bench/`, or with `check` only says whether it is up to date.
pub fn page(check: bool) -> Res {
    let rivals = rivals()?;
    let folder = root().join("bench/results");
    let mut all = Vec::new();
    for f in std::fs::read_dir(&folder)
        .map(|d| d.flatten().map(|e| e.path()).collect::<Vec<PathBuf>>())
        .unwrap_or_default()
    {
        if f.extension().is_some_and(|e| e == "toml") {
            let text = String::from_utf8(read(&f)?).map_err(|e| e.to_string())?;
            let r: Results = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
            all.push((f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), r));
        }
    }
    // Newest first.
    all.sort_by(|a, b| b.1.measured.cmp(&a.1.measured).then(a.0.cmp(&b.0)));
    let text = render(&rivals, &all);
    let path = root().join("docs/BENCHMARK.md");
    if check {
        let now = read(&path).map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")).unwrap_or_default();
        return if now == text {
            Ok(())
        } else {
            Err("docs/BENCHMARK.md is out of date; run `cargo xtask benchmark`".into())
        };
    }
    write(&path, text)?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn render(rivals: &[Rival], all: &[(String, Results)]) -> String {
    let mut s = String::new();
    let mut line = |t: &str| {
        s.push_str(t);
        s.push('\n');
    };
    line("<!-- Made by `cargo xtask benchmark` from bench/. Change those files, not this one. -->");
    line("# How Tvio compares");
    line("");
    line(
        "Tvio measured against other launchers for Android TV and Google TV, on the same device, in the \
          same way. Run it yourself with `cargo xtask tv compare`; the [method](#how-it-is-measured) says \
          exactly what happens.",
    );
    line("");
    if all.is_empty() {
        line("No results yet.");
        line("");
    }
    for (name, r) in all {
        line(&format!("## {}, Android {} (API {})", r.device, r.android, r.api));
        line("");
        let mut about = format!(
            "Measured {} as `{name}`: {}, {} GB of memory, {} processor, {} rounds, {} made-up apps installed.",
            r.measured, r.screen, r.memory_gb, r.abi, r.rounds, r.apps
        );
        if let Some(c) = &r.computer {
            let _ = write!(about, " The emulator ran on {c}.");
        }
        line(&about);
        line("");
        if let Some(note) = &r.note {
            line(note);
            line("");
        }
        line(&format!("| Launcher | Version | {} |", HEADINGS.join(" | ")));
        line(&format!("|---|---|{}", "--:|".repeat(HEADINGS.len())));
        for o in &r.launcher {
            line(&format!("| {} | {} | {} |", o.name, o.version, o.cells().join(" | ")));
        }
        line("");
        for o in &r.launcher {
            if o.repeated > 0 {
                line(&format!(
                    "{}: {} time{} a start took longer than Android's ten seconds, or a round found something \
                     else in front, and was done again.",
                    o.name,
                    o.repeated,
                    if o.repeated == 1 { "" } else { "s" }
                ));
                line("");
            }
            if let Some(n) = o.apps_on_screen {
                line(&format!(
                    "{} shows only the apps picked for it, and took {n}; the others show every app, so it had less to draw.",
                    o.name
                ));
                line("");
            }
        }
        if r.computer.is_some() {
            line(
                "An emulator borrows the computer's processor and graphics card, so these figures are not what a \
                  television would show. What holds is how the launchers compare with each other on the same machine.",
            );
            line("");
        }
    }
    line("## What the figures mean");
    line("");
    line(
        "Each figure is the middle value of all rounds; for start-up and smoothness, which vary most, the lowest \
          and highest follow in brackets. Lower is better, except for smoothness.",
    );
    line("");
    line(
        "- **Opens in**: from nothing running to the launcher's first picture, as Android times it (`am start -W`). \
          Some launchers are still filling their screen then.",
    );
    line(
        "- **Smoothness**: of the screen's refreshes while a button was held, the share that had a new picture ready. \
          A launcher that is not moving draws nothing, and that does not count against it.",
    );
    line("- **Processor, moving**: processor time the launcher used for each second a button was held.");
    line(
        "- **Processor, idle** and **Redraws, idle**: what it did while nobody touched anything, from the \
          fifth to the twenty-fifth second after the last button. A clock on screen redraws once a minute. \
          What is highlighted then can matter: in Projectivy Launcher the glow around a highlighted app pulses, \
          about 30 pictures a second for as long as it stays highlighted, while a highlighted button in its top \
          bar draws nothing. A held button moves the highlight as far as the launcher keeps up with, so where it \
          ends is not the same every round, and a launcher like that can redraw in one round and not the next. A screenshot from the end of each idle period is kept \
          in target/bench/idle/, and in CI with the results, to show what was on the screen.",
    );
    line("- **Memory**: all of the launcher's processes, as Android counts it (`dumpsys meminfo`, PSS).");
    line("- **Size**: the app's files on the device.");
    line("");
    line("## How it is measured");
    line("");
    line(&format!(
        "1. {} made-up apps with banners are installed, so that each launcher has the same library to show.",
        catalogue::NAMES.len()
    ));
    line(
        "2. Each launcher's data is cleared, and Android compiles it the way it does overnight, so a newly \
          installed launcher is not at a disadvantage.",
    );
    line(
        "3. Its first-start pages are gone through with the remote's buttons. Every question gets the answer \
          that shares least: \"No\", \"Don't allow\", \"Cancel\". A launcher that starts with an empty screen \
          gets every app ticked.",
    );
    line("4. Then, in rounds, each launcher in turn, a different one first each round:");
    line("   - five cold starts, each after the launcher was stopped completely;");
    line(
        "   - a made-up remote, which Android cannot tell from a real one, holds Down, Right, Left and Up for a \
          second each: once for practice, then twice measured;",
    );
    line(&format!("   - {IDLE} seconds left alone, then its memory."));
    line(
        "5. Every other launcher is stopped while one is measured, and the figures come from Android itself: \
          `am start`, SurfaceFlinger's frame times, `/proc` and `dumpsys meminfo`. Nothing inside a launcher is \
          measured or changed.",
    );
    line("");
    line(
        "The code is in [xtask/src/compare.rs](../xtask/src/compare.rs) and \
          [xtask/src/firstrun.rs](../xtask/src/firstrun.rs).",
    );
    line("");
    line("## The launchers");
    line("");
    line(
        "Tvio is built from this repository, as released. The others come from their makers' release pages, \
          and each file is checked against the checksum in [bench/launchers.toml](../bench/launchers.toml) \
          before it is installed.",
    );
    line("");
    line("| Launcher | Version | Licence | From |");
    line("|---|---|---|---|");
    for r in rivals {
        line(&format!("| {} | {} | {} | [{}]({}) |", r.name, r.version, r.licence, host(&r.page), r.page));
    }
    line("");
    line(
        "Google TV's own home screen is not in the list. Without a Google account it shows three buttons and \
          nothing else, which says nothing about how it does in daily use, and an account cannot be part of a \
          test anyone can repeat.",
    );
    line("");
    line("## Running it");
    line("");
    line("```sh");
    line("cargo xtask emu stop          # start from a freshly started emulator: memory fills up over time");
    line("cargo xtask emu 36            # an Android 16 television emulator; or connect a television");
    line("cargo xtask tv compare        # about 20 minutes; adds bench/results/<device>.toml");
    line("cargo xtask benchmark         # remakes this page from bench/");
    line("```");
    line("");
    line(
        "`--rounds 5` measures longer; `--only tvio,flauncher` measures fewer; `--name my-tv` names a real \
          television's results. To compare a newer version of a launcher, change its entry in \
          bench/launchers.toml. CI runs the same comparison every week on an emulator and keeps the results \
          with the run.",
    );
    s
}

fn host(url: &str) -> &str {
    url.split("//").nth(1).and_then(|r| r.split('/').next()).unwrap_or(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, total: u32, buckets: &str) -> String {
        format!(
            "layerName = {name}\ntotalFrames = {total}\npresent2present histogram is as below:\n{buckets}\ndesired2present histogram is as below:\n0ms=5\n"
        )
    }

    #[test]
    fn counts_one_app_and_skips_rests() {
        let text = [
            layer("a.launcher/a.Home#12", 102, "0ms=0 16ms=90 17ms=6 33ms=3 50ms=1 900ms=2"),
            layer("another.app/x#3", 50, "33ms=50"),
        ]
        .concat();
        assert_eq!(frames(&text, "a.launcher", 16.67), (100, 5));
        assert_eq!(frames("nothing", "a.launcher", 16.67), (0, 0));
    }

    #[test]
    fn counts_every_picture_drawn() {
        let text = [
            layer("a.launcher/a.Home#12", 7, "16ms=7"),
            layer("SurfaceView[a.launcher/a.Home]#13", 3, "16ms=3"),
            layer("another.app/x#3", 50, "33ms=50"),
        ]
        .concat();
        assert_eq!(drawn(&text, "a.launcher"), 10);
        assert_eq!(drawn(&text, "nobody"), 0);
        let each: Vec<_> = drawn_by(&text, "a.launcher").collect();
        assert_eq!(each, [("a.launcher/a.Home#12", 7), ("SurfaceView[a.launcher/a.Home]#13", 3)]);
    }

    #[test]
    fn rivals_are_described_fully() {
        let list = rivals().expect("bench/launchers.toml reads");
        assert!(!list.is_empty());
        for r in &list {
            assert!(!r.files.is_empty(), "{} has no file", r.id);
            for f in r.files.values() {
                assert!(f.url.starts_with("https://"), "{}", f.url);
                assert!(
                    f.sha256.len() == 64 && f.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                    "{}",
                    f.sha256
                );
            }
        }
    }

    #[test]
    fn middle_values() {
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![4.0, 1.0, 3.0, 2.0]), 3.0);
    }
}
