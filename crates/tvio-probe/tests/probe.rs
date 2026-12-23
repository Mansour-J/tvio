//! The probe on an OpenGL that draws nothing, which it must notice.

#[path = "../../tvio-gl/tests/fake/mod.rs"]
mod fake;

use fake::{find, with};
use std::path::PathBuf;
use std::process::Command;
use tvio_probe::{bench, check, report};
use tvio_testkit::Scenario;

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("probe-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_chip_that_draws_nothing_is_wrong() {
    let out = folder("wrong");
    let list = [Scenario::parse("one", "press down\nsnap first\npress right\nsnap second").unwrap()];
    let c = check(&find, &list, 320, 180, &out).unwrap();
    assert_eq!((c.pictures, c.failures.len()), (2, 2));
    assert!(c.failures[0].starts_with("one-first-320x180: "), "{}", c.failures[0]);
    assert!(c.worst.starts_with("one-"));
    assert!(out.join("one-second-320x180-difference.png").exists());
    std::fs::remove_dir_all(out).unwrap();
}

#[test]
fn every_scene_is_timed() {
    let t = bench(&find, 320, 180, 45).unwrap();
    assert_eq!(t.len(), 3);
    for t in t {
        assert_eq!(t.frames, 45);
        assert!(t.total.typical > 0.0 && t.total.worst >= t.total.p99 && t.total.p99 >= t.total.typical);
        assert!(t.total.worst >= t.think.typical + t.submit.typical);
    }
}

#[test]
fn a_chip_that_reports_errors_cannot_be_timed() {
    // The first renderer swallows none of these, because they come once it is running.
    let count = std::cell::Cell::new(0);
    let late = |name: &str| {
        count.set(count.get() + 1);
        find(name)
    };
    with(|s| s.errors = vec![0x505; 17]);
    let e = bench(&late, 320, 180, 1).err().unwrap();
    assert!(e.contains("0x505"), "{e}");
    assert!(count.get() > 40, "every function was looked up");
}

#[test]
fn the_report_adds_up_all_sizes() {
    let dir = folder("report");
    std::fs::write(dir.join("a.tvio"), "press down\n").unwrap();
    // Nothing to compare, so nothing is wrong.
    assert!(report(&find, &dir, &dir, &[(320, 180), (640, 360)], 1).unwrap());
    std::fs::write(dir.join("b.tvio"), "snap it\n").unwrap();
    assert!(!report(&find, &dir, &dir, &[(320, 180)], 0).unwrap());
    let e = report(&find, &dir.join("nowhere"), &dir, &[(320, 180)], 0).unwrap_err();
    assert!(e.contains("cannot read"), "{e}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mistakes_on_the_command_line_show_how_it_is_used() {
    for args in
        [&["--frames", "many"][..], &["--out"], &["--scenarios", "x", "640"], &["640xtall"], &["widex480"]]
    {
        let out = Command::new(env!("CARGO_BIN_EXE_tvio-probe")).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).starts_with("usage: tvio-probe"), "{args:?}");
    }
}
