//! Finding and running the programs that do the actual work.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

pub type Res<T = ()> = Result<T, String>;

/// What the app is compiled against and tuned for, and the oldest Android it installs on.
pub const TARGET_SDK: u32 = 36;
pub const MIN_SDK: u32 = 21;

/// The project's folder. The tests in `xtask/tests` name another in `TVIO_ROOT`, so that
/// nothing they do touches this one.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| match std::env::var_os("TVIO_ROOT") {
        Some(elsewhere) => elsewhere.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask is inside the project").into(),
    })
}

/// How long to wait for something a television does. The tests' made-up television needs no
/// time for anything, so with `TVIO_ROOT` set it is a hundredth of that.
pub fn wait(ms: u64) -> Duration {
    let whole = Duration::from_millis(ms);
    if std::env::var_os("TVIO_ROOT").is_some() { whole / 100 } else { whole }
}

pub fn pause(ms: u64) {
    std::thread::sleep(wait(ms));
}

pub trait Run {
    /// Runs to the end, letting its output through.
    fn go(&mut self) -> Res;
    /// Runs to the end and returns what it printed. Complaints are passed on only if it fails.
    fn read(&mut self) -> Res<String>;
}

impl Run for Command {
    fn go(&mut self) -> Res {
        let status = self.status().map_err(|e| cannot_start(self, &e))?;
        if status.success() { Ok(()) } else { Err(format!("{} failed", name(self))) }
    }

    fn read(&mut self) -> Res<String> {
        let out = self.stdin(Stdio::null()).output().map_err(|e| cannot_start(self, &e))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            return Ok(text);
        }
        Err(format!("{} failed:\n{text}{}", name(self), String::from_utf8_lossy(&out.stderr)))
    }
}

fn name(c: &Command) -> String {
    Path::new(c.get_program()).file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn cannot_start(c: &Command, e: &std::io::Error) -> String {
    format!("cannot start {}: {e}. `cargo xtask doctor` checks what is installed.", name(c))
}

pub fn cargo() -> Command {
    let mut c = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    c.current_dir(root());
    c
}

/// A program from the Java development kit.
pub fn java(tool: &str) -> Command {
    match std::env::var_os("JAVA_HOME") {
        Some(home) => Command::new(Path::new(&home).join("bin").join(tool)),
        None => Command::new(tool),
    }
}

pub fn read(path: &Path) -> Res<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

pub fn write(path: &Path, data: impl AsRef<[u8]>) -> Res {
    let run = || {
        std::fs::create_dir_all(path.parent().unwrap_or(path))?;
        std::fs::write(path, data)
    };
    run().map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Every file below a folder, in a fixed order.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_dir() { out.extend(files(&p)) } else { out.push(p) }
    }
    out.sort();
    out
}

/// The newest of the versions the SDK keeps side by side in one folder.
fn newest(dir: PathBuf, at_least: u32) -> Option<PathBuf> {
    let version = |p: &Path| -> Option<Vec<u32>> {
        p.file_name()?.to_str()?.split('.').map(|n| n.parse().ok()).collect()
    };
    let all = std::fs::read_dir(dir).ok()?.flatten().map(|d| d.path());
    let good = all.filter_map(|p| Some((version(&p)?, p))).filter(|(v, _)| v[0] >= at_least);
    good.max().map(|(_, p)| p)
}

/// The Android SDK on this computer.
pub struct Sdk {
    pub home: PathBuf,
}

impl Sdk {
    pub fn find() -> Res<Sdk> {
        let var = |v: &str| std::env::var_os(v).map(PathBuf::from);
        let usual = match () {
            _ if cfg!(windows) => var("LOCALAPPDATA").map(|p| p.join("Android").join("Sdk")),
            _ if cfg!(target_os = "macos") => var("HOME").map(|p| p.join("Library/Android/sdk")),
            _ => var("HOME").map(|p| p.join("Android/Sdk")),
        };
        let all = [var("ANDROID_HOME"), var("ANDROID_SDK_ROOT"), usual];
        let home = all.into_iter().flatten().find(|p| p.is_dir());
        home.map(|home| Sdk { home }).ok_or_else(|| {
            "no Android SDK found. Install Android Studio or its command line tools, \
             or set ANDROID_HOME to where the SDK is."
                .into()
        })
    }

    fn need(&self, found: Option<PathBuf>, package: &str) -> Res<PathBuf> {
        let found = found.filter(|p| p.exists());
        found.ok_or_else(|| format!("the Android SDK lacks a part. Add it with: sdkmanager \"{package}\""))
    }

    pub fn build_tools(&self) -> Res<PathBuf> {
        // Older ones cannot check alignment for devices with 16 KB memory pages.
        self.need(newest(self.home.join("build-tools"), 35), "build-tools;36.0.0")
    }

    pub fn android_jar(&self) -> Res<PathBuf> {
        let package = format!("platforms;android-{TARGET_SDK}");
        self.need(Some(self.home.join(package.replace(';', "/")).join("android.jar")), &package)
    }

    /// The folder with the C compiler, which links the native library.
    pub fn ndk(&self) -> Res<PathBuf> {
        let package = "ndk;27.2.12479018";
        let ndk = self.need(newest(self.home.join("ndk"), 27), package)?;
        let host = std::fs::read_dir(ndk.join("toolchains/llvm/prebuilt")).ok();
        self.need(host.and_then(|mut d| d.next()?.ok()).map(|d| d.path().join("bin")), package)
    }

    /// The checker that comes with the SDK's command line tools.
    pub fn lint(&self) -> Res<PathBuf> {
        let tools = self.home.join("cmdline-tools/latest/bin");
        self.need(Some(tools.join(if cfg!(windows) { "lint.bat" } else { "lint" })), "cmdline-tools;latest")
    }

    /// Prefers the one on the path: two versions of adb keep restarting each other's server.
    pub fn adb() -> PathBuf {
        let on_path = Command::new("adb").arg("version").stdout(Stdio::null()).status().is_ok();
        match Sdk::find() {
            Ok(sdk) if !on_path => sdk.home.join("platform-tools").join("adb"),
            _ => "adb".into(),
        }
    }
}
