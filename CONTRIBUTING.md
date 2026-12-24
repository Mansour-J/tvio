# Contributing

Thank you for helping. The most useful things right now, roughly in order:

1. **A report from a real device.** Nothing has been run on real hardware yet.
   [devices/README.md](devices/README.md) explains how: one command, then a pull request.
2. **Problems you've found**, with the device and its software version.
3. **Translations** of the interface.
4. Fixes and features.

## Reporting a problem

Please say:

- the device, and its software version (*Settings, System, About*);
- Tvio's version (*Settings, About and diagnostics*);
- what you did, what you expected, and what happened instead.

If you can connect a computer, `cargo xtask tv log` shows Tvio's messages, and
`cargo xtask tv shot problem.png` saves what's on screen.

## Getting set up

You need Rust (stable), and for the Android app also a Java development kit (17 or
later), the Android SDK with build tools 36, platform 36 and NDK 27, and the four Android
Rust targets. `cargo xtask doctor` checks all of it and says how to get what's missing.

```sh
cargo xtask sim      # try changes in a window
cargo xtask check    # what every pull request must pass
```

[docs/TESTING.md](docs/TESTING.md) covers emulators and televisions, and
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) how the code fits together.

## Changes to code

- Run `cargo xtask check` before sending a pull request. CI runs the same command.
- Logic belongs in `tvio-core`, where it can be tested without a device. Add a scenario in
  [scenarios/](scenarios) or a test in `crates/tvio-testkit/tests` for behaviour you
  change.
- If you change how something looks on purpose, run `cargo xtask accept` and check the
  changed pictures in `scenarios/expected` before committing them.
- Keep the Java small. It's there only for what native code can't reach.
- Performance is a feature. If a change could affect it, run `cargo xtask tv bench` before
  and after, and put both in the pull request.
- Comments say why, in plain words.

## Translations

Interface text lives in [crates/tvio-core/i18n](crates/tvio-core/i18n), one file per
language, named by its language tag in lower case (`de.txt`, `pt-br.txt`).

1. Copy `en.txt` and translate the text after each ` = `. Keep it short: it's read from
   across a room. A regional file, like `en-us.txt`, only needs the lines that differ.
2. Add a line for the file to `FILES` at the top of
   [strings.rs](crates/tvio-core/src/strings.rs).
3. Look at it with `cargo xtask sim --locale de`, and run `cargo xtask check`: a test
   makes sure every line matches one in `en.txt`, with the same blanks.

## The benchmark

[docs/BENCHMARK.md](docs/BENCHMARK.md) compares Tvio with other launchers. To add one, or
a newer version, give its entry in [bench/launchers.toml](bench/launchers.toml) an address
on its maker's own release page and the file's SHA-256, then run `cargo xtask tv compare`
on an emulator and commit the new file in `bench/results/` with the remade page. Results
from a real television are welcome too: `--name` names them.

## The backlog

[docs/BACKLOG.md](docs/BACKLOG.md) lists what is being worked on, what comes next and what
is done. To add or move an item, edit that file and run `cargo xtask backlog`, which remakes
the board in `docs/backlog.html`; commit both. Picking something from Next is a good way in.

## The product page

The page at https://tvio.mansour.co.nz is the plain files in `site/`, published by Netlify
when they change on `main`. Its pictures of Tvio are drawn by Tvio itself: after a change
that shows, run `cargo xtask pictures`, which needs Python with Pillow
(`pip install pillow`) and ffmpeg, and commit the new files in `site/img/`. The video on the home page
is made the same way by `cargo xtask film`; add `--draft` for a small,
quick one to look at first. The films and apps in both are real, with pictures that anyone may
show, credited in `xtask/film/CREDITS.md`; never add a picture without checking its licence.
That file also says which apps are shown by name only. Both commands also
update the `?v=` codes in the pages, which make browsers fetch a changed file straight away; if you
change a file there by hand, run `cargo xtask site`. The page has no
scripts; keep it that way, since its security policy blocks them.

## Licence

Tvio is dual licensed under MIT or Apache-2.0. Unless you say otherwise, anything you
contribute for inclusion in Tvio, as defined in the Apache-2.0 licence, is dual licensed
the same way, without any additional terms or conditions.
