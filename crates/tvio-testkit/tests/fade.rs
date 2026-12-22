//! Card art fades in when it arrives. However late the frames come, the last one must show
//! the art whole: nothing draws again until something changes.

use tvio_core::Next;
use tvio_testkit::{Headless, Picture};

fn shown(d: &mut Headless) -> Picture {
    // The frame the launcher built last, not a fresh one.
    d.show();
    let (w, h) = (1920, 1080);
    Picture { w, h, rgba: d.canvas.read() }
}

#[test]
fn art_ends_whole_however_late_the_frames_come() {
    let mut fast = Headless::new(1920, 1080);
    let want = shown(&mut fast);

    // A busy device: frames far apart, and the question "draw again?" asked 20 ms after
    // each one, so the last frame of a fade can land just short of its end.
    for gap in [0.03, 0.05, 0.065, 0.1, 0.13] {
        let mut slow = Headless::new(1920, 1080);
        slow.launcher.context_lost();
        slow.step();
        slow.serve();
        let mut frames = 0;
        while slow.launcher.next_frame(slow.now + 0.02) == Next::Now {
            slow.now += gap;
            slow.launcher.frame(slow.now);
            slow.serve();
            frames += 1;
            assert!(frames < 100, "still drawing after {frames} frames, {gap} s apart");
        }
        let d = shown(&mut slow).difference(&want, 3);
        assert!(d.crowd == 0, "frames {gap} s apart: the picture stopped off by {} near {:?}", d.worst, d.at);
    }
}
