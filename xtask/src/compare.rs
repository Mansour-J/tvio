//! Measures any launcher, not just Tvio, using only what Android itself reports. The same
//! buttons are held for the same time, on a remote the device cannot tell from a real one.

use crate::device::Device;
use crate::tools::Res;
use std::io::Write;
use std::process::{Child, ChildStdin, Stdio};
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
        let api = d.api()?;
        if api < 31 {
            return Err(format!("this needs Android 12 or later; the device has API {api}"));
        }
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
}

impl Drop for Remote {
    fn drop(&mut self) {
        let _ = self.tool.kill();
        let _ = self.tool.wait();
    }
}

pub struct Score {
    pub package: String,
    starts: Vec<u32>,
    /// Pictures shown while a button was held, and how many refreshes went by without one.
    shown: u32,
    skipped: u32,
    /// Processor milliseconds used for each second of movement.
    busy: f32,
    idle: f32,
    memory: f32,
}

/// Seconds a button is held in total, once warmed up.
const HELD: f32 = 8.0;

pub fn measure(d: &Device, package: &str) -> Res<Score> {
    let find = |category: &str| {
        let line = format!(
            "cmd package resolve-activity --brief -a android.intent.action.MAIN -c {category} {package}"
        );
        let said = d.shell(&line).ok()?;
        said.lines().last().map(str::trim).filter(|l| l.contains('/')).map(String::from)
    };
    let screen = find("android.intent.category.HOME")
        .or_else(|| find("android.intent.category.LEANBACK_LAUNCHER"))
        .ok_or_else(|| format!("{package} is not installed, or has no home screen"))?;
    let open = || -> Res<u32> {
        let said = d.shell(&format!("am start -W -n {screen}"))?;
        let time = said.lines().find_map(|l| l.trim().strip_prefix("TotalTime: ")?.parse().ok());
        time.ok_or_else(|| format!("{package} did not open:\n{said}"))
    };
    let close = || d.stop(package).map(|_| pause(1500));

    // Overnight, Android compiles what it has seen an app use. Having that done now is fair
    // to an app that has only just been installed.
    let said = d.shell(&format!("cmd package compile -r bg-dexopt -f {package}"))?;
    if !said.contains("Success") {
        println!(
            "{package} could not be compiled beforehand, so it may do better in daily use: {}",
            said.trim()
        );
    }

    let mut starts = Vec::new();
    for _ in 0..5 {
        close()?;
        starts.push(open()?);
        pause(1500);
    }
    starts.sort();

    let mut remote = Remote::new(d)?;
    let period = 1000.0 / refresh_rate(d)?;
    let round = |remote: &mut Remote| -> Res {
        // Down first, so that every launcher gets off its top bar or banner.
        for b in [Button::Down, Button::Right, Button::Left, Button::Up] {
            remote.hold(b, 1000)?;
        }
        Ok(())
    };
    // Once for practice: artwork loaded now stays loaded, as in daily use.
    round(&mut remote)?;
    d.shell("dumpsys SurfaceFlinger --timestats -disable -clear -enable")?;
    let before = d.busy(package)?;
    round(&mut remote)?;
    round(&mut remote)?;
    let busy = (d.busy(package)? - before) / HELD;
    let stats = d.shell("dumpsys SurfaceFlinger --timestats -dump")?;
    d.shell("dumpsys SurfaceFlinger --timestats -disable")?;
    let (shown, skipped) = frames(&stats, package, period);

    pause(5000);
    let before = d.busy(package)?;
    pause(10_000);
    let idle = (d.busy(package)? - before) * 6.0;
    let memory = d.memory(package)?;
    Ok(Score { package: package.into(), starts, shown, skipped, busy, idle, memory })
}

fn refresh_rate(d: &Device) -> Res<f32> {
    let text = d.shell("dumpsys display | grep -m1 -o 'fps=[0-9.]*'")?;
    let rate = text.lines().find_map(|l| l.trim().strip_prefix("fps=")?.parse().ok());
    Ok(rate.unwrap_or(60.0))
}

/// Counts what one app showed, from the system's record of the time between pictures.
fn frames(stats: &str, package: &str, period: f32) -> (u32, u32) {
    let (mut shown, mut skipped) = (0, 0);
    // Each layer's report starts with its name; one app may have several.
    for layer in stats.split("layerName = ").skip(1) {
        if !layer.lines().next().is_some_and(|name| name.contains(package)) {
            continue;
        }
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

pub fn print(scores: &[Score]) {
    println!(
        "\n{:<38} {:>9} {:>11} {:>13} {:>12} {:>9}",
        "", "opens in", "smoothness", "when moving", "when idle", "memory"
    );
    for s in scores {
        let smooth = 100.0 * s.shown as f32 / (s.shown + s.skipped).max(1) as f32;
        println!(
            "{:<38} {:>6} ms {:>9.1} % {:>8.0} ms/s {:>7.0} ms/m {:>6.0} MB",
            s.package,
            s.starts[s.starts.len() / 2],
            smooth,
            s.busy,
            s.idle,
            s.memory
        );
    }
    println!(
        "\nOpens in: until the first picture, from nothing, middle of five; some apps are still empty then.\n\
         Smoothness: share of screen refreshes that had a new picture ready while a button was held.\n\
         Moving, idle: processor time used, for each second or each minute."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_one_app_and_skips_rests() {
        let layer = |name: &str, buckets: &str| {
            format!(
                "layerName = {name}\ntotalFrames = 9\npresent2present histogram is as below:\n{buckets}\ndesired2present histogram is as below:\n0ms=5\n"
            )
        };
        let text = [
            layer("a.launcher/a.Home#12", "0ms=0 16ms=90 17ms=6 33ms=3 50ms=1 900ms=2"),
            layer("another.app/x#3", "33ms=50"),
        ]
        .concat();
        assert_eq!(frames(&text, "a.launcher", 16.67), (100, 5));
        assert_eq!(frames("nothing", "a.launcher", 16.67), (0, 0));
    }
}
