# Tvio

A home screen for Android TV and Google TV that stays out of the way: it opens quickly,
moves smoothly on cheap boxes, and does nothing at all while you're not using it.

Tvio is free and open source. It has no accounts, no adverts and no analytics, and it
doesn't recommend anything.

> **Status: 0.1.2, in use on two Google TV devices.** The automated checks have run on Google's
> TV emulators (Android 6.0, 9, 14 and 16) and on desktop graphics cards.
> [docs/DEVICES.md](docs/DEVICES.md) says what has been checked where. A report from your
> device is the most useful contribution you can make: see
> [devices/README.md](devices/README.md).

## What it does

- **Rows you arrange.** Favourites, Continue watching, Inputs, Apps and Phone apps to begin
  with, plus rows of your own. Each row is one line or a grid. Apps can be sorted by name,
  by how often you use them, or by hand.
- **Continue watching**: what you were part way through, from apps that publish it to
  Android's Watch Next list. Android asks you once for permission.
- **Hold OK on an app** to favourite, move, hide, lock with a PIN, add to a row, give it a
  number, colour or app button on the remote, see its info, or uninstall it.
- **Themes**: Lamp, Midnight, Forest, Cinema, Halo, Playroom and the light Linen set
  colours, accent, backdrop and cards in one go. Change any part and it becomes your own.
- **The Halo layout**: titles in a ring with everything about the one in front beside them,
  and your apps in a dock below. Choose it under Appearance, Layout, or with the Halo theme.
- **Appearance**: colours, card size, corners, accent and focus colour, backdrop, a picture
  of your own, app names, screen margin and reduced motion.
- **Spotlight**, if you want it: a row of titles shown as one large card with the next ones
  fanned out behind it, and the details beside it. Off until you turn it on. It can also
  move on to the next title by itself every 5, 8 or 12 seconds, if you ask it to.
- **Plugins**: other apps can offer rows of titles. **Watched Lately** brings what you were
  part way through on Plex, Jellyfin, Emby, Kodi and Stremio. Nothing from a plugin shows
  until you switch it on. See [docs/PLUGINS.md](docs/PLUGINS.md).
- **Home button**: Tvio can be the home app, or catch the Home button on televisions that
  keep their own home screen (most Google TV devices do).
- **Open at start-up**: open an app once each time the television starts.
- **Backup**: rows and settings to a readable JSON file, and back.
- **Screen tests**: patterns for setting up a television or projector.
- **Screen readers**: Tvio tells TalkBack where the focus is, in rows, menus and settings.
- **Any language**: interface text lives in [crates/tvio-core/i18n](crates/tvio-core/i18n).
  App names in any script are drawn by Android's own text system when the bundled font
  doesn't have them.

## How it stays fast

- Everything on screen is drawn by a small Rust core through OpenGL ES 2.0, one code path
  on every device. Card artwork is resized once, with its rounded corners baked in, so each
  pixel costs a single texture read even on the oldest boxes.
- Animations are springs solved exactly, so a dropped frame skips ahead instead of slowing
  everything down.
- When nothing moves, nothing is drawn: no timers and no polling.
- The first picture comes from a snapshot saved last time, before Android has been asked
  for anything.
- The app is about 4.5 MB for all four kinds of processor, with no AndroidX or Kotlin.

[docs/PERFORMANCE.md](docs/PERFORMANCE.md) has the details and how to measure them.

## Installing

[tvio.mansour.co.nz/install](https://tvio.mansour.co.nz/install.html) has it step by step,
with just the remote: get Downloader on the TV and type `tvio.mansour.co.nz/get`. That
address points at the newest release's `tvio.apk`, and every
[release](https://github.com/Mansour-J/tvio/releases) lists its checksums.

To build one yourself:

```sh
cargo xtask doctor          # says what's missing and how to get it
cargo xtask apk --release   # out/tvio-0.1.2.apk
```

Without your own signing key, the release build is signed with the project's test key and
says so. To sign with yours, set `TVIO_KEYSTORE`, `TVIO_KEYSTORE_PASSWORD` and
`TVIO_KEY_ALIAS`.

For Google Play, `cargo xtask bundle` makes `out/tvio-0.1.2.aab`, signed with the same key and
offered to televisions only. It needs Google's
[bundletool](https://github.com/google/bundletool/releases): set `TVIO_BUNDLETOOL` to its file.

Install it with `adb install out/tvio-0.1.2.apk`, or copy it to the television and open it
with a file manager.

### Making it the home screen

Open Tvio's **Settings, Home button**.

1. **Choose home app** opens Android's own list of home apps. Pick Tvio. This works on
   many Android TV devices.
2. If the Home button still opens the old home screen, as on most Google TV devices, turn
   on **Catch the Home button**. This uses an accessibility service. Android tells it which
   app comes to the front and which remote buttons are pressed; it acts only on Home
   and on app buttons, such as YouTube's, that you have given an app in Tvio, and lets
   every other button through. It can't read what's on screen.

Things to know:

- **Android 13 and later** may refuse to switch on accessibility services for apps that
  didn't come from an app store. Open the system's App info page for Tvio, choose *Allow
  restricted settings* from its menu, then try again.
  ([Google's explanation](https://support.google.com/android/answer/12623953))
- **Force-stopping Tvio** (from App info, or by an app that "cleans" memory) makes Android
  switch the service off. Tvio notices the next time it opens and tells you.
- **Television updates** have changed how the Home button works before. If an update
  breaks it, please [open an issue](CONTRIBUTING.md#reporting-a-problem) with the device
  and its software version.
- **Amazon Fire TV** devices with Vega OS can't run Android apps at all.

## Privacy

Tvio keeps everything on the device. It asks for network access only to fetch posters for
Continue watching, and fetches nothing else. Backups are files you choose to save. The whole
policy is at [tvio.mansour.co.nz/privacy](https://tvio.mansour.co.nz/privacy.html).

## For developers

Tvio is a Rust workspace, plus about 1,500 lines of Java for the parts of Android that only
Java can reach. There's no Gradle: `cargo xtask` drives the Android SDK's tools directly.

```sh
cargo xtask sim             # Tvio in a window, the keyboard as the remote
cargo xtask check           # formatting, lints, tests and an Android build
cargo xtask emu 34          # a Google TV emulator, set up on first use
cargo xtask tv run          # build, install and open on a television or emulator
cargo xtask tv test         # play the scenarios there and compare every picture
cargo xtask tv plugin       # build the plugins and install them there
cargo xtask                 # everything else
```

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how the pieces fit together
- [docs/TESTING.md](docs/TESTING.md): testing on a computer, an emulator or a television
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md): what keeps it fast, and how to measure it
- [docs/BENCHMARK.md](docs/BENCHMARK.md): Tvio measured against other launchers
- [docs/PLUGINS.md](docs/PLUGINS.md): writing a plugin that gives Tvio rows of titles
- [docs/DEVICES.md](docs/DEVICES.md): the device support matrix
- [docs/BACKLOG.md](docs/BACKLOG.md): what is being worked on and what comes next; also as
  a board, [docs/backlog.html](docs/backlog.html)
- [CONTRIBUTING.md](CONTRIBUTING.md): how to help

## Licence

Tvio is licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT licence ([LICENSE-MIT](LICENSE-MIT))

at your option.

The bundled typefaces are under the SIL Open Font License 1.1: Atkinson Hyperlegible Next
([OFL.txt](assets/fonts/OFL.txt)), and for the Halo layout, Sora
([Sora-OFL.txt](assets/fonts/Sora-OFL.txt)) and JetBrains Mono
([JetBrainsMono-OFL.txt](assets/fonts/JetBrainsMono-OFL.txt)).

Unless you say otherwise, anything you contribute for inclusion in Tvio, as defined in the
Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
