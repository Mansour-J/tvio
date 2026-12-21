//! Everything that happens on a television.

use crate::apk::{self, Flavour};
use crate::device::Device;
use crate::tools::{Res, Run, Sdk, read, root, write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};
use tvio_core::config::Config;
use tvio_core::{Key, Phase};
use tvio_testkit::link::{Client, FrameStats, Hello, Request, SOCKET};
use tvio_testkit::picture::Tolerance;
use tvio_testkit::{Driver, Headless, Scenario, demo};

const SCREEN: &str = "app.tvio.HomeActivity";
const BUTTON: &str = "app.tvio.HomeKeyService";

/// Builds, installs and opens Tvio.
pub fn run(d: &Device, flavour: Flavour, wake: bool) -> Res {
    ready(d, wake)?;
    let apk = apk::build(flavour, &[d.abi()?])?;
    d.install(&apk)?;
    println!("Opened in {} ms", open(d, flavour)?);
    Ok(())
}

/// Nobody likes a television that turns itself on, so that is only done when asked for.
pub fn ready(d: &Device, wake: bool) -> Res {
    if d.awake()? {
        return Ok(());
    }
    if !wake {
        return Err("the television is asleep. Turn it on, or add --wake to do it from here".into());
    }
    d.shell("input keyevent KEYCODE_WAKEUP")?;
    std::thread::sleep(Duration::from_secs(2));
    Ok(())
}

/// Opens Tvio and returns how long the system says it took, in milliseconds.
fn open(d: &Device, flavour: Flavour) -> Res<u32> {
    let package = flavour.package();
    let said = d.shell(&format!(
        "am start -W -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -n {package}/{SCREEN}"
    ))?;
    let time = said.lines().find_map(|l| l.trim().strip_prefix("TotalTime: ")?.parse().ok());
    time.ok_or_else(|| format!("Tvio did not open:\n{said}"))
}

/// A development build that is running, with this computer holding the remote.
struct Link<'a> {
    d: &'a Device,
    port: String,
    tv: Client<TcpStream>,
    hello: Hello,
}

impl<'a> Link<'a> {
    fn new(d: &'a Device) -> Res<Self> {
        let port = d.adb(&["forward", "tcp:0", &format!("localabstract:{SOCKET}")]).read()?;
        let port = port.trim().to_string();
        let began = Instant::now();
        loop {
            // adb accepts the connection even when nobody is listening at the other end.
            let stream = TcpStream::connect(format!("127.0.0.1:{port}")).map_err(|e| e.to_string());
            let _ = stream.as_ref().map(|s| s.set_nodelay(true));
            match stream.and_then(Client::new) {
                Ok((tv, hello)) if hello.on_screen => return Ok(Self { d, port, tv, hello }),
                Ok(_) if began.elapsed() > Duration::from_secs(10) => {
                    return Err("Tvio is running, but something else is on the screen".into());
                }
                Err(e) if began.elapsed() > Duration::from_secs(10) => return Err(e),
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    fn ask(&mut self, r: Request) -> Res<Vec<u8>> {
        self.tv.ask(&r)
    }
}

impl Drop for Link<'_> {
    fn drop(&mut self) {
        let _ = self.d.adb(&["forward", "--remove", &format!("tcp:{}", self.port)]).read();
    }
}

fn opened<'a>(d: &'a Device, flavour: Flavour, wake: bool) -> Res<Link<'a>> {
    run(d, flavour, wake)?;
    let link = Link::new(d)?;
    let h = &link.hello;
    println!("{}\n{} at {}x{}, {:.0} Hz", h.device, h.gpu, h.width, h.height, h.hz);
    Ok(link)
}

/// How many pictures were compared, and how many were right.
pub struct Tested {
    pub pictures: usize,
    pub right: usize,
    pub hello: Hello,
}

/// Plays every scenario on the television's own screen, and compares what it shows with
/// what the reference renderer on this computer makes of the same thing.
pub fn test(d: &Device, only: Option<&str>, wake: bool) -> Res<Tested> {
    let mut all = Scenario::load_all(&root().join("scenarios"))?;
    all.retain(|s| only.is_none_or(|o| s.name == o));
    if all.is_empty() {
        return Err(format!("no scenario called {}", only.unwrap_or_default()));
    }
    let mut link = opened(d, Flavour::Dev, wake)?;
    let (w, h) = (link.hello.width, link.hello.height);
    let failed = root().join("out/failed").join(d.serial.replace(':', "_"));
    let mut done = Tested { pictures: 0, right: 0, hello: link.hello.clone() };
    let mut problems = Vec::new();
    std::thread::scope(|threads| {
        // The computer's side takes longest, so all of it goes on at once.
        let wanted: Vec<_> =
            all.iter().map(|s| threads.spawn(move || s.pictures(&mut Headless::new(w, h)))).collect();
        for (s, want) in all.iter().zip(wanted) {
            let began = Instant::now();
            let got = link.ask(Request::Demo(true)).and_then(|_| s.pictures(&mut link.tv));
            let took = began.elapsed().as_secs_f32();
            let want = want.join().map_err(|_| "the reference renderer panicked".to_string())??;
            done.pictures += want.len();
            let wrong: Vec<String> = match got {
                Ok(got) => (got.iter().zip(&want))
                    .filter_map(|((name, got), (_, want))| {
                        let e = got.check_or_save(want, Tolerance::GPU, &failed, name).err()?;
                        Some(format!("{name}: {e}"))
                    })
                    .collect(),
                Err(e) => {
                    problems.push(e.clone());
                    println!("  FAILED  {:<12} {e}", s.name);
                    continue;
                }
            };
            done.right += want.len() - wrong.len();
            let verdict = if wrong.is_empty() { "ok" } else { "WRONG" };
            let n = want.len();
            let pictures = if n == 1 { "picture" } else { "pictures" };
            println!("  {verdict:<7} {:<12} {n} {pictures}, {took:.1} s", s.name);
            wrong.iter().for_each(|w| println!("          {w}"));
            problems.extend(wrong);
        }
        Ok::<_, String>(())
    })?;
    if !problems.is_empty() {
        println!("Pictures that differ are in {}", failed.display());
    }
    Ok(done)
}

/// One kind of movement, as the television itself counted it.
pub struct Moved {
    pub what: &'static str,
    pub stats: FrameStats,
}

pub struct Measured {
    /// Milliseconds from the request until the first picture, for several cold starts.
    pub starts: Vec<u32>,
    pub moved: Vec<Moved>,
    /// While nobody touches the remote: frames drawn and processor milliseconds per minute.
    pub idle_frames: u32,
    pub idle_ms_per_minute: f32,
    pub memory_mb: f32,
    pub hz: f32,
}

/// Measures a build made exactly like a release.
pub fn bench(d: &Device, wake: bool) -> Res<Measured> {
    let package = Flavour::Bench.package();
    let mut link = opened(d, Flavour::Bench, wake)?;
    let hz = link.hello.hz;
    let moved = vec![
        hold(&mut link, "along a row", &demo::one_line(), [Key::Right, Key::Left])?,
        hold(&mut link, "up and down a grid", &Config::default(), [Key::Down, Key::Up])?,
        menus(&mut link)?,
    ];

    std::thread::sleep(Duration::from_secs(2));
    link.ask(Request::ResetStats)?;
    let (before, began) = (d.busy(package)?, Instant::now());
    std::thread::sleep(Duration::from_secs(10));
    let busy = d.busy(package)? - before;
    let idle: FrameStats = link.tv.json(&Request::Stats)?;
    let idle_ms_per_minute = busy * 60.0 / began.elapsed().as_secs_f32();
    let memory_mb = d.memory(package)?;
    link.ask(Request::Demo(false))?;
    drop(link);

    // Tvio's Home button service would bring it straight back after each stop, and then no
    // start would be cold. `cargo xtask tv bench` switches it on again afterwards.
    let others: Vec<String> =
        services(d)?.into_iter().filter(|s| !s.starts_with(&format!("{package}/"))).collect();
    set_services(d, &others)?;
    let mut starts = Vec::new();
    for _ in 0..7 {
        d.stop(package)?;
        // Long enough for the system to finish cleaning up after the last one.
        std::thread::sleep(Duration::from_millis(1500));
        starts.push(open(d, Flavour::Bench)?);
    }
    starts.sort();
    Ok(Measured { starts, moved, idle_frames: idle.frames, idle_ms_per_minute, memory_mb, hz })
}

impl Measured {
    pub fn print(&self) {
        let ms = |v: f32| format!("{v:.1} ms");
        println!("\nMoving, with a button held down:");
        for m in &self.moved {
            let (s, w) = (m.stats, m.what);
            println!(
                "  {w:<22} {:>4} frames, {} late; processor {} typical, {} worst",
                s.frames,
                s.missed,
                ms(s.typical_ms),
                ms(s.worst_ms)
            );
        }
        println!("  ({:.0} Hz allows {} per frame)", self.hz, ms(1000.0 / self.hz));
        let (low, high) = (self.starts[0], self.starts[self.starts.len() - 1]);
        println!("Cold start      {} ms typical ({low} to {high})", self.typical_start());
        println!("Memory          {:.0} MB", self.memory_mb);
        println!(
            "Left alone      {} frames drawn, {:.0} ms of processor time a minute",
            self.idle_frames, self.idle_ms_per_minute
        );
    }

    pub fn typical_start(&self) -> u32 {
        self.starts[self.starts.len() / 2]
    }
}

/// Holds a button for a few seconds each way, repeating as fast as a remote does.
fn hold(link: &mut Link, what: &'static str, cfg: &Config, ways: [Key; 2]) -> Res<Moved> {
    link.ask(Request::Demo(true))?;
    link.ask(Request::SetConfig(cfg.save()))?;
    // Past what to watch and the inputs, to the apps.
    link.tv.press(Key::PageDown, false)?;
    link.tv.press(Key::PageDown, false)?;
    // Once each way unmeasured, so that artwork is already there, as it usually is.
    for round in 0..4 {
        if round == 2 {
            link.ask(Request::ResetStats)?;
        }
        let key = ways[round % 2];
        link.ask(Request::Key(key, Phase::Down))?;
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(50));
            link.ask(Request::Key(key, Phase::Repeat))?;
        }
        link.ask(Request::Key(key, Phase::Up))?;
        std::thread::sleep(Duration::from_millis(400));
    }
    Ok(Moved { what, stats: link.tv.json(&Request::Stats)? })
}

fn menus(link: &mut Link) -> Res<Moved> {
    link.ask(Request::Demo(true))?;
    link.tv.press(Key::Menu, false)?;
    link.tv.press(Key::Back, false)?;
    link.ask(Request::ResetStats)?;
    for _ in 0..8 {
        for k in [Key::Menu, Key::Back] {
            link.ask(Request::Key(k, Phase::Down))?;
            link.ask(Request::Key(k, Phase::Up))?;
            std::thread::sleep(Duration::from_millis(350));
        }
    }
    Ok(Moved { what: "opening a menu", stats: link.tv.json(&Request::Stats)? })
}

/// Checks the graphics chip without using the screen, so the television can stay asleep.
pub fn probe(d: &Device, sizes: &[String]) -> Res<bool> {
    let sdk = Sdk::find()?;
    let folder = apk::native(&sdk, &[d.abi()?], "release", &["-p", "tvio-probe"])?.remove(0);
    const THERE: &str = "/data/local/tmp/tvio-probe";
    d.shell(&format!("rm -rf {THERE} && mkdir -p {THERE}/scenarios"))?;
    let run = || -> Res<bool> {
        d.adb(&["push"]).arg(folder.join("tvio-probe")).arg(THERE).read()?;
        let mut push = d.adb(&["push"]);
        for s in crate::tools::files(&root().join("scenarios")) {
            if s.extension().is_some_and(|e| e == "tvio") {
                push.arg(s);
            }
        }
        push.arg(format!("{THERE}/scenarios")).read()?;
        let sizes = sizes.join(" ");
        let line = format!("cd {THERE} && chmod 755 tvio-probe && ./tvio-probe {sizes}; echo \"exit $?\"");
        // Straight to the terminal, because on a slow chip this takes a while.
        let mut child = d.adb(&["shell", &line]);
        let child = child.stdout(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let mut last = String::new();
        for l in std::io::BufRead::lines(std::io::BufReader::new(child.stdout.ok_or("no output")?)) {
            let l = l.map_err(|e| e.to_string())?;
            if !last.is_empty() {
                println!("{last}");
            }
            last = l.trim_end().to_string();
        }
        if last == "exit 1" {
            let out = root().join("out/probe").join(d.serial.replace(':', "_"));
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            d.adb(&["pull", &format!("{THERE}/out/probe/.")]).arg(&out).read()?;
            println!("Pictures that differ are in {}", out.display());
        }
        match last.as_str() {
            "exit 0" => Ok(true),
            "exit 1" => Ok(false),
            other => Err(format!("the probe did not finish: {other}")),
        }
    };
    let result = run();
    // Leave nothing behind, however it went.
    d.shell(&format!("rm -rf {THERE}"))?;
    result
}

pub fn shot(d: &Device, to: &Path) -> Res {
    Link::new(d)?.tv.picture()?.save(to)?;
    println!("saved {}", to.display());
    Ok(())
}

pub fn log(d: &Device) -> Res {
    d.adb(&["logcat", "-v", "time", "-s", "tvio:V", "AndroidRuntime:E", "DEBUG:E"]).go()
}

/// The screen that the Home button opens.
/// What the Home button opens, or `None` before Android 7, which cannot say from a computer.
fn home(d: &Device) -> Res<Option<String>> {
    if d.api()? < 24 {
        return Ok(None);
    }
    let said = d.shell(
        "cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME",
    )?;
    let last = said.lines().last().map(|l| l.trim().to_string()).filter(|l| l.contains('/'));
    last.map(Some).ok_or_else(|| format!("no home screen at all? {said}"))
}

const NO_CHOICE: &str = "before Android 7 the home app cannot be chosen from a computer. Press Home \
    on the television and pick Tvio if it asks, or use `cargo xtask tv home set --button`";

fn services(d: &Device) -> Res<Vec<String>> {
    let list = d.shell("settings get secure enabled_accessibility_services")?;
    Ok(list.trim().split(':').filter(|s| !s.is_empty() && *s != "null").map(String::from).collect())
}

fn set_services(d: &Device, list: &[String]) -> Res {
    if list.is_empty() {
        d.shell("settings delete secure enabled_accessibility_services")?;
    } else {
        d.shell(&format!("settings put secure enabled_accessibility_services '{}'", list.join(":")))?;
    }
    Ok(())
}

/// Makes Tvio the home screen, remembering which one it was before.
pub fn set_home(d: &Device, flavour: Flavour, catch_button: bool) -> Res {
    let saved = root().join("out/home").join(d.serial.replace(':', "_"));
    let ours = |h: &str| h.starts_with("app.tvio");
    let package = flavour.package();
    if let Some(before) = home(d)? {
        if !ours(&before) {
            write(&saved, &before)?;
            println!("Until now: {before}. `cargo xtask tv home restore` brings it back.");
        }
        d.shell(&format!("pm set-home-activity {package}/{SCREEN}"))?;
    }
    if catch_button {
        let mut list = services(d)?;
        let service = format!("{package}/{BUTTON}");
        if !list.contains(&service) {
            // Added to the list, because it may hold a screen reader somebody depends on.
            list.push(service);
            set_services(d, &list)?;
            d.shell("settings put secure accessibility_enabled 1")?;
        }
        println!("Tvio now also answers the Home button itself.");
    }
    match home(d)? {
        Some(now) if ours(&now) => {
            println!("The Home button opens Tvio.");
            Ok(())
        }
        _ if catch_button => Ok(()),
        Some(now) => Err(format!(
            "this television keeps its own home screen ({now}). \
             `cargo xtask tv home set --button` has Tvio catch the Home button instead"
        )),
        None => Err(NO_CHOICE.into()),
    }
}

pub fn restore_home(d: &Device) -> Res {
    let list = services(d)?;
    let others: Vec<String> = list.iter().filter(|s| !s.starts_with("app.tvio")).cloned().collect();
    if others.len() != list.len() {
        set_services(d, &others)?;
        println!("Tvio no longer answers the Home button itself.");
    }
    let saved = root().join("out/home").join(d.serial.replace(':', "_"));
    let Ok(before) = read(&saved) else {
        println!("The home screen was not changed from this computer, so there is nothing to bring back.");
        return Ok(());
    };
    let before = String::from_utf8_lossy(&before).into_owned();
    d.shell(&format!("pm set-home-activity {before}"))?;
    let now = home(d)?.unwrap_or_default();
    if now != before {
        return Err(format!("the home screen is still {now}; choose another in the television's settings"));
    }
    println!("The Home button opens {before} again.");
    std::fs::remove_file(&saved).map_err(|e| e.to_string())
}

/// Uninstalls the development build. Never touches a release.
pub fn remove(d: &Device) -> Res {
    if home(d)?.is_some_and(|h| h.starts_with(Flavour::Dev.package())) {
        restore_home(d)?;
    }
    d.adb(&["uninstall", Flavour::Dev.package()]).go()
}

/// Replaces the settings of the development build, for trying out a particular set-up.
pub fn configure(d: &Device, file: &Path) -> Res {
    let text = String::from_utf8_lossy(&read(file)?).into_owned();
    Config::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    Link::new(d)?.ask(Request::SetConfig(text)).map(drop)
}
