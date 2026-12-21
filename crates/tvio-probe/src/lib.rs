//! Answers two questions about a graphics chip: does it draw Tvio correctly, and how fast?
//!
//! Both are answered offscreen, so a television can be measured while it is asleep.

use std::ffi::c_void;
use std::path::Path;
use std::time::{Duration, Instant};
use tvio_core::config::Config;
use tvio_core::frame::{Frame, Upload};
use tvio_core::{Key, Phase};
use tvio_gl::{Gl, Offscreen, Renderer};
use tvio_testkit::headless::Canvas;
use tvio_testkit::picture::Tolerance;
use tvio_testkit::{Headless, Scenario, demo};

/// Looks up an OpenGL function in the context that is current.
pub type Find<'a> = &'a dyn Fn(&str) -> *const c_void;

/// The GPU renderer, drawing into a texture.
pub struct Gpu {
    r: Renderer,
    target: Option<Offscreen>,
    size: (u32, u32),
}

impl Gpu {
    pub fn new(find: Find, w: u32, h: u32) -> Result<Self, String> {
        // Safety: the caller keeps the context `find` belongs to current.
        let r = unsafe { Renderer::new(Gl::load(find)?)? };
        let target = Offscreen::new(&r, w, h)?;
        Ok(Self { r, target: Some(target), size: (w, h) })
    }

    pub fn describe(&self) -> String {
        self.r.describe()
    }
}

impl Canvas for Gpu {
    fn apply(&mut self, uploads: Vec<Upload>) {
        self.r.apply(uploads);
    }
    fn draw(&mut self, frame: &Frame) {
        self.r.draw(frame);
    }
    fn finish(&mut self) {
        self.r.finish();
    }
    fn read(&mut self) -> Vec<u8> {
        self.r.read(self.size.0, self.size.1)
    }
    fn error(&self) -> Option<String> {
        self.r.error().map(|e| format!("OpenGL error {e:#x}"))
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if let Some(t) = self.target.take() {
            t.delete(&self.r);
        }
    }
}

pub struct Checked {
    pub pictures: usize,
    /// The furthest any picture was from the reference, whether or not it passed.
    pub worst: String,
    pub failures: Vec<String>,
}

/// Plays every scenario twice, on the GPU and on the reference renderer, and compares every
/// screenshot. Pairs that differ are saved in `out`.
pub fn check(find: Find, list: &[Scenario], w: u32, h: u32, out: &Path) -> Result<Checked, String> {
    let mut done = Checked { pictures: 0, worst: String::new(), failures: Vec::new() };
    let mut worst = 0;
    for s in list {
        // Collected one scenario at a time: a full set of 4K pictures would not fit in the
        // memory of a small television.
        let want = s.pictures(&mut Headless::new(w, h))?;
        let gpu = Box::new(Gpu::new(find, w, h)?);
        let got = s.pictures(&mut Headless::on(gpu, w, h, Config::default()))?;
        for ((name, want), (_, got)) in want.iter().zip(&got) {
            done.pictures += 1;
            let d = got.difference(want, Tolerance::GPU.channel);
            if d.crowd >= worst {
                worst = d.crowd;
                done.worst = format!("{name}: {} near {},{}, largest {}", d.crowd, d.at.0, d.at.1, d.worst);
            }
            let label = format!("{name}-{w}x{h}");
            if let Err(e) = got.check_or_save(want, Tolerance::GPU, out, &label) {
                done.failures.push(format!("{label}: {e}"));
            }
        }
    }
    Ok(done)
}

/// Milliseconds spent per frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spread {
    pub typical: f64,
    pub p99: f64,
    pub worst: f64,
}

fn spread(mut v: Vec<f64>) -> Spread {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v.get(((v.len() as f64 * q) as usize).min(v.len().max(1) - 1)).copied().unwrap_or(0.0);
    Spread { typical: at(0.5), p99: at(0.99), worst: at(1.0) }
}

pub struct Timed {
    pub scene: &'static str,
    pub frames: usize,
    /// Working out what to show: input, animation, layout.
    pub think: Spread,
    /// Handing it to the driver.
    pub submit: Spread,
    /// Everything, until the GPU has finished the last pixel.
    pub total: Spread,
}

/// Things people do with a launcher that keep every frame busy.
const SCENES: [(&str, Key, u32); 3] = [
    ("scrolling a row", Key::Right, 6),
    ("scrolling a grid", Key::Down, 9),
    ("opening a menu", Key::Menu, 24),
];

/// Times frames at the pace a 60 Hz screen would ask for them, so the chip's power
/// management behaves as it would in real use instead of being held at full speed.
pub fn bench(find: Find, w: u32, h: u32, frames: usize) -> Result<Vec<Timed>, String> {
    let mut out = Vec::new();
    for (scene, key, every) in SCENES {
        let cfg = if key == Key::Right { demo::one_line() } else { Config::default() };
        let mut d = Headless::on(Box::new(Gpu::new(find, w, h)?), w, h, cfg);
        d.launcher.set_apps(d.now, demo::crowd(120));
        d.settle();
        // Past what to watch and the inputs, to the apps.
        d.press_quietly(Key::PageDown);
        d.press_quietly(Key::PageDown);
        let period = Duration::from_secs_f64(1.0 / 60.0);
        let (mut think, mut submit, mut total) = (Vec::new(), Vec::new(), Vec::new());
        // The first few frames include one-off driver work such as finishing shaders.
        let warm = 30;
        let mut due = Instant::now();
        for i in 0..frames + warm {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            due = Instant::now().max(due) + period;
            if (i as u32).is_multiple_of(every) {
                // At either end, turn round.
                let presses = i as u32 / every;
                let k = match key {
                    Key::Right if (presses / 40) % 2 == 1 => Key::Left,
                    Key::Down if (presses / 18) % 2 == 1 => Key::Up,
                    k => k,
                };
                d.launcher.key(d.now, k, Phase::Down);
                d.launcher.key(d.now, k, Phase::Up);
            }
            d.now += 1.0 / 60.0;
            let t0 = Instant::now();
            d.launcher.frame(d.now);
            let t1 = Instant::now();
            d.show();
            let t2 = Instant::now();
            d.canvas.finish();
            let t3 = Instant::now();
            // Fetching art is another thread's job in the real app, so it is not counted.
            d.serve();
            if i >= warm {
                let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
                think.push(ms(t0, t1));
                submit.push(ms(t1, t2));
                total.push(ms(t0, t3));
            }
        }
        if let Some(e) = d.canvas.error() {
            return Err(format!("{scene}: {e}"));
        }
        out.push(Timed { scene, frames, think: spread(think), submit: spread(submit), total: spread(total) });
    }
    Ok(out)
}

/// Runs both and prints the results. Returns whether everything looked right.
pub fn report(
    find: Find,
    dir: &Path,
    out: &Path,
    sizes: &[(u32, u32)],
    frames: usize,
) -> Result<bool, String> {
    println!("GPU: {}", Gpu::new(find, 16, 16)?.describe());
    let list = Scenario::load_all(dir)?;
    let mut fine = true;
    for &(w, h) in sizes {
        let c = check(find, &list, w, h, out)?;
        let verdict = if c.failures.is_empty() { "correct" } else { "WRONG" };
        println!("\n{w}x{h}: {verdict}, {} pictures compared (furthest off: {})", c.pictures, c.worst);
        for f in &c.failures {
            println!("  {f}");
        }
        fine &= c.failures.is_empty();
        if frames > 0 {
            println!("  {:<20} {:>20} {:>20} {:>28}", "ms per frame", "think", "submit", "total incl. GPU");
            for t in bench(find, w, h, frames)? {
                let two = |s: Spread| format!("{:.2} / {:.2}", s.typical, s.p99);
                let all = format!("{:.2} / {:.2} / {:.2}", t.total.typical, t.total.p99, t.total.worst);
                println!("  {:<20} {:>20} {:>20} {:>28}", t.scene, two(t.think), two(t.submit), all);
            }
            println!("  typical / 99th percentile / worst of {frames} frames; a 60 Hz screen allows 16.67");
        }
    }
    Ok(fine)
}
