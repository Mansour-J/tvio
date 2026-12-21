//! `cargo xtask probe` runs this here; `cargo xtask tv probe` runs it on a television.

use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(target_os = "android")]
#[path = "context_android.rs"]
mod context;
#[cfg(not(target_os = "android"))]
#[path = "context_desktop.rs"]
mod context;

const HELP: &str = "usage: tvio-probe [--scenarios DIR] [--out DIR] [--frames N] [WIDTHxHEIGHT ...]";

struct Args {
    scenarios: PathBuf,
    out: PathBuf,
    frames: usize,
    sizes: Vec<(u32, u32)>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args { scenarios: "scenarios".into(), out: "out/probe".into(), frames: 300, sizes: vec![] };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(HELP);
        match arg.as_str() {
            "--scenarios" => a.scenarios = value()?.into(),
            "--out" => a.out = value()?.into(),
            "--frames" => a.frames = value()?.parse().map_err(|_| HELP)?,
            size => {
                let (w, h) = size.split_once('x').ok_or(HELP)?;
                a.sizes.push((w.parse().map_err(|_| HELP)?, h.parse().map_err(|_| HELP)?));
            }
        }
    }
    if a.sizes.is_empty() {
        a.sizes.push((1920, 1080));
    }
    Ok(a)
}

fn main() -> ExitCode {
    let run = || {
        let a = parse()?;
        context::with(&|find| tvio_probe::report(find, &a.scenarios, &a.out, &a.sizes, a.frames))
    };
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
