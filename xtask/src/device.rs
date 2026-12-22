//! A television, stick, box or emulator reached through adb.

use crate::apk::{ABIS, Abi};
use crate::emulator;
use crate::tools::{Res, Run, Sdk};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Device {
    adb: PathBuf,
    pub serial: String,
}

struct Listed {
    serial: String,
    state: String,
    model: String,
}

fn listed(adb: &Path) -> Res<Vec<Listed>> {
    let text = Command::new(adb).args(["devices", "-l"]).read()?;
    let line = |l: &str| {
        let mut words = l.split_whitespace();
        let (serial, state) = (words.next()?.to_string(), words.next()?.to_string());
        let model = words.find_map(|w| w.strip_prefix("model:")).unwrap_or("?").replace('_', " ");
        Some(Listed { serial, state, model })
    };
    Ok(text.lines().skip(1).filter_map(line).collect())
}

fn describe(all: &[Listed]) -> String {
    all.iter().map(|d| format!("  {:<24} {:<14} {}\n", d.serial, d.state, d.model)).collect()
}

/// Prints everything that is connected, ready or not.
pub fn list() -> Res {
    let all = listed(&Sdk::adb())?;
    if all.is_empty() {
        println!("Nothing is connected. See docs/TESTING.md, or start an emulator: cargo xtask emu 34");
    }
    print!("{}", describe(&all));
    if all.iter().any(|d| d.state == "unauthorized") {
        println!("Unauthorized: look at the television and allow this computer.");
    }
    Ok(())
}

impl Device {
    /// Runs `work`, then switches back on any accessibility service that it switched off.
    /// Android turns an app's services off whenever the app is force-stopped, which
    /// measuring cold starts has to do; Tvio's Home button service is one of them.
    pub fn keeping_services<T>(&self, work: impl FnOnce() -> Res<T>) -> Res<T> {
        let read = || self.shell("settings get secure enabled_accessibility_services");
        let before = read()?.trim().to_string();
        let result = work();
        if before != "null" && !before.is_empty() && read()?.trim() != before {
            self.shell(&format!("settings put secure enabled_accessibility_services '{before}'"))?;
            println!("Switched back on the accessibility services that force-stopping turned off.");
        }
        result
    }

    /// Everything that is connected and ready.
    pub fn all() -> Res<Vec<Device>> {
        let adb = Sdk::adb();
        let ready = listed(&adb)?.into_iter().filter(|d| d.state == "device");
        Ok(ready.map(|d| Device { adb: adb.clone(), serial: d.serial }).collect())
    }

    /// The one asked for, or else the only one there is. A two-digit name means the
    /// emulator with that version of Android.
    pub fn pick(wanted: Option<String>) -> Res<Device> {
        let adb = Sdk::adb();
        let all = listed(&adb)?;
        let wanted = wanted.or_else(|| std::env::var("ANDROID_SERIAL").ok());
        let wanted = wanted.map(|w| w.parse().map_or(w, emulator::serial));
        let found: Vec<&Listed> =
            all.iter().filter(|d| wanted.as_ref().is_none_or(|w| *w == d.serial)).collect();
        match found[..] {
            [d] if d.state == "device" => Ok(Device { adb, serial: d.serial.clone() }),
            [d] if d.state == "unauthorized" => {
                Err("look at the television and allow this computer, then try again".into())
            }
            [d] => Err(format!("{} is {}", d.serial, d.state)),
            [] => Err(match wanted {
                Some(w) => format!("{w} is not connected. Connected now:\n{}", describe(&all)),
                None => "nothing is connected; see `cargo xtask devices`".into(),
            }),
            _ => Err(format!("choose one with -s <name>:\n{}", describe(&all))),
        }
    }

    pub fn adb(&self, args: &[&str]) -> Command {
        let mut c = Command::new(&self.adb);
        c.args(["-s", &self.serial]).args(args);
        c
    }

    /// Runs a command on the device and returns what it printed.
    pub fn shell(&self, line: &str) -> Res<String> {
        self.adb(&["shell", line]).read().map(|s| s.replace('\r', ""))
    }

    pub fn property(&self, name: &str) -> Res<String> {
        Ok(self.shell(&format!("getprop {name}"))?.trim().to_string())
    }

    pub fn api(&self) -> Res<u32> {
        self.property("ro.build.version.sdk")?.parse().map_err(|_| "odd Android version".into())
    }

    /// The kind of code the device likes best, out of those we build.
    pub fn abi(&self) -> Res<&'static Abi> {
        let theirs = self.property("ro.product.cpu.abilist")?;
        let best = theirs.split(',').find_map(|t| ABIS.iter().find(|a| a.name == t));
        best.ok_or_else(|| format!("no build for this kind of processor: {theirs}"))
    }

    pub fn awake(&self) -> Res<bool> {
        Ok(self.shell("dumpsys power | grep -m1 mWakefulness=")?.contains("Awake"))
    }

    /// Whether this is an emulator rather than a real device.
    pub fn emulated(&self) -> Res<bool> {
        Ok(self.serial.starts_with("emulator-")
            || self.property("ro.kernel.qemu")? == "1"
            || self.property("ro.boot.qemu")? == "1"
            || matches!(self.property("ro.hardware")?.as_str(), "ranchu" | "goldfish"))
    }

    /// Stops an app completely, so that its next start is a cold one. Something else comes to
    /// the front first: before Android 10, stopping the app on top makes the system start it
    /// again at once, and the next start would not be cold at all.
    pub fn stop(&self, package: &str) -> Res {
        self.shell("am start -W -a android.settings.SETTINGS")?;
        self.shell(&format!("am force-stop {package}")).map(drop)
    }

    /// The processes of an app. One app may be several, named app:something.
    pub fn pids(&self, package: &str) -> Res<Vec<u32>> {
        let mut text = self.shell("ps -A -o PID,NAME")?;
        let modern = text.lines().next().is_some_and(|l| l.split_whitespace().eq(["PID", "NAME"]));
        if !modern {
            // Before Android 7 `ps` lists every process anyway, with the name last.
            text = self.shell("ps")?;
        }
        let ours =
            |name: &str| name == package || name.strip_prefix(package).is_some_and(|r| r.starts_with(':'));
        let pid = |line: &str| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let pid = if modern { words.first() } else { words.get(1) }?;
            ours(words.last()?).then(|| pid.parse().ok()).flatten()
        };
        Ok(text.lines().skip(1).filter_map(pid).collect())
    }

    /// Processor time a running app has used so far, in milliseconds.
    pub fn busy(&self, package: &str) -> Res<f32> {
        let pids = self.pids(package)?;
        let reads: Vec<String> = pids.iter().map(|p| format!("cat /proc/{p}/stat;")).collect();
        let stats = if pids.is_empty() { String::new() } else { self.shell(&reads.join(" "))? };
        let ticks = |line: &str| -> Option<f32> {
            // The name, in brackets, may itself contain spaces.
            let fields: Vec<&str> = line.rsplit(')').next()?.split_whitespace().collect();
            Some(fields.get(11)?.parse::<f32>().ok()? + fields.get(12)?.parse::<f32>().ok()?)
        };
        let all: Vec<f32> = stats.lines().filter_map(ticks).collect();
        if all.is_empty() {
            return Err(format!("{package} is not running"));
        }
        // The system counts in hundredths of a second.
        Ok(all.iter().sum::<f32>() * 10.0)
    }

    /// Memory an app is responsible for, in megabytes, over all of its processes.
    pub fn memory(&self, package: &str) -> Res<f32> {
        let text = self.shell(&format!("dumpsys meminfo --package {package}"))?;
        let total = |l: &str| l.strip_prefix("TOTAL")?.split_whitespace().find_map(|w| w.parse::<f32>().ok());
        let all: Vec<f32> = text
            .split("** MEMINFO in pid")
            .skip(1)
            .filter_map(|process| process.lines().map(str::trim).find_map(total))
            .collect();
        if all.is_empty() {
            Err("cannot read the memory use".into())
        } else {
            Ok(all.iter().sum::<f32>() / 1024.0)
        }
    }

    /// What the screen shows, as a PNG file.
    pub fn screenshot(&self, to: &Path) -> Res {
        let c = self.adb(&["exec-out", "screencap", "-p"]).output();
        match c {
            Ok(out) if out.status.success() && out.stdout.starts_with(b"\x89PNG") => {
                crate::tools::write(to, out.stdout)
            }
            Ok(out) => Err(format!("cannot take a screenshot: {}", String::from_utf8_lossy(&out.stderr))),
            Err(e) => Err(format!("cannot take a screenshot: {e}")),
        }
    }

    pub fn install(&self, apk: &Path) -> Res {
        self.adb(&["install", "-r"]).arg(apk).read().map(drop).map_err(|e| {
            if e.contains("UPDATE_INCOMPATIBLE") {
                return "the copy on the device was signed with another key. Remove it first, which \
                        also deletes its settings: cargo xtask tv remove"
                    .into();
            }
            e
        })
    }
}
