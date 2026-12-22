//! Television emulators. They live inside the project, so they never mix with your own.

use crate::device::Device;
use crate::tools::{Res, Run, Sdk, root, write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const KINDS: [&str; 4] = ["google-tv", "android-tv", "google-tv-ps16k", "android-tv-ps16k"];

fn port(api: u32) -> u32 {
    5600 + 2 * api.saturating_sub(20).min(40)
}

/// The name adb knows an emulator by.
pub fn serial(api: u32) -> String {
    format!("emulator-{}", port(api))
}

/// The system image to use: its folder below the SDK, and what kind it is.
fn image(sdk: &Sdk, api: u32) -> Option<(String, &'static str, String)> {
    KINDS.iter().find_map(|kind| {
        let folder = format!("system-images/android-{api}/{kind}");
        let abi = std::fs::read_dir(sdk.home.join(&folder)).ok()?.next()?.ok()?;
        let abi = abi.file_name().to_string_lossy().into_owned();
        Some((format!("{folder}/{abi}/"), *kind, abi))
    })
}

/// Switches off every emulator that `start` started, and no others.
pub fn stop() -> Res {
    let mut stopped = 0;
    for d in Device::all()? {
        let ours = (20..=60).any(|api| serial(api) == d.serial);
        // Somebody else's emulator could be using the same number.
        if ours && d.adb(&["emu", "avd", "name"]).read()?.starts_with("tvio-") {
            d.adb(&["emu", "kill"]).read()?;
            println!("Stopped {}", d.serial);
            stopped += 1;
        }
    }
    if stopped == 0 {
        println!("None of Tvio's emulators is running.");
    }
    Ok(())
}

/// Starts an emulator, setting it up on first use, and waits until it is ready.
pub fn start(api: u32, windowed: bool) -> Res {
    let sdk = Sdk::find()?;
    let (folder, kind, abi) = image(&sdk, api).ok_or_else(|| {
        format!(
            "no television image for Android API {api}. See what there is with `sdkmanager --list`, \
             then for example: sdkmanager \"system-images;android-{api};google-tv;x86\""
        )
    })?;
    // Today's emulator only starts "ranchu" kernels; Google's oldest TV images have none.
    let kernels = std::fs::read_dir(sdk.home.join(&folder)).map_err(|e| e.to_string())?;
    if !kernels.flatten().any(|f| f.file_name().to_string_lossy().starts_with("kernel-ranchu")) {
        return Err(format!(
            "the image for Android API {api} is too old for today's emulator. \
             Google's Android TV images start working at API 23"
        ));
    }
    let home = root().join("target/avd");
    let name = format!("tvio-{api}");
    let device: PathBuf = home.join(format!("{name}.avd"));
    // Written every time: it only says where the device is, and a cache that keeps
    // folders but not files (as CI's does) would otherwise leave a device nobody can find.
    let ini = format!("path={}\ntarget=android-{api}\n", device.display());
    write(&home.join(format!("{name}.ini")), ini)?;
    if !device.join("config.ini").exists() {
        let config = [
            ("abi.type", abi.as_str()),
            ("disk.dataPartition.size", "2G"),
            ("hw.cpu.arch", &abi),
            ("hw.cpu.ncore", "4"),
            ("hw.dPad", "yes"),
            ("hw.gpu.enabled", "yes"),
            ("hw.keyboard", "yes"),
            ("hw.lcd.density", "320"),
            ("hw.lcd.height", "1080"),
            ("hw.lcd.width", "1920"),
            ("hw.mainKeys", "yes"),
            ("hw.ramSize", "2048"),
            ("image.sysdir.1", &folder),
            ("tag.id", kind),
        ];
        let lines: String = config.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        write(&device.join("config.ini"), lines)?;
    }
    // The emulator gives Android this computer's adb key as it starts. On a computer that
    // has never run adb there is no key until its server first starts, and an emulator
    // started without one refuses adb ("unauthorized"), as happens on a fresh CI machine.
    Command::new(Sdk::adb()).arg("start-server").read()?;
    let log = home.join(format!("{name}.log"));
    let output = || std::fs::File::create(&log).map_err(|e| e.to_string());
    let mut c = Command::new(sdk.home.join("emulator").join("emulator"));
    // A computer without a graphics card, such as CI's, draws with the processor instead:
    // TVIO_EMULATOR_GPU=swiftshader_indirect.
    let gpu = std::env::var("TVIO_EMULATOR_GPU").unwrap_or_else(|_| "host".into());
    c.args(["-avd", &name, "-port", &port(api).to_string(), "-gpu", &gpu]);
    c.args(["-no-snapshot", "-no-audio", "-no-boot-anim"]);
    if !windowed {
        c.arg("-no-window");
    }
    c.env("ANDROID_AVD_HOME", &home).env("ANDROID_HOME", &sdk.home);
    let mut running = c
        .stdin(Stdio::null())
        .stdout(output()?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the emulator: {e}"))?;
    println!("Starting Android API {api}; its messages go to {}", log.display());
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(300) {
        if let Ok(Some(_)) = running.try_wait() {
            return Err(format!("the emulator stopped; see {}", log.display()));
        }
        std::thread::sleep(Duration::from_secs(1));
        let up = Device::pick(Some(serial(api))).and_then(|d| d.property("sys.boot_completed"));
        if up.is_ok_and(|v| v == "1") {
            println!("Ready after {:.0} s: {}", began.elapsed().as_secs_f32(), serial(api));
            return Ok(());
        }
    }
    Err("the emulator is still not ready after five minutes".into())
}
