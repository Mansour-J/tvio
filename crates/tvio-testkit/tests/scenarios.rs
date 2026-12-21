//! Plays every file in `scenarios/` and compares its screenshots with the saved ones.
//!
//! After an intended visual change, accept the new pictures with `cargo xtask accept`
//! and look at them in the diff before committing.

use std::path::{Path, PathBuf};
use tvio_testkit::picture::Tolerance;
use tvio_testkit::{Headless, Picture, Scenario};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn play(scenario: &Scenario, accept: bool) -> Result<(), String> {
    let mut wrong = Vec::new();
    for (name, got) in scenario.pictures(&mut Headless::new(1280, 720))? {
        let saved = root().join(format!("scenarios/expected/{name}.png"));
        if accept {
            got.save(&saved)?;
        } else if let Err(e) =
            got.check_or_save(&Picture::load(&saved)?, Tolerance::EXACT, &root().join("out/failed"), &name)
        {
            wrong.push(format!("{name}: {e} (see out/failed)"));
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n")) }
}

#[test]
fn every_scenario_plays_out_as_written() {
    let accept = std::env::var_os("TVIO_ACCEPT").is_some();
    let all = Scenario::load_all(&root().join("scenarios")).unwrap();
    let failures: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = all.iter().map(|one| s.spawn(move || play(one, accept))).collect();
        runs.into_iter()
            .filter_map(|r| r.join().unwrap_or_else(|_| Err("panicked; see above".into())).err())
            .collect()
    });
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}
