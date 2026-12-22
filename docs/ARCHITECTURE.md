# Architecture

Tvio is a Rust workspace. Almost everything happens in a platform-free core. The Android
app is that core plus a thin native layer and about 1,500 lines of Java.

```
                     ┌──────────────────────────────┐
  remote buttons ───▶│ tvio-core                    │───▶ frame: one backdrop and
  apps, inputs,      │ launcher, layout, text,      │     a flat list of textured quads
  programmes ───────▶│ animation, settings, menus   │───▶ effects: open this app, save
  the time ─────────▶│ (no clock, files, threads    │     that, fetch this artwork
                     │  or GPU of its own)          │
                     └──────────────────────────────┘
                                   │ frames
              ┌────────────────────┼─────────────────────┐
              ▼                    ▼                     ▼
          tvio-gl              tvio-soft             tvio-testkit
     OpenGL ES 2.0 on the   reference renderer in   scenarios, headless
     TV, the simulator and  plain Rust: the         runs, picture comparison,
     the probe              definition of correct   the link to a television
```

## Crates

| Crate | What it is |
|---|---|
| [tvio-core](../crates/tvio-core) | The launcher: model, navigation, layout, text, animation, settings, menus. No platform code |
| [tvio-gl](../crates/tvio-gl) | Draws frames with OpenGL ES 2.0, binding only the few dozen functions it uses |
| [tvio-soft](../crates/tvio-soft) | Reference renderer. Draws the same frames following OpenGL's sampling and blending rules |
| [tvio-android](../crates/tvio-android) | The native half of the app: JNI, EGL, vsync, the drawing thread and the worker |
| [tvio-desktop](../crates/tvio-desktop) | The simulator: Tvio in a window, with the keyboard as the remote |
| [tvio-probe](../crates/tvio-probe) | Checks a graphics chip against the reference and times it, offscreen |
| [tvio-testkit](../crates/tvio-testkit) | Made-up catalogue, scenarios, headless runner, pictures, and the development link |
| [xtask](../xtask) | `cargo xtask`: builds, emulators, testing and measuring on devices, the device matrix |

The Java in [android/java/app/tvio](../android/java/app/tvio) does what only Java can:
listing apps and inputs, reading Watch Next, opening apps, the accessibility service for
the Home button, picking files, and drawing text in scripts the bundled font lacks.

## The core

[launcher.rs](../crates/tvio-core/src/launcher.rs) never reads a clock. The host passes
the time in with each button and each frame, and takes effects out. The same code
therefore runs on a television, in a window and inside a unit test, and a test can jump to
any instant.

Each frame, [draw.rs](../crates/tvio-core/src/draw.rs) rebuilds the whole screen as quads:
a couple of hundred of them cost less than working out which to keep. Every quad samples
one texture and multiplies it by a colour:

- **Card artwork** is resized once to the size it's shown at, with its rounded corners
  baked in ([art.rs](../crates/tvio-core/src/art.rs)).
- **Everything else** comes from one 1024x1024 coverage texture holding glyphs, icons,
  corners, focus rings and glows ([atlas.rs](../crates/tvio-core/src/atlas.rs)). A rounded
  panel is nine quads; there are no distance fields and no clipping on the GPU.

So each pixel costs a single texture read, which the oldest OpenGL ES 2.0 boxes manage
many times over, and the GPU and the reference renderer share one definition of correct.

**Animation** ([anim.rs](../crates/tvio-core/src/anim.rs)) uses critically damped springs
solved in closed form. Where something is depends only on elapsed time, so a late frame
skips ahead instead of slowing the whole movement down.

**Idle**: `next_frame` answers *now*, *at this time* (a clock tick, a toast ending, a
spotlight's next turn) or *idle*. While idle nothing is drawn and no timer runs.

**Text** ([text.rs](../crates/tvio-core/src/text.rs)) is laid out by the core and its
glyphs outlined on first use, from Atkinson Hyperlegible Next, or Sora and JetBrains Mono in
the Halo layout ([halo.rs](../crates/tvio-core/src/halo.rs)). Strings the font can't show
in full (Cyrillic, Arabic, CJK, emoji and so on) go to the host, which uses Android's own
text system, and come back as pictures.

**Sizes** ([metrics.rs](../crates/tvio-core/src/metrics.rs)) are designed on a 1920x1080
canvas and scaled to the size Android draws its interface at: 720p boxes, 4K panels and
16:10 projectors alike. The palette's colours travel with them.

**Themes** ([config.rs](../crates/tvio-core/src/config.rs)) are named sets of appearance
settings, not a separate mechanism: choosing one sets the palette, accent, backdrop and
cards, and a look that matches no theme is the user's own.

**A spotlight** is a row laid out another way: its scroll counts cards rather than pixels,
its front card has art made at its own, larger size under a key of its own, and the cards
behind are sorted on the stack, so turning it allocates nothing.

**Interface text** is in [i18n](../crates/tvio-core/i18n), one plain text file per language.

## On Android

```
 Java main thread                Rust drawing thread              Rust worker
 ────────────────                ───────────────────              ───────────
 window, buttons ──messages──▶   owns the launcher and GPU  ──▶   decodes and resizes
 lists of apps, inputs,          sleeps until something           artwork, caches it,
 programmes                      moves; draws on vsync            saves files
          ◀──── effects: open an app, show a system dialog, fetch art ────
```

- The **drawing thread** ([engine.rs](../crates/tvio-android/src/engine.rs)) owns the
  launcher, the EGL context and the textures. It sleeps until a message or a due time.
  Frames are paced by Android's Choreographer, or before Android 7, which has no way to
  ask for it from native code, by waiting for a free buffer. When something starts moving
  after a rest, the first frame is drawn at once.
- The **worker** ([worker.rs](../crates/tvio-android/src/worker.rs)) makes and caches
  artwork and writes files, away from the drawing thread.
- **Start-up**: the last lists of apps, inputs, programmes and plugin rows are saved as plain text.
  The first picture is laid out from them before Android has been asked anything, then
  updated when the fresh lists arrive.
- **Memory**: artwork may use 10, 16 or 24 MB of graphics memory, depending on how much
  the device has. Tvio drops artwork that's off screen when Android asks it to free memory.
- **Crash recovery**: Tvio counts starts that crash within five seconds of the first
  picture. If that keeps happening, it first starts without its saved lists and artwork,
  and then, if that didn't help, sets its settings aside as `config.bad.json` and starts
  with the defaults. Being force-stopped doesn't count as a crash.
- **Plugins** ([Plugins.java](../android/java/app/tvio/Plugins.java)): apps with a
  content provider answering to `app.tvio.action.PLUGIN`. The core says which ones the user
  switched on (`Effect::Plugins`); Java reads only those, on a thread of its own and through
  unstable provider clients, and sends their rows as text like every other list. See
  [PLUGINS.md](PLUGINS.md).
- **The Home button**: Tvio can be the home app. On televisions that keep their own home
  screen, an accessibility service sees the Home button and brings Tvio forward. It also
  opens the apps given to the remote's app buttons, and leaves the television's own home
  screen alone when voice search has brought it up.
- **Development builds** add a link ([devlink.rs](../crates/tvio-android/src/devlink.rs))
  that a computer reaches through `adb forward`: one line of text per request, such as
  `press down` or `snap`. Release builds don't contain it.

## Building without Gradle

[xtask/src/apk.rs](../xtask/src/apk.rs) calls the SDK's tools directly: Cargo with the
NDK's linker for each of the four kinds of processor, `javac` and `d8` for the Java,
`aapt2` for the manifest and resources, its own zip writer for the package with native
libraries stored uncompressed and aligned to 16 KB, and `apksigner`. There's so little
Java that a build system would be most of the project and most of the waiting.

The app needs nothing beyond Android itself: no AndroidX, no Kotlin, no Google Play
services. It supports Android 5.0 (API 21) and up, and targets API 36.
