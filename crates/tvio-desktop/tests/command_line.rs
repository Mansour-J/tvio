//! What can be asked of the simulator without opening a window.

use std::process::Command;

fn run(arg: &str) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tvio-desktop")).arg(arg).output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.success(), text(&out.stdout), text(&out.stderr))
}

#[test]
fn help_is_printed_and_mistakes_are_explained() {
    let (ok, said, _) = run("--help");
    assert!(ok && said.starts_with("Tvio desktop simulator"), "{said}");
    let (ok, _, why) = run("--nonsense");
    assert!(!ok && why.contains("did not expect \"--nonsense\""), "{why}");
}
