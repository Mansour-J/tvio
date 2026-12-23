# Backlog

What is being worked on, what comes next, and what is done. This file is the source:
`cargo xtask backlog` makes [backlog.html](backlog.html) from it, a board to open in a
browser, and `cargo xtask check` fails when the two differ.

Each item is one line: a title in bold, a dash, what it is and why, then tags in
backticks. The first tag is the area: `core`, `android`, `plugins`, `site`, `ci`, `bench`
or `docs`. A size may follow: `small`, `medium` or `large`. Mention a pull request or issue
as #12.

## Now

- **Google Play** — A bundle for televisions, consent before **Catch the Home button**, and a privacy policy. Still to do: the store listing, the accessibility declaration with its video, and a closed test with 12 people for 14 days. `android` `medium`

## Next

- **Linen from the first frame** — Android shows the window's dark background before Tvio draws, so Linen can flash dark at start. Keep the last wall colour where the window can use it. `android` `small`
- **Fairer idle measurement** — Projectivy's idle redraws are a pulsing glow on a highlighted app, and the benchmark doesn't always leave launchers resting in the same kind of place. Measure idle right after a fresh start, before any buttons, so every round compares alike. `bench` `small`
- **Watched Lately against real servers** — Its checks run against stand-ins built from each service's documentation, and Jellyfin's public demo. Plex has been tried on a Google TV Streamer; Emby, Kodi and Stremio accounts, and the deep links into their apps, are still to do. `plugins` `small`
- **Report from a real television** — A Google TV Streamer and a Chromecast with Google TV (4K) are in use, but every report so far ran on emulators. One report per kind of device fills in the device matrix. `docs` `small`
- **Dependabot's other updates** — #4 also updates lz4_flex, sha2 and toml; let Dependabot rebase it onto the jni-sys change, or update them by hand. `ci` `small`

## Later

- **Plex from cold** — A Plex that wasn't running answers the first title with "Can't Reach Server" until OK is pressed on Retry. Asking again, with the same address or another, doesn't help. `plugins` `small`
- **Search** — Find an app or title by typing or by voice. `core` `large`
- **More languages** — Interface text is one file per language in `crates/tvio-core/i18n`. `docs` `small`
- **Themes from plugins** — Let a plugin offer themes as well as rows. `plugins` `medium`

## Done

- **Signed releases** — Pushing a version tag publishes Tvio and Watched Lately on GitHub, signed with the release key; v0.1.0 is the first. `ci` `small`
- **The Halo layout** — Titles in a ring with everything about the one in front beside them, and apps in a dock, after the Halo launcher. A choice under Appearance, and part of the Halo theme. Plugins can send upright posters, tags, episode names and times for it. `core` `large`
- **App buttons on the remote** — YouTube's, Netflix's and the like can be given any app, and with **Catch the Home button** on they work from inside other apps. Voice search results stay up, and held volume buttons keep repeating. `android` `medium`
- **Why Projectivy keeps drawing** — A pulsing glow on whichever app is highlighted; the benchmark now keeps a screenshot of each launcher at the end of its idle period. `bench` `small` #17
- **A light theme** — Linen: dark text on a warm, light wall, with every text colour now from the theme and contrast checked by tests. `core` `medium` #15
- **Spotlight that turns by itself** — Off, or every 5, 8 or 12 seconds; nothing is drawn between turns, and the row a screen reader is on stays put. `core` `small` #14
- **Latest in Watched Lately** — An optional third row of what's newly added on Plex, Jellyfin, Emby and Kodi. `plugins` `small` #13
- **Update jni-sys** — Version 0.4, where `jboolean` is a real `bool`. `android` `small` #12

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
