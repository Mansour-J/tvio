# Backlog

What is being worked on, what comes next, and what is done. This file is the source:
`cargo xtask backlog` makes [backlog.html](backlog.html) from it, a board to open in a
browser, and `cargo xtask check` fails when the two differ.

Each item is one line: a title in bold, a dash, what it is and why, then tags in
backticks. The first tag is the area: `core`, `android`, `plugins`, `site`, `ci`, `bench`
or `docs`. A size may follow: `small`, `medium` or `large`. Mention a pull request or issue
as #12.

## Now

## Next

- **Watched Lately against real servers** — Its checks run against stand-ins built from each service's documentation, and Jellyfin's public demo. Try it with a real Plex, Emby, Kodi and Stremio account, and the deep links into each app. `plugins` `small`
- **Latest in Watched Lately** — A third row, what's new in each library, for those who want it. `plugins` `small`
- **Report from a real television** — Every check so far ran on emulators. One report per kind of device fills in the device matrix. `docs` `small`
- **Signed releases** — Add the signing key to the repository's secrets, then tag v0.1.0 to publish the first release. `ci` `small`
- **Update jni-sys** — Version 0.4 makes `jboolean` a real `bool`; the native code needs adjusting before Dependabot's #4 can merge. `android` `small`
- **Why Projectivy keeps drawing** — In one of three local rounds and in CI, Projectivy drew about 20 frames a second while idle. Find out what it shows then. `bench` `small`

## Later

- **A light theme** — Dark text on a light wall. Needs the remaining fixed text colours to come from the theme. `core` `medium`
- **Spotlight that turns by itself** — An option to move the spotlight on every few seconds, for those who want it, with its cost in the benchmark. `core` `small`
- **Search** — Find an app or title by typing or by voice. `core` `large`
- **More languages** — Interface text is one file per language in `crates/tvio-core/i18n`. `docs` `small`
- **Themes from plugins** — Let a plugin offer themes as well as rows. `plugins` `medium`

## Done

- **Watched Lately** — A plugin with what you were part way through on Plex, Jellyfin, Emby, Kodi and Stremio, and what comes next, opening each in its own app or playing on Kodi. Signs in on the TV with codes for the phone; nothing leaves the TV except to those services. `plugins` `large` #11
- **Plugin set-up screens** — A plugin can name a screen of its own, opened from **Set up** under its switch in Settings, Plugins. `plugins` `small` #11
- **A plugins page** — The product page's Plugins goes to a page of its own: Watched Lately, the sample, what can't be shown and why, and how to write one. `site` `small` #11

- **A new product page** — The product preview and the benchmark in the first screen, sections for the spotlight, themes and plugins, and a page of themes. `cargo xtask pictures` draws its pictures. `site` `medium` #10
- **Plugins** — Other apps offer rows of titles through a content provider; Tvio lists the plugins it finds and shows rows only from those the user switches on. See [PLUGINS.md](PLUGINS.md). `plugins` `large` #9
- **Spotlight** — A row of titles as one large card with the next ones fanned out behind it, the details beside it, and the room lit in its colour. Off unless the user turns it on; nothing moves while idle. `core` `large` #9
- **Themes** — Six named themes that set colours, accent, backdrop, corners and card size in one go, each still adjustable afterwards. `core` `medium` #9
- **A sample plugin** — A small plugin app in `plugins/sample`, built by `cargo xtask plugin` and by CI, to copy from and to test with. `plugins` `medium` #9
- **CI pipeline** — Checks, tests on Windows and macOS, the release APK, picture tests and measurements on an Android 16 TV emulator, a release workflow and Dependabot. `ci` #1
- **Launcher benchmark** — Tvio against Projectivy, FLauncher and TV Launcher on the same emulator, rerun weekly in CI. `bench` #1 #5
- **Art that finished fading in** — On a slow frame the last step of a fade could be skipped, leaving artwork part shown. `core` `small` #5
