---
name: tvio-benchmark
description: Rerun, update or explain Tvio's launcher benchmark (Tvio against Projectivy, FLauncher and TV Launcher), locally on an emulator or in CI, and publish the results to docs/BENCHMARK.md and the site. Use when asked to benchmark, compare launchers, refresh the comparison, add a launcher to it, or update a competitor's version.
---

# Tvio's launcher benchmark

Everything runs through `cargo xtask`. The method, figures and their meaning are in
`docs/BENCHMARK.md`, which is generated: never edit it by hand.

| What | Where |
|---|---|
| Launchers compared, their official download addresses and SHA-256 | `bench/launchers.toml` |
| Results, one file per device | `bench/results/<name>.toml` |
| Measuring | `xtask/src/compare.rs` |
| Getting a launcher past its first start (always refusing every request) | `xtask/src/firstrun.rs` |
| The 40 made-up apps every launcher shows | `xtask/src/catalogue.rs` |
| Weekly CI run, also started by hand | `.github/workflows/benchmark.yml` |

## Rules

- Run on emulators only. Never use the owner's own television (it may show in `adb devices`):
  always pass `-s emulator-<port>`. A real TV only if the owner asks for it in this session.
- Download launchers only from their makers' release pages (GitHub releases, F-Droid), and only
  files whose checksum is pinned in `bench/launchers.toml`. `cargo xtask tv compare` checks it.
  Adding a new launcher means a new download: ask the owner first, naming the file, source and size.
- Google TV's own home screen stays out: without an account it shows three buttons.
- Results come from an emulator on one computer. Always say so wherever they are shown.

## Rerun locally (about 20 minutes for 3 rounds)

```sh
cargo xtask emu stop                                # start from a fresh emulator: a long-running one
cargo xtask emu 36                                  # slows down. Android 16 Google TV, x86_64
cargo xtask tv -s emulator-5632 compare             # 3 rounds; writes bench/results/emulator-api-36.toml
cargo xtask emu stop
```

The command also rewrites `docs/BENCHMARK.md`. Options: `--rounds 5`, `--only tvio,flauncher`,
`--name <id>`. On Windows run a copy of the binary (`cp target/debug/xtask.exe target/xt.exe`) and
redirect output to a file rather than piping it: the emulator keeps a pipe open and the shell waits.

Close what you can on the computer first (Docker, other emulators, builds). If one launcher
suddenly fails to open "within Android's ten seconds" again and again, the emulator has slowed
down: restart it and run again rather than accepting the result. If something about a run is
worth knowing (a busy computer, one slow round), add `note = "..."` under `apps = ...` in the
results file and run `cargo xtask benchmark`; the note appears above that run's table.

FLauncher ships no 32-bit x86 build, so x86 emulators (API 34 and older images) cannot run it; use
`--only tvio,projectivy,tv-launcher` there. Comparing needs Android 12 (API 31) or later.

## Rerun in CI

```sh
gh workflow run benchmark -R Mansour-J/tvio -f rounds=3
gh run list -R Mansour-J/tvio --workflow benchmark --limit 1
gh run download <run id> -R Mansour-J/tvio -n benchmark-results -D target/ci-bench
```

Copy `ci-emulator-api-36.toml` into `bench/results/` and run `cargo xtask benchmark` to publish it.
CI's emulator draws without a graphics card, so its figures differ from a desktop's.

## Update a launcher's version

1. Find the new release and its checksum, for example
   `gh api repos/osrosal/flauncher/releases/latest --jq '.assets[] | .name + " " + .digest'`, or
   F-Droid's `index-v1.json` for F-Droid apps.
2. Change `version`, `url` and `sha256` in `bench/launchers.toml` (ask the owner before
   downloading a launcher that is not already in the list).
3. Rerun, then check the first-run handling still works: if a launcher added new welcome pages
   or questions, `firstrun.rs` may need a new refusal word.

## After a rerun

1. Read the new table in `docs/BENCHMARK.md` and compare it with the previous results
   (`git diff bench/results`). Look into large changes before publishing them. Each figure is
   kept per round in the results file; a single odd round shows up as a wide range in brackets.
2. Update the comparison on the site (`site/index.html`, the Speed section) and the summary in
   `docs/PERFORMANCE.md` if the figures changed.
3. `cargo xtask check` (it fails if docs/BENCHMARK.md is stale), then commit.
