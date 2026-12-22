# Performance

A home screen is opened more than any other app, and often on the cheapest hardware in
the house. Tvio aims for three things:

1. **Open quickly**, including the first time after power-on.
2. **Never miss a frame** while a button is held, on an OpenGL ES 2.0 box.
3. **Cost nothing when left alone**: no frames, no timers, no processor time.

## What does it

| Choice | Why |
|---|---|
| Rust core, no garbage collector | No pauses while moving; one optimised binary with link-time optimisation across crates |
| One OpenGL ES 2.0 path | Every TV chip has it. With one texture read per pixel, newer APIs wouldn't be faster, only another path to test |
| Rounded corners baked into artwork; shapes from one atlas | Rounded corners and rings cost nothing on the GPU, which matters most on weak chips |
| Whole screen rebuilt as a couple of hundred quads, in a few draw calls | Simpler and cheaper than tracking what changed |
| Springs solved in closed form | A late frame skips ahead rather than slowing the movement down |
| Nothing drawn while idle | `next_frame` returns *idle*; the drawing thread sleeps until a message arrives |
| First picture from saved lists | Laid out before Android has been asked anything |
| Glyphs outlined on first use | Nothing rasterised at start-up that isn't on screen |
| Artwork budget of 10, 16 or 24 MB by device memory | Stays well inside what low-memory boxes can spare, and shrinks when Android asks |
| No AndroidX, Kotlin or Play services; native code uncompressed and 16 KB aligned | Small app (about 4.5 MB for four processor types), nothing extra to load, mapped straight from the package |

## Measuring

```sh
cargo xtask tv bench            # Tvio itself, built exactly like a release
cargo xtask tv probe            # the graphics chip, offscreen, at any size
cargo xtask tv compare          # Tvio against other launchers: see BENCHMARK.md
cargo xtask sim                 # then F3 for the performance overlay
```

**`tv bench`** holds buttons down as a remote does, along a row, up and down a grid and
through menus, and counts frames that missed the screen's refresh. It then leaves Tvio
alone for ten seconds and counts frames drawn and processor time used, and measures seven
cold starts from nothing to the first picture.

**`tv probe`** draws Tvio's scenes offscreen, compares them with the reference renderer,
and times the GPU at each size asked for, such as `tv probe 1920x1080 3840x2160`. It works
while the television is asleep, and is how 4K is checked on emulators that can't show it.

**`tv compare`** measures Tvio and other launchers in the same way, using only what
Android itself reports, and writes [BENCHMARK.md](BENCHMARK.md). It fetches each launcher
from its maker, gives them all the same made-up apps, gets each past its first start by
declining everything, and measures them in turns. It needs Android 12 or later. Given
package names instead, such as `tv compare com.example.launcher`, it measures those as
they are installed.

Cold starts are measured with something else on screen, because before Android 10,
stopping the app in front makes Android start it again at once, and the next start isn't
cold at all.

## Results so far

Only on emulators. The full reports are in [DEVICES.md](DEVICES.md).

| Emulator | Pictures right | Cold start | Memory | Left alone | Most processor time for one frame | Late frames while moving |
|---|---|---|---|---|---|---|
| Android 6.0 | 23 of 23 | 252 ms | 9 MB | 0 frames, 0 ms a minute | 1.6 ms | 7 of 627 |
| Android 9 | 23 of 23 | 388 ms | 23 MB | 0 frames, 0 ms a minute | 3.3 ms | 3 of 606 |
| Google TV, Android 14 | 23 of 23 | 565 ms | 24 MB | 0 frames, 0 ms a minute | 2.7 ms | 159 of 499 |
| Google TV, Android 16 | 23 of 23 | 711 ms | 27 MB | 0 frames, 0 ms a minute | 3.5 ms | 96 of 556 |

Emulators draw with the computer's graphics card (here an RTX 2080 Ti) and run x86 code
on a desktop processor, so these figures say nothing about a real television's speed.

- **Processor time per frame** stays far below the 16.7 ms a 60 Hz screen allows.
- **Nothing is drawn while idle**, on every version.
- **Late frames** on the two Google TV images: Tvio's own processor work never took more
  than 3.5 ms for a frame, so they most likely come from the emulator's translated
  graphics or from the computer, which was busy with other programs at the time. Those
  images also run far more of Google's services. An earlier run of the same Android 14
  image had 11 late frames out of 644. A real device will tell.

Reports from real devices are what's missing; see [devices/README.md](../devices/README.md).

## A spotlight that turns by itself

This is the one setting that breaks "nothing drawn while idle", which is why it is off
unless chosen. With it on, Tvio sleeps until the next turn is due, draws the turn, and
sleeps again: one short run of frames per turn and nothing in between. It waits while
buttons are being pressed, while a menu is open, while no spotlight is wholly on screen
and while Tvio is out of sight.

What a minute of it costs, counted by the headless test
`a_turning_spotlight_wakes_once_a_turn_and_only_briefly` with the spotlight that has focus
on screen, the dearest case, since the room's light follows its front card:

| Turns | Frames a minute | With reduced motion |
|---|---|---|
| Every 5 seconds | about 456 (38 a turn) | 12 (one a turn) |
| Every 8 seconds | about 285 | 7 or 8 |
| Every 12 seconds | about 190 | 5 |

That is about an eighth of what a 60 Hz screen would draw in the same minute every
5 seconds, and a twentieth every 12. The figures for 8 and 12 seconds follow from the cost
of one turn; `tv bench` does not yet measure this setting on a device.

## Compared with other launchers

On the same Android 16 emulator, with the same 40 made-up apps, Tvio opened in 441 ms
against 462 to 920 ms for Projectivy, FLauncher and TV Launcher. It used 108 ms of
processor time for each second of movement against 161 to 524 ms, and 20 MB of memory
against 28 to 86 MB. FLauncher moved more smoothly: 96.8 % of refreshes had a new picture,
against Tvio's 90.0 %. The whole table, the method and how to run it again are in
[BENCHMARK.md](BENCHMARK.md).

## Things to watch

- **Grids at 4K** on the emulator's translated OpenGL take up to about 17 ms for the worst
  frame, because every call crosses into the host's driver. Most Android TV devices draw
  their interface at 1080p even on a 4K screen, but some don't, and those need a report.
- **The weakest chips**, such as the Mali-450 in older Amlogic boxes, haven't been
  measured at all.
