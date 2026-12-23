# Testing

Tvio can be tested in four places, from quickest to most real:

| Where | Command | Needs |
|---|---|---|
| Tests on this computer | `cargo xtask check` | Rust; the Android SDK for its last steps |
| A window on this computer | `cargo xtask sim` | Rust and a graphics card |
| A television emulator | `cargo xtask emu 34`, then `cargo xtask tv ...` | The Android SDK and a TV system image |
| A real television, box or stick | `cargo xtask tv ...` | Developer options switched on |

`cargo xtask doctor` says what's missing and how to get it.

The same scripted **scenarios** run in all of them. They're in [scenarios/](../scenarios), one
`.tvio` file each:

```text
# Add the first app to Favourites.
press down
hold ok
press down
press ok
expect card "Favourites" "Lantern"
snap favourite-added
```

Each `snap` is a picture. The pictures in `scenarios/expected` are drawn by the reference
renderer, [tvio-soft](../crates/tvio-soft), which follows OpenGL's rules in plain Rust. A
graphics chip that draws something different is wrong. Scenarios use a made-up catalogue
with generated artwork, so they never depend on what's installed.

## On this computer

```sh
cargo xtask check     # formatting, Clippy, every test, the Android build, Android's lint,
                      # and whether docs/DEVICES.md is up to date
cargo xtask accept    # after a deliberate change to how things look: take the current
                      # pictures as the right ones, then look at what changed in git
cargo xtask coverage  # how much of the code the tests run; fails below 95% of lines
cargo xtask probe     # this computer's graphics card against the reference pictures,
                      # with timings; at 1920x1080, or give sizes: probe 1280x720 3840x2160
```

The tests in `crates/tvio-testkit/tests` run the launcher headless: no window, no GPU, and
time is just a number that moves forward 1/60 s a frame. That makes them exact and quick.

The renderer and the probe are tested on a pretend OpenGL that writes down what it is told,
and the `xtask` commands in a copy of the project with pretend tools, `adb` and a pretend
television among them. None of it needs a graphics card, a device or the network.

`cargo xtask coverage` needs [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov). It
counts the Rust that builds on this computer. It can't see the Rust that only builds for
Android (most of `tvio-android`, and how `tvio-gl` and `tvio-probe` open a context there) or
the Java: the emulator runs and `cargo xtask plugin test` are what check those.

## The simulator

`cargo xtask sim` opens Tvio in a window with the keyboard as the remote. `--help` lists
the options: window size, number of made-up apps, language, slow artwork, a settings file.

| Key | Remote |
|---|---|
| Arrows | Move |
| Enter | OK; hold it for options |
| Esc, Backspace | Back |
| H, M | Home, Menu |
| Page Up, Page Down | Two rows at a time |
| S, O | Search, Settings |
| 0–9, R G Y B | Number and colour buttons |
| F3 | Performance overlay |
| F5 | Simulate the graphics driver losing everything |
| F11, F12 | Full screen, screenshot |

## Emulators

```sh
cargo xtask emu 34            # Google TV, Android 14
cargo xtask emu 36 --window   # Android 16, in a window you can watch
cargo xtask emu stop          # switch off the emulators started here
```

The first time, install a system image with the SDK manager, for example
`sdkmanager "system-images;android-34;google-tv;x86"`. Tvio's emulators live in
`target/avd` and never mix with your own. Each Android version gets a fixed name: `-s 34`
means the Android 14 emulator.

- Google's **Android 5 (API 21 and 22)** TV images only have a kernel that today's emulator
  can't start. Android 6.0 (API 23) is the oldest that works.
- TV images refuse a screen larger than 1920x1080, so 4K is checked with `tv probe`
  instead, which draws offscreen at any size.
- The Google TV images keep their own home screen, as real Google TV devices do. Use
  `cargo xtask tv home set --button`.
- Emulators draw with your computer's graphics card, so their timings tell you nothing
  about a real chip's speed.

## A real television

1. **Switch on developer options.** On Android TV and Google TV: *Settings, System, About*,
   then select *Android TV OS build* seven times. On Fire TV: *Settings, My Fire TV, About*,
   then select the device name seven times.
2. **Switch on debugging** in *Developer options*: *USB debugging* or *Network debugging*
   (on Fire TV, *ADB debugging*).
3. **Connect.** Over the network: `cargo xtask tv connect 192.168.1.20`, with the
   television's address from its network settings. Newer Google TV devices offer *Wireless
   debugging*, which needs pairing once with `adb pair <address>:<port>` and the code the
   television shows.
4. **Allow this computer** on the television when it asks.

`cargo xtask devices` lists what's connected. When there's more than one, choose with
`-s <name>`.

```sh
cargo xtask tv run          # build, install and open the development build
cargo xtask tv test         # play every scenario on its screen and compare the pictures
cargo xtask tv bench        # cold start, smoothness, memory and use while left alone
cargo xtask tv probe        # the graphics chip against the reference, even while asleep
cargo xtask tv report name  # test and bench, and add the outcome to the device matrix
cargo xtask tv shot a.png   # save what Tvio is showing
cargo xtask tv log          # follow Tvio's messages
cargo xtask tv remove       # uninstall the development build
```

Commands that need the screen refuse when the television is asleep. Add `--wake` to have
them turn it on.

### What the commands change

The **development build** is called *Tvio (dev)*, is the app `app.tvio.dev`, and sits
beside a release build without touching it. Only the development build answers a computer:
it listens on a local socket that `adb forward` reaches, and release builds contain none of
that code.

- `tv bench`, `tv compare` and `tv report` **force-stop** the app they measure, several
  times. Android switches off an app's accessibility services when it's force-stopped, so
  these commands switch them back on afterwards, as they were.
- `tv compare`, without package names, also installs the released Tvio (`app.tvio`), the
  launchers in `bench/launchers.toml` and 40 made-up apps called `bench.app.*`, and clears
  the launchers' data before each run. Use it on an emulator or a television you test on,
  not one whose launcher settings you want to keep. The made-up apps can be removed with
  `adb shell pm uninstall bench.app.amber` and so on, or by wiping the emulator.
- `tv home set` makes Tvio the home app, and remembers the one before. `tv home restore`
  puts it back. On Android 6 and older, the home app can't be chosen from a computer; the
  command says so.
- `tv remove` puts the old home app back first if the development build was the home app.

Nothing else on the television is changed.

### In CI

Every push and pull request runs `cargo xtask check`, the tests and the simulator build on
Windows and macOS, the release build (kept with the run as `tvio-apk`), and `tv test` and
`tv bench` on an Android 16 Google TV emulator. The emulator there draws without a
graphics card (`TVIO_EMULATOR_GPU=swiftshader_indirect`), so its timings are only good for
comparing runs with each other. Every Monday, and when started by hand, the benchmark
workflow runs `tv compare`; see [BENCHMARK.md](BENCHMARK.md). Pushing a tag such as
`v0.1.0` publishes a release signed with the key in the repository's secrets.

## The device matrix

`cargo xtask tv report <name>` runs `tv test` and `tv bench` and writes the outcome to
`devices/results/<name>.toml`. [devices/README.md](../devices/README.md) explains how to
add a device, and [DEVICES.md](DEVICES.md) is the result.

## Things that can't be checked automatically

These need a person with a remote:

- **The Home button** on each kind of device: as the home app, through *Catch the Home
  button*, after a reboot, and after Tvio has been force-stopped.
- **Continue watching** with real streaming apps: posters, progress and resuming.
- **Screen readers**: TalkBack is on the Google TV emulator image, but not on every
  television.
- **Remote controls** from different makers: some send their own key codes for buttons
  such as Settings or the colour buttons.
- **Picture and sound** after waking from standby, and HDMI inputs on televisions that
  have them.
