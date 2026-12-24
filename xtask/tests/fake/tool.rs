//! One program that stands in for every tool the developer commands run. It is copied under
//! each tool's name, and does just enough of that tool's work for the next step to go on.
//!
//! `TVIO_FAKE` names a folder with the made-up television's state, the log of every call,
//! and `rules`, where a test makes a tool fail or say something else.

mod tv;

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::exit;
use tv::{Page, Tv};

fn main() {
    let exe = std::env::current_exe().expect("its own name");
    let tool = exe.file_stem().unwrap_or_default().to_string_lossy().replace("lint-fake", "lint");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(std::env::var_os("TVIO_FAKE").expect("TVIO_FAKE is set"));
    let call = format!("{tool} {}", args.join(" ")).replace('\n', " ");
    let mut log = OpenOptions::new().create(true).append(true).open(dir.join("calls")).expect("log");
    log.write_all(format!("{call}\n").as_bytes()).expect("logged");
    drop(log);

    // text in the call | exit code | how many times, 0 for always, after how many | what to say
    let rules = std::fs::read_to_string(dir.join("rules")).unwrap_or_default();
    for (n, rule) in rules.lines().enumerate() {
        let part: Vec<&str> = rule.splitn(4, '|').collect();
        let (times, after) = part[2].split_once('+').expect("two counts");
        let (times, after): (u32, u32) = (times.parse().expect("times"), after.parse().expect("after"));
        let turn = || (0..after + times).find(|i| claim(&dir.join(format!("used-{n}-{i}"))));
        let left = || turn().is_some_and(|i| i >= after);
        if call.contains(part[0]) && (times == 0 || left()) {
            let code = part[1].parse().expect("an exit code");
            let text = part[3].replace("\\n", "\n");
            if code == 0 {
                println!("{text}")
            } else {
                eprintln!("{text}")
            }
            exit(code);
        }
    }
    let after = |name: &str| args.iter().position(|a| a == name).map(|i| PathBuf::from(&args[i + 1]));
    match tool.as_str() {
        "adb" => adb(&args, &dir),
        "cargo" if args[0] == "build" => built(&args),
        "aapt2" => {
            put(&after("-o").expect("an output"), b"zip");
            if let Some(java) = after("--java") {
                put(&java.join("app/R.java"), b"class R {}");
            }
        }
        "jar" => put(Path::new("res/values/x.txt"), b"unpacked"),
        "javac" if args.iter().any(|a| a == "-version") => println!("javac 21"),
        "javac" => put(&after("-d").expect("a folder").join("A.class"), b"class"),
        "java" => {
            if let Some(dex) = after("--output") {
                put(&dex.join("classes.dex"), b"dex");
            }
            if let Some(bundle) = args.iter().find_map(|a| a.strip_prefix("--output=")) {
                put(Path::new(bundle), b"bundle");
            }
            if let Some(apk) = after("--out") {
                put(&apk, b"signed");
            }
        }
        "jarsigner" => put(&after("-signedjar").expect("an output"), b"signed"),
        "keytool" => put(&after("-keystore").expect("a file"), b"key"),
        // Keeps what it is sent, so that a test can count the pictures.
        "ffmpeg" => {
            let mut film = Vec::new();
            let out = args.last().expect("an output");
            if out == "-" {
                // Asked to unpack a picture; `-s` says how large.
                let size = &args[args.iter().position(|a| a == "-s").expect("a size") + 1];
                let (w, h) = size.split_once('x').expect("two numbers");
                let bytes = 4 * w.parse::<usize>().expect("wide") * h.parse::<usize>().expect("high");
                std::io::stdout().write_all(&vec![90; bytes]).expect("a picture");
                return;
            }
            std::io::stdin().read_to_end(&mut film).expect("a film");
            put(Path::new(out), &film);
        }
        "curl" => put(&after("-o").expect("a file"), b"made-up launcher"),
        "rustc" => println!("rustc 1.99.0"),
        "rustup" => println!("x86_64-linux-android"),
        // Long enough for the command to see that it runs.
        "emulator" => std::thread::sleep(std::time::Duration::from_secs(2)),
        _ => {}
    }
}

/// Whether this is the first to ask for something.
fn claim(marker: &Path) -> bool {
    OpenOptions::new().write(true).create_new(true).open(marker).is_ok()
}

fn put(path: &Path, data: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder is made");
    std::fs::write(path, data).expect("file is written");
}

/// A native library with one part to load, laid out as `align` says.
fn library(align: u64) -> Vec<u8> {
    let mut elf = vec![0u8; 64 + 56];
    elf[..5].copy_from_slice(b"\x7fELF\x02");
    elf[32] = 64; // where the table is
    elf[54] = 56; // the size of an entry
    elf[56] = 1; // how many
    elf[64] = 1; // a part to load
    elf[64 + 48..].copy_from_slice(&align.to_le_bytes());
    elf
}

fn built(args: &[String]) {
    let root = PathBuf::from(std::env::var_os("TVIO_ROOT").expect("TVIO_ROOT is set"));
    let profile = &args[2];
    let align = std::env::var("FAKE_ALIGN").map_or(16384, |a| a.parse().expect("a number"));
    for (i, _) in args.iter().enumerate().filter(|(_, a)| *a == "--target") {
        let folder = root.join("target").join(&args[i + 1]).join(profile);
        put(&folder.join("libtvio.so"), &library(align));
        put(&folder.join("tvio-probe"), b"probe");
    }
}

fn adb(args: &[String], dir: &Path) {
    let args = if args[0] == "-s" { &args[2..] } else { args };
    let word = |i: usize| args.get(i).map_or("", String::as_str);
    let mut tv = Tv::load(dir);
    match word(0) {
        "version" => println!("Android Debug Bridge version 1.0.41\nmore"),
        "devices" => print!("List of devices attached\n{}", tv.devices),
        "forward" if word(1) != "--remove" => println!("{}", tv.port),
        "emu" if word(1) == "avd" => println!("tvio-34\nOK"),
        "exec-out" => std::io::stdout().write_all(b"\x89PNG made up").expect("a picture"),
        "shell" if word(1) == "uinput" => {
            let mut all = String::new();
            let _ = std::io::stdin().read_to_string(&mut all);
        }
        "shell" => {
            shell(word(1), &mut tv);
            tv.save(dir);
        }
        _ => {}
    }
}

fn shell(line: &str, tv: &mut Tv) {
    let words: Vec<&str> = line.split_whitespace().collect();
    let last = words.last().copied().unwrap_or("");
    let has = |what: &str| line.contains(what);
    if let Some(name) = line.strip_prefix("getprop ") {
        println!("{}\r", tv.props.get(name).map_or("", String::as_str));
    } else if has("dumpsys power") {
        println!("  mWakefulness={}", if tv.awake { "Awake" } else { "Asleep" });
    } else if has("KEYCODE_WAKEUP") {
        tv.awake = true;
    } else if has("enabled_accessibility_services") {
        match words[1] {
            "get" => println!("{}", tv.services),
            "put" => tv.services = last.trim_matches('\'').into(),
            _ => tv.services = "null".into(),
        }
    } else if has("resolve-activity") {
        println!("priority=0");
        match last {
            "android.intent.category.HOME" => println!("{}", tv.home),
            app => println!("{app}/.Home"),
        }
    } else if has("pm set-home-activity") {
        if !tv.stubborn {
            tv.home = last.into();
        }
    } else if has("am start") {
        tv.front = if has("SETTINGS") { "com.android.settings/.Main" } else { last }.into();
        println!("Status: ok\nTotalTime: 321\nComplete");
    } else if has("am force-stop") {
        // Android switches off the services of an app that is stopped.
        let theirs = format!("{last}/");
        let kept: Vec<&str> = tv.services.split(':').filter(|s| !s.starts_with(&theirs)).collect();
        tv.services = if kept.is_empty() { "null".into() } else { kept.join(":") };
    } else if has("topResumedActivity") {
        let page = page(tv).filter(|p| !p.home);
        let front = page.map_or(tv.front.clone(), |p| format!("{}/.Welcome", p.app));
        println!("  topResumedActivity=ActivityRecord{{1f u0 {front} t5}}");
    } else if has("uiautomator dump") {
        println!("{}", drawn(tv));
    } else if let Some(code) = line.strip_prefix("input keyevent ") {
        pressed(code, tv);
    } else if has("input tap") {
        let y: usize = last.parse().expect("a place");
        if let Some(p) = tv.pages.first_mut() {
            let ticked = p.boxes.iter().filter(|b| **b).count();
            match y {
                1000.. if ticked < p.room => p.boxes[(y - 1000) / 100] = true,
                1000.. => {}
                _ => drop(tv.pages.remove(0)),
            }
        }
    } else if has("mInputShown") {
        println!("mInputShown=true");
    } else if has("ps -A") {
        println!("PID NAME");
        for (i, app) in tv.installed.keys().enumerate() {
            println!("{} {app}\n{} {app}:more", 100 + i, 200 + i);
        }
    } else if has("/stat;") {
        tv.ticks += 7;
        for _ in 0..words.len() / 2 {
            println!("100 (an app) S 1 1 0 0 0 0 0 0 0 0 {} 3 0 0", tv.ticks);
        }
    } else if has("dumpsys meminfo") {
        println!(
            "** MEMINFO in pid 100 [x] **\n  Native 1 2\n  TOTAL 20480 1\n** MEMINFO in pid 200 [y] **\n  TOTAL: 10240"
        );
    } else if has("dumpsys package") {
        if let Some(v) = tv.installed.get(words[2]) {
            println!("    versionName={v}");
        }
    } else if has("pm list packages") {
        println!("package:bench.app.amber");
    } else if has("bg-dexopt") {
        println!("Success");
    } else if has("--timestats -dump") {
        let app = tv.front.split('/').next().unwrap_or("");
        println!(
            "layerName = {app}/x#1\ntotalFrames = 5\npresent2present histogram is as below:\n16ms=90 33ms=10\n"
        );
    } else if has("dumpsys display") {
        println!("fps=60.0");
    } else if has("MemTotal") {
        println!("MemTotal:        2048000 kB");
    } else if has("wm size") {
        println!("Physical size: 1920x1080");
    } else if has("pm path") {
        println!("package:/data/app/base.apk");
    } else if has("stat -c") {
        println!("2097152");
    } else if has("./tvio-probe") {
        println!("{}", tv.probe);
    }
}

/// The page on the screen, if its app is in front.
fn page(tv: &Tv) -> Option<&Page> {
    tv.pages.first().filter(|p| tv.front.starts_with(&format!("{}/", p.app)))
}

/// The screen as Android's accessibility tree describes it.
fn drawn(tv: &Tv) -> String {
    let node = |text: &str, class: &str, focused: bool, checked: bool, top: usize| {
        format!(
            "<node text=\"{text}\" class=\"android.widget.{class}\" checked=\"{checked}\" focused=\"{focused}\" bounds=\"[0,{top}][100,{}]\" />",
            top + 80
        )
    };
    let Some(p) = page(tv) else { return node("Home", "TextView", true, false, 0) };
    let buttons = p.buttons.iter().enumerate();
    let mut all: String =
        buttons.map(|(i, b)| node(b, "Button", p.focus == Some(i), false, i * 100)).collect();
    all.extend(p.boxes.iter().enumerate().map(|(i, on)| node("", "CheckBox", false, *on, 1000 + i * 100)));
    all
}

/// Up and Down move the focus; OK goes on to the next page.
fn pressed(code: &str, tv: &mut Tv) {
    match (code, tv.pages.first_mut()) {
        ("20", Some(p)) => p.focus = Some(p.focus.map_or(0, |f| (f + 1).min(p.buttons.len() - 1))),
        ("19", Some(p)) => p.focus = p.focus.map(|f| f.saturating_sub(1)),
        ("23", Some(_)) => drop(tv.pages.remove(0)),
        // Back leaves whatever came to the front for the launcher underneath.
        ("4", _) if tv.front == "other.app/.Popup" => tv.front = "a.launcher/.Home".into(),
        _ => {}
    }
}
