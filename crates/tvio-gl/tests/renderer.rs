//! What the renderer tells OpenGL to do. What it looks like is for `cargo xtask probe`.

mod fake;

use fake::{calls, find, with};
use tvio_core::frame::{ATLAS, Backdrop, Frame, MESH_COLS, MESH_POINTS, MESH_ROWS, Quad, Upload, Uv, Warp};
use tvio_core::geom::Rect;
use tvio_gl::{Gl, Offscreen, Renderer};

fn renderer() -> Result<Renderer, String> {
    unsafe { Renderer::new(Gl::load(&find)?) }
}

fn quad(tex: u32, gray: u8) -> Quad {
    let rect = Rect::new(1.0, 2.0, 30.0, 40.0);
    Quad { rect, uv: Uv::FULL, color: [255; 4], tex, warp: None, gray }
}

fn frame(backdrop: Backdrop, quads: Vec<Quad>) -> Frame {
    Frame { width: 64, height: 32, backdrop, quads }
}

fn create(id: u32) -> Upload {
    Upload::Create { id, w: 2, h: 1, rgba: vec![9; 8] }
}

/// How many indices each draw call covers.
fn drawn() -> Vec<usize> {
    let count = |c: &String| c.strip_prefix("glDrawElements 4 ")?.split(' ').next()?.parse().ok();
    calls().iter().filter_map(count).collect()
}

#[test]
fn quads_that_share_a_texture_and_a_tone_go_together() {
    let mut r = renderer().unwrap();
    r.apply(vec![create(7)]);
    calls();
    let quads = vec![quad(ATLAS, 0), quad(ATLAS, 0), quad(7, 0), quad(7, 99), quad(7, 99), quad(ATLAS, 0)];
    let f = frame(Backdrop::Solid([255, 0, 51]), quads);
    r.draw(&f);
    let said = with(|s| s.calls.clone());
    assert!(said.contains(&"glClearColor 1.0 0.0 0.2 1.0".into()), "{said:?}");
    assert!(said.contains(&"glViewport 0 0 64 32".into()));
    assert_eq!(said.iter().filter(|c| c.starts_with("glUniform1f")).count(), 1, "one toned run");
    let runs = drawn();
    assert_eq!(runs, [12, 6, 12, 6]);
    assert_eq!(runs.len(), f.batches());
}

#[test]
fn more_quads_than_indices_reach_are_split() {
    let mut r = renderer().unwrap();
    calls();
    r.draw(&frame(Backdrop::Solid([0; 3]), vec![quad(ATLAS, 0); 8192 + 10]));
    assert_eq!(drawn(), [8192 * 6, 60]);
}

#[test]
fn a_picture_or_a_lit_wall_goes_underneath() {
    let mut r = renderer().unwrap();
    r.apply(vec![create(3)]);
    calls();
    r.draw(&frame(Backdrop::Picture(3), vec![quad(ATLAS, 0)]));
    assert_eq!(drawn(), [6, 6]);
    r.draw(&frame(Backdrop::Light(Box::new([[7; 3]; MESH_POINTS])), vec![]));
    assert_eq!(drawn(), [MESH_COLS * MESH_ROWS * 6]);
}

#[test]
fn a_card_turned_away_keeps_its_own_corners() {
    let mut r = renderer().unwrap();
    calls();
    let warp = Warp { at: [[0.0, 0.0, 1.0]; 4], uv: [[0, 0]; 4] };
    r.draw(&frame(Backdrop::Solid([0; 3]), vec![Quad { warp: Some(warp), ..quad(ATLAS, 0) }]));
    assert_eq!(drawn(), [6]);
}

#[test]
fn everything_made_is_deleted() {
    let mut r = renderer().unwrap();
    let start = with(|s| s.alive);
    r.apply(vec![
        create(1),
        create(2),
        Upload::Atlas { x: 4, y: 5, w: 2, h: 2, coverage: vec![1, 2, 3, 4] },
        Upload::Delete { id: 1 },
        // Deleting what is not there is no reason to call the driver.
        Upload::Delete { id: 50 },
    ]);
    assert_eq!(with(|s| s.alive), start + 1);
    assert!(calls().iter().any(|c| c.starts_with("glTexSubImage2D 3553 0 4 5 2 2")));
    let o = Offscreen::new(&r, 8, 4).unwrap();
    o.bind(&r);
    o.delete(&r);
    drop(r);
    assert_eq!(with(|s| s.alive), 0);
}

#[test]
fn pictures_are_read_top_row_first() {
    let r = renderer().unwrap();
    let px = r.read(2, 5);
    let rows: Vec<u8> = px.chunks(8).map(|l| l[0]).collect();
    assert_eq!(rows, [4, 3, 2, 1, 0]);
    r.finish();
    assert_eq!(calls().last().unwrap().trim(), "glFinish");
}

#[test]
fn it_says_what_it_runs_on() {
    let r = renderer().unwrap();
    assert_eq!((r.describe().as_str(), r.max_texture_size()), ("Made-up chip, ES 2.0", 4096));
    with(|s| s.silent = true);
    assert_eq!(r.describe(), "unknown, unknown");
    with(|s| s.errors = vec![0x502]);
    assert_eq!((r.error(), r.error()), (Some(0x502), None));
}

#[test]
fn a_driver_that_cannot_is_described() {
    let fails = |change: fn(&mut fake::State), why: &str| {
        with(change);
        let e = renderer().err().expect("it should have failed");
        assert!(e.contains(why), "{e:?} should mention {why:?}");
    };
    fails(|s| s.lacks = "glUseProgram", "OpenGL has no glUseProgram");
    fails(|s| (s.lacks, s.compiles) = ("", false), "shader did not compile: line 1: no");
    fails(|s| (s.compiles, s.links) = (true, false), "shader did not link: line 1: no");
    // Up to sixteen errors are the host's own; one after that is ours.
    fails(|s| (s.links, s.errors) = (true, vec![0x500; 17]), "OpenGL error 0x500 during setup");
    let r = renderer().unwrap();
    with(|s| s.framebuffer = 0x8CDD);
    let e = Offscreen::new(&r, 4, 4).err().unwrap();
    assert!(e.contains("framebuffer status 0x8cdd"), "{e}");
}

#[test]
#[should_panic(expected = "image data does not match its size")]
fn a_picture_of_the_wrong_size_is_refused() {
    renderer().unwrap().apply(vec![Upload::Create { id: 1, w: 9, h: 9, rgba: vec![0; 4] }]);
}
