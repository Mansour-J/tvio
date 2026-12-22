<!-- Made by `cargo xtask benchmark` from bench/. Change those files, not this one. -->
# How Tvio compares

Tvio measured against other launchers for Android TV and Google TV, on the same device, in the same way. Run it yourself with `cargo xtask tv compare`; the [method](#how-it-is-measured) says exactly what happens.

## Television emulator, Android 16 (API 36)

Measured 2026-12-22 as `emulator-api-36`: 1920x1080, 60 Hz, 1.9 GB of memory, x86_64 processor, 3 rounds, 40 made-up apps installed. The emulator ran on AMD Ryzen 9 3950X 16-Core Processor, 32 threads.

The computer was also running other programs at the time. The third round was slower for three of the four launchers, which is where the longest starts and the lowest smoothness come from.

| Launcher | Version | Opens in | Smoothness | Processor, moving | Processor, idle | Redraws, idle | Memory | Size |
|---|---|--:|--:|--:|--:|--:|--:|--:|
| Tvio | 0.1.0 | 441 ms (336–560) | 90.0 % (71–97) | 108 ms/s | 0 ms/min | 0/min | 20 MB | 1.3 MB |
| Projectivy Launcher | 4.74 | 697 ms (553–4922) | 84.6 % (51–85) | 445 ms/s | 90 ms/min | 0/min | 86 MB | 11.0 MB |
| FLauncher | 2025.07.001 | 920 ms (761–2024) | 96.8 % (96–97) | 524 ms/s | 330 ms/min | 54/min | 86 MB | 10.6 MB |
| TV Launcher | 1.6.3 | 462 ms (396–4146) | 72.4 % (51–81) | 161 ms/s | 0 ms/min | 0/min | 28 MB | 1.1 MB |

TV Launcher shows only the apps picked for it, and took 14; the others show every app, so it had less to draw.

An emulator borrows the computer's processor and graphics card, so these figures are not what a television would show. What holds is how the launchers compare with each other on the same machine.

## What the figures mean

Each figure is the middle value of all rounds; for start-up and smoothness, which vary most, the lowest and highest follow in brackets. Lower is better, except for smoothness.

- **Opens in**: from nothing running to the launcher's first picture, as Android times it (`am start -W`). Some launchers are still filling their screen then.
- **Smoothness**: of the screen's refreshes while a button was held, the share that had a new picture ready. A launcher that is not moving draws nothing, and that does not count against it.
- **Processor, moving**: processor time the launcher used for each second a button was held.
- **Processor, idle** and **Redraws, idle**: what it did while nobody touched anything, from the fifth to the twenty-fifth second after the last button. A clock on screen redraws once a minute. What is highlighted then can matter: in Projectivy Launcher the glow around a highlighted app pulses, about 30 pictures a second for as long as it stays highlighted, while a highlighted button in its top bar draws nothing. A held button moves the highlight as far as the launcher keeps up with, so where it ends is not the same every round, and a launcher like that can redraw in one round and not the next. A screenshot from the end of each idle period is kept in target/bench/idle/, and in CI with the results, to show what was on the screen.
- **Memory**: all of the launcher's processes, as Android counts it (`dumpsys meminfo`, PSS).
- **Size**: the app's files on the device.

## How it is measured

1. 40 made-up apps with banners are installed, so that each launcher has the same library to show.
2. Each launcher's data is cleared, and Android compiles it the way it does overnight, so a newly installed launcher is not at a disadvantage.
3. Its first-start pages are gone through with the remote's buttons. Every question gets the answer that shares least: "No", "Don't allow", "Cancel". A launcher that starts with an empty screen gets every app ticked.
4. Then, in rounds, each launcher in turn, a different one first each round:
   - five cold starts, each after the launcher was stopped completely;
   - a made-up remote, which Android cannot tell from a real one, holds Down, Right, Left and Up for a second each: once for practice, then twice measured;
   - 20 seconds left alone, then its memory.
5. Every other launcher is stopped while one is measured, and the figures come from Android itself: `am start`, SurfaceFlinger's frame times, `/proc` and `dumpsys meminfo`. Nothing inside a launcher is measured or changed.

The code is in [xtask/src/compare.rs](../xtask/src/compare.rs) and [xtask/src/firstrun.rs](../xtask/src/firstrun.rs).

## The launchers

Tvio is built from this repository, as released. The others come from their makers' release pages, and each file is checked against the checksum in [bench/launchers.toml](../bench/launchers.toml) before it is installed.

| Launcher | Version | Licence | From |
|---|---|---|---|
| Projectivy Launcher | 4.74 | Proprietary; free, with paid extras | [github.com](https://github.com/spocky/miproja1/releases/tag/4.74) |
| FLauncher | 2025.07.001 | GPL-3.0 | [github.com](https://github.com/osrosal/flauncher/releases/tag/v2025.07.001) |
| TV Launcher | 1.6.3 | GPL-3.0-or-later | [f-droid.org](https://f-droid.org/packages/com.tvlauncher/) |

Google TV's own home screen is not in the list. Without a Google account it shows three buttons and nothing else, which says nothing about how it does in daily use, and an account cannot be part of a test anyone can repeat.

## Running it

```sh
cargo xtask emu stop          # start from a freshly started emulator: memory fills up over time
cargo xtask emu 36            # an Android 16 television emulator; or connect a television
cargo xtask tv compare        # about 20 minutes; adds bench/results/<device>.toml
cargo xtask benchmark         # remakes this page from bench/
```

`--rounds 5` measures longer; `--only tvio,flauncher` measures fewer; `--name my-tv` names a real television's results. To compare a newer version of a launcher, change its entry in bench/launchers.toml. CI runs the same comparison every week on an emulator and keeps the results with the run.
