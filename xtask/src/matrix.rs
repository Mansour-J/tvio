//! The device support matrix: what is known about each device, by hand in `devices/*.toml`,
//! what testing found, in `devices/results/*.toml`, and the page made from both,
//! `docs/DEVICES.md`.

use crate::device::Device;
use crate::tools::{Res, read, root, write};
use crate::tv::{self, Measured, Tested};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Written by hand. Every claim about real hardware needs a source.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    pub name: String,
    pub maker: String,
    /// Television, box, stick or emulator.
    pub kind: String,
    pub released: Option<u16>,
    /// The system it runs, in words: "Google TV, Android 12 at launch, 14 from 2025".
    pub system: String,
    /// The Android API levels it has shipped with, first and last.
    #[serde(default)]
    pub api: Vec<u32>,
    pub processor: Option<String>,
    pub graphics: Option<String>,
    pub memory: Option<String>,
    /// Why Tvio cannot run there at all, if it cannot.
    pub unsupported: Option<String>,
    /// Somebody has Tvio on one as their own television, whether or not a report ran there.
    #[serde(default)]
    pub used: bool,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub sources: Vec<String>,
}

/// Written by `cargo xtask tv report`. The latest report replaces the one before.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The day, in UTC.
    pub tested: String,
    pub tvio: String,
    /// False for an emulator.
    pub hardware: bool,
    pub model: String,
    pub android: String,
    pub api: u32,
    pub abi: String,
    pub gpu: String,
    pub screen: String,
    pub pictures: usize,
    pub right: usize,
    pub cold_start_ms: u32,
    pub memory_mb: u32,
    pub idle_frames: u32,
    pub idle_ms_per_minute: u32,
    pub moving: Vec<Moving>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Moving {
    pub what: String,
    pub frames: u32,
    pub late: u32,
    pub worst_ms: f32,
}

fn folder() -> PathBuf {
    root().join("devices")
}

fn page() -> PathBuf {
    root().join("docs/DEVICES.md")
}

fn load<T: for<'a> Deserialize<'a>>(file: &Path) -> Res<T> {
    let text = String::from_utf8(read(file)?).map_err(|_| format!("{} is not text", file.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))
}

fn load_all<T: for<'a> Deserialize<'a>>(dir: &Path) -> Res<BTreeMap<String, T>> {
    let mut all = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(all) };
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            all.insert(id, load(&path)?);
        }
    }
    Ok(all)
}

/// Tests a connected device and records the outcome under `devices/results`. A device
/// nobody has described yet gets a description started from what it says about itself.
pub fn report(d: &Device, id: Option<String>, wake: bool) -> Res {
    let property = |name: &str| d.property(name);
    let hardware = !d.emulated()?;
    let api = d.api()?;
    let id = match id {
        Some(id) => id,
        None if !hardware => format!("emulator-api-{api}"),
        None => return Err("name the device, such as `cargo xtask tv report onn-4k-pro`".into()),
    };
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("{id:?}: a device's name is lower-case letters, digits and dashes"));
    }

    let tested: Tested = tv::test(d, None, wake)?;
    let measured: Measured = d.keeping_services(|| tv::bench(d, wake))?;
    let h = &tested.hello;
    let report = Report {
        tested: today(),
        tvio: h.version.trim_start_matches("Tvio ").to_string(),
        hardware,
        model: format!("{} {}", property("ro.product.manufacturer")?, property("ro.product.model")?),
        android: property("ro.build.version.release")?,
        api,
        abi: d.abi()?.name.to_string(),
        gpu: h.gpu.clone(),
        screen: format!("{}x{}, {:.0} Hz", h.width, h.height, h.hz),
        pictures: tested.pictures,
        right: tested.right,
        cold_start_ms: measured.typical_start(),
        memory_mb: measured.memory_mb.round() as u32,
        idle_frames: measured.idle_frames,
        idle_ms_per_minute: measured.idle_ms_per_minute.round() as u32,
        moving: (measured.moved.iter())
            .map(|m| Moving {
                what: m.what.to_string(),
                frames: m.stats.frames,
                late: m.stats.missed,
                worst_ms: (m.stats.worst_ms * 10.0).round() / 10.0,
            })
            .collect(),
    };
    let text = toml::to_string(&report).map_err(|e| e.to_string())?;
    let results = folder().join("results").join(format!("{id}.toml"));
    write(&results, format!("# Written by `cargo xtask tv report {id}`.\n{text}"))?;
    println!("\nWrote {}", results.display());

    let described = folder().join(format!("{id}.toml"));
    if !described.exists() {
        let memory = d.shell("grep MemTotal /proc/meminfo")?;
        let kb: f32 = memory.split_whitespace().nth(1).and_then(|k| k.parse().ok()).unwrap_or(0.0);
        let soc = property("ro.soc.model").ok().filter(|s| !s.is_empty());
        let facts = Facts {
            used: false,
            name: property("ro.product.model")?,
            maker: property("ro.product.manufacturer")?,
            kind: if hardware { "box, stick or television".into() } else { "emulator".into() },
            released: None,
            system: format!("Android {}", report.android),
            api: vec![api],
            processor: soc.or_else(|| property("ro.board.platform").ok()),
            graphics: Some(report.gpu.clone()),
            memory: Some(format!("{:.1} GB", (kb / 1024.0 / 1024.0 * 2.0).round() / 2.0)),
            unsupported: None,
            notes: Vec::new(),
            sources: Vec::new(),
        };
        let text = toml::to_string(&facts).map_err(|e| e.to_string())?;
        write(&described, text)?;
        println!(
            "Started {}. Check it, add a source for what it says (the maker's page, a review), and \
             run `cargo xtask matrix`.",
            described.display()
        );
    }
    run(false)
}

/// Today's date in UTC, as year-month-day, from the computer's clock.
pub fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    let (y, m, d) = civil(days as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970 to a calendar date, after Howard Hinnant's `civil_from_days`.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Writes `docs/DEVICES.md`, or with `check` only says whether it is up to date.
pub fn run(check: bool) -> Res {
    let facts: BTreeMap<String, Facts> = load_all(&folder())?;
    let reports: BTreeMap<String, Report> = load_all(&folder().join("results"))?;
    let made = make(&facts, &reports)?;
    let before = read(&page()).map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")).unwrap_or_default();
    if check {
        if before != made {
            return Err("docs/DEVICES.md is out of date: run `cargo xtask matrix`".into());
        }
        return Ok(());
    }
    if before != made {
        write(&page(), &made)?;
        println!("Wrote docs/DEVICES.md: {} devices, {} with results", facts.len(), reports.len());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Hardware,
    Used,
    Emulator,
    Fails,
    Expected,
    Unsupported,
}

impl Status {
    fn words(self) -> &'static str {
        match self {
            Status::Hardware => "Verified on hardware",
            Status::Used => "Battle-tested",
            Status::Emulator => "Verified on emulator",
            Status::Fails => "Fails tests",
            Status::Expected => "Testers wanted",
            Status::Unsupported => "Not supported",
        }
    }
}

fn status(facts: &Facts, report: Option<&Report>) -> Status {
    match report {
        _ if facts.unsupported.is_some() => Status::Unsupported,
        None if facts.used => Status::Used,
        None => Status::Expected,
        Some(r) if r.right < r.pictures => Status::Fails,
        Some(r) if r.hardware => Status::Hardware,
        Some(_) => Status::Emulator,
    }
}

const ANDROID: [(u32, &str); 16] = [
    (21, "5.0"),
    (22, "5.1"),
    (23, "6.0"),
    (24, "7.0"),
    (25, "7.1"),
    (26, "8.0"),
    (27, "8.1"),
    (28, "9"),
    (29, "10"),
    (30, "11"),
    (31, "12"),
    (32, "12L"),
    (33, "13"),
    (34, "14"),
    (35, "15"),
    (36, "16"),
];

fn android(api: u32) -> String {
    ANDROID.iter().find(|a| a.0 == api).map_or(format!("API {api}"), |a| a.1.to_string())
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn make(facts: &BTreeMap<String, Facts>, reports: &BTreeMap<String, Report>) -> Res<String> {
    for id in reports.keys() {
        if !facts.contains_key(id) {
            return Err(format!("devices/results/{id}.toml has no devices/{id}.toml describing the device"));
        }
    }
    for (id, f) in facts {
        if f.kind != "emulator" && f.sources.is_empty() {
            return Err(format!("devices/{id}.toml says things about real hardware without a source"));
        }
        if f.api.len() > 2 || f.api.iter().any(|a| *a < 21) {
            return Err(format!(
                "devices/{id}.toml: api is the first and last Android API level, such as [29, 34]"
            ));
        }
    }

    let mut rows: Vec<(&String, &Facts, Option<&Report>, Status)> = (facts.iter())
        .map(|(id, f)| {
            let r = reports.get(id);
            (id, f, r, status(f, r))
        })
        .collect();
    // Real devices first, by how far they are known to work; then the emulators, oldest first.
    let emulated = |f: &Facts| f.kind == "emulator";
    rows.sort_by(|a, b| {
        let key = |r: &(&String, &Facts, Option<&Report>, Status)| {
            let f = r.1;
            (emulated(f), r.3, if emulated(f) { f.api.first().copied() } else { None }, title(f))
        };
        key(a).cmp(&key(b))
    });

    let mut s = String::new();
    let out = &mut s;
    let _ = writeln!(
        out,
        "# Devices\n\n\
         <!-- Made by `cargo xtask matrix` from devices/*.toml and devices/results/*.toml. \
         Edit those, not this page. -->\n\n\
         Tvio runs on Android TV and Google TV from Android 5.0 (API 21), on any processor that \
         Android TV uses. This page says how far that has been checked, device by device. \
         [devices/README.md](../devices/README.md) says how to add yours.\n\n\
         - **Verified on hardware**: `cargo xtask tv report` ran on the device itself and every \
         picture came out right.\n\
         - **Battle-tested**: somebody uses Tvio on it as their own television. No report has run \
         there yet, so nothing has been measured.\n\
         - **Verified on emulator**: the same as on hardware, on Google's Android TV emulator. That checks Tvio \
         against that version of Android, but says nothing about a real chip's speed.\n\
         - **Testers wanted**: going by its published specifications, nothing stands in the \
         way, but nobody has told us yet. Have one? \
         [Tell us how it goes](https://github.com/Mansour-J/tvio/issues/new).\n\
         - **Fails tests**: a report found pictures that came out wrong.\n\
         - **Not supported**: Tvio cannot run there, for the reason given.\n"
    );
    let mut heading = None;
    for (id, f, r, st) in &rows {
        if heading != Some(emulated(f)) {
            heading = Some(emulated(f));
            let _ = match emulated(f) {
                false => writeln!(
                    out,
                    "## Devices\n\n\
                     | Device | Status | Android | Processor | Graphics | Memory |\n\
                     |---|---|---|---|---|---|"
                ),
                true => writeln!(
                    out,
                    "\n## Emulators\n\n\
                     | Emulator | Status | Android | Processor | Graphics | Memory |\n\
                     |---|---|---|---|---|---|"
                ),
            };
        }
        let versions = match (f.api.first(), f.api.last()) {
            (Some(a), Some(b)) if a != b => format!("{} to {}", android(*a), android(*b)),
            (Some(a), _) => android(*a),
            _ if f.unsupported.is_some() => String::new(),
            _ => "not published".into(),
        };
        let status = match r {
            Some(r) if *st != Status::Unsupported => format!("{}, {}", st.words(), r.tested),
            _ => st.words().to_string(),
        };
        let _ = writeln!(
            out,
            "| [{}](#{id}) | {status} | {versions} | {} | {} | {} |",
            cell(&title(f)),
            cell(f.processor.as_deref().unwrap_or("")),
            cell(f.graphics.as_deref().unwrap_or("")),
            cell(f.memory.as_deref().unwrap_or("")),
        );
    }

    let _ = writeln!(out, "\n## By Android version\n");
    let _ = writeln!(out, "| Android | API | Status |");
    let _ = writeln!(out, "|---|---|---|");
    for (api, name) in ANDROID {
        let at: Vec<(&String, &Report)> = reports.iter().filter(|(_, r)| r.api == api).collect();
        let good = |hardware: bool| {
            let ids = at.iter().filter(|(_, r)| r.hardware == hardware && r.right == r.pictures);
            ids.map(|(i, _)| format!("[{i}](#{i})")).collect::<Vec<_>>().join(", ")
        };
        let (on_hardware, on_emulator) = (good(true), good(false));
        let status = if !on_hardware.is_empty() {
            format!("Verified on hardware: {on_hardware}")
        } else if !on_emulator.is_empty() {
            format!("Verified on emulator: {on_emulator}")
        } else if at.iter().any(|(_, r)| r.right < r.pictures) {
            "Fails tests".to_string()
        } else if api <= 22 {
            "Untested. Today's emulator cannot start Google's Android 5 TV images, so this needs a real device"
                .to_string()
        } else {
            "Testers wanted".to_string()
        };
        let _ = writeln!(out, "| {name} | {api} | {status} |");
    }

    let _ = writeln!(out, "\n## Details\n");
    for (id, f, r, st) in &rows {
        let _ = writeln!(out, "### {id}\n\n**{}**: {}.", title(f), st.words());
        let released = f.released.map(|y| format!(", {y}")).unwrap_or_default();
        let _ = writeln!(out, "{}{released}. {}.\n", capital(&f.kind), f.system.trim_end_matches('.'));
        if let Some(why) = &f.unsupported {
            let _ = writeln!(out, "Not supported: {why}\n");
        }
        for note in &f.notes {
            let _ = writeln!(out, "- {note}");
        }
        if !f.notes.is_empty() {
            let _ = writeln!(out);
        }
        if let Some(r) = r {
            let place = if r.hardware { "the device" } else { "the emulator" };
            let _ = writeln!(
                out,
                "Report of {} on {place}, Tvio {}: {} ({}), Android {} ({}), {}.\n\n\
                 - Pictures: {} of {} right\n\
                 - Graphics: {}\n\
                 - Cold start: {} ms; memory: {} MB; left alone: {} frames, {} ms of processor a minute",
                r.tested,
                r.tvio,
                r.model,
                r.abi,
                r.android,
                r.api,
                r.screen,
                r.right,
                r.pictures,
                r.gpu,
                r.cold_start_ms,
                r.memory_mb,
                r.idle_frames,
                r.idle_ms_per_minute,
            );
            for m in &r.moving {
                let _ = writeln!(
                    out,
                    "- {}: {} frames, {} late; at most {} ms of processor time for one frame",
                    capital(&m.what),
                    m.frames,
                    m.late,
                    m.worst_ms
                );
            }
            if !r.hardware {
                let _ = writeln!(
                    out,
                    "\nAn emulator's times and late frames depend on the computer running it, and on \
                     what else that computer is doing."
                );
            }
            let _ = writeln!(out);
        }
        if !f.sources.is_empty() {
            let links: Vec<String> =
                (f.sources.iter().enumerate()).map(|(i, u)| format!("[{}]({u})", i + 1)).collect();
            let _ = writeln!(out, "Sources: {}\n", links.join(", "));
        }
    }
    Ok(s.trim_end().to_string() + "\n")
}

/// The maker and the name, without saying the maker twice, as in "Google Google TV Streamer".
fn title(f: &Facts) -> String {
    let first = f.maker.split_whitespace().next().unwrap_or_default();
    if f.name.starts_with(first) { f.name.clone() } else { format!("{} {}", f.maker, f.name) }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_444), (2025, 12, 22));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }

    fn facts(sources: &[&str], unsupported: Option<&str>) -> Facts {
        Facts {
            used: false,
            name: "Box".into(),
            maker: "Maker".into(),
            kind: "box".into(),
            released: None,
            system: "Android 12".into(),
            api: vec![31],
            processor: None,
            graphics: None,
            memory: None,
            unsupported: unsupported.map(String::from),
            notes: Vec::new(),
            sources: sources.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn report(hardware: bool, right: usize) -> Report {
        Report {
            tested: "2026-01-01".into(),
            tvio: "0.1.0".into(),
            hardware,
            model: "m".into(),
            android: "12".into(),
            api: 31,
            abi: "arm64-v8a".into(),
            gpu: "g".into(),
            screen: "1920x1080, 60 Hz".into(),
            pictures: 23,
            right,
            cold_start_ms: 1,
            memory_mb: 1,
            idle_frames: 0,
            idle_ms_per_minute: 0,
            moving: Vec::new(),
        }
    }

    #[test]
    fn statuses_stay_apart() {
        let f = facts(&["https://example.com"], None);
        assert!(status(&f, None) == Status::Expected);
        assert!(status(&f, Some(&report(false, 23))) == Status::Emulator);
        // Being used counts until a report says more, for better or worse.
        let used = Facts { used: true, ..facts(&["x"], None) };
        assert!(status(&used, None) == Status::Used);
        assert!(status(&used, Some(&report(true, 23))) == Status::Hardware);
        assert!(status(&used, Some(&report(true, 22))) == Status::Fails);
        assert!(status(&f, Some(&report(true, 23))) == Status::Hardware);
        assert!(status(&f, Some(&report(true, 22))) == Status::Fails);
        let gone = facts(&["https://example.com"], Some("no Android"));
        assert!(status(&gone, Some(&report(true, 23))) == Status::Unsupported);
    }

    #[test]
    fn hardware_needs_a_source() {
        let mut all = BTreeMap::new();
        all.insert("box".to_string(), facts(&[], None));
        assert!(make(&all, &BTreeMap::new()).is_err());
        all.insert("box".to_string(), facts(&["https://example.com"], None));
        let page = make(&all, &BTreeMap::new()).unwrap();
        assert!(page.contains("| [Maker Box](#box) | Testers wanted | 12 |"));
        assert!(page.contains("## Devices"));
        assert!(!page.contains("## Emulators"));
        assert!(page.contains("| 5.0 | 21 | Untested."));
    }

    #[test]
    fn results_need_a_description() {
        let mut reports = BTreeMap::new();
        reports.insert("box".to_string(), report(true, 23));
        assert!(make(&BTreeMap::new(), &reports).is_err());
    }
}
