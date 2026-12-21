//! Draws the banner other launchers show for Tvio, from the same shapes and typeface as
//! the app itself: `cargo run -p tvio-testkit --example artwork`

use std::path::Path;
use tvio_core::color::Rgb;
use tvio_core::frame::{Backdrop, Frame};
use tvio_core::geom::Rect;
use tvio_core::paint::{Layer, Painter};
use tvio_core::text::{Style, Weight};
use tvio_soft::Soft;
use tvio_testkit::Picture;

const WALL: [u8; 3] = [15, 14, 14];
const LAMP: Rgb = Rgb(255, 180, 84);

/// The banner at `k` times its standard size of 320 by 180.
fn banner(k: u32) -> Picture {
    let (w, h) = (320 * k, 180 * k);
    let mut p = Painter::default();
    let u = k as f32;
    let style = Style { weight: Weight::Bold, px: (78 * k) as u16 };
    let name = p.line("Tvio", style, w as f32);
    let (mark, gap) = (62.0 * u, 24.0 * u);
    let left = (w as f32 - mark - gap - name.width) / 2.0;
    // Three shelves that together make a play button, as in res/drawable/mark.xml.
    let bar = 16.0 * u;
    for (i, length) in [0.51, 1.0, 0.51].into_iter().enumerate() {
        let y = h as f32 / 2.0 - bar / 2.0 + (i as f32 - 1.0) * bar * 1.6;
        let rect = Rect::new(left, y, mark * length, bar);
        p.round(Layer::Base, rect, (bar / 2.0) as u16, LAMP.a(1.0));
    }
    let baseline = (h as f32 + p.fonts.cap_height(style)) / 2.0;
    p.stamp(Layer::Base, &name, left + mark + gap, baseline, Rgb(244, 240, 234).a(1.0));

    let mut frame = Frame { width: w, height: h, backdrop: Backdrop::Solid(WALL), quads: Vec::new() };
    p.finish(&mut frame.quads);
    let mut soft = Soft::new(w, h);
    let mut uploads = Vec::new();
    p.atlas.take_uploads(&mut uploads);
    soft.apply(uploads);
    soft.draw(&frame);
    Picture { w, h, rgba: soft.pixels().to_vec() }
}

fn main() -> Result<(), String> {
    let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../android/res");
    banner(1).save(&res.join("drawable-xhdpi/banner.png"))?;
    banner(2).save(&res.join("drawable-xxxhdpi/banner.png"))
}
