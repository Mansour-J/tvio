//! Draws the main screens to PNG files: `cargo run -p tvio-testkit --example shots -- <dir> [WxH]`

use std::path::PathBuf;
use tvio_core::Key;
use tvio_testkit::{Driver, Headless};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "out/shots".into()));
    let size = args.next().unwrap_or_else(|| "1920x1080".into());
    let (w, h) = size.split_once('x').ok_or("size looks like 1920x1080")?;
    let parse = |v: &str| v.parse::<u32>().map_err(|e| e.to_string());
    let mut d = Headless::new(parse(w)?, parse(h)?);
    let shot = |d: &mut Headless, name: &str| d.picture()?.save(&dir.join(format!("{name}.png")));

    shot(&mut d, "1-home")?;
    for key in [Key::PageDown, Key::PageDown, Key::Right, Key::Right, Key::Right, Key::Down] {
        d.press(key, false)?;
    }
    shot(&mut d, "2-browse")?;
    d.press(Key::Ok, true)?;
    shot(&mut d, "3-options")?;
    for key in [Key::Back, Key::Home, Key::Up] {
        d.press(key, false)?;
    }
    shot(&mut d, "4-bar")?;
    d.press(Key::Ok, false)?;
    shot(&mut d, "5-settings")?;
    d.press(Key::Ok, false)?;
    d.press(Key::Down, false)?;
    shot(&mut d, "6-look")?;
    println!("saved to {}", dir.display());
    Ok(())
}
