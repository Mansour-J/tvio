# Devices

Each device has two files here:

- `<name>.toml` is written by hand. It says what the device is: maker, system, processor,
  graphics and memory. Every claim about real hardware needs a source, such as the maker's
  page or a review. `cargo xtask matrix` refuses a description with none.
- `results/<name>.toml` is written by `cargo xtask tv report`. Don't edit it. A new report
  replaces the old one; git keeps the history.

[docs/DEVICES.md](../docs/DEVICES.md) is made from both by `cargo xtask matrix`.
`cargo xtask check` fails when that page is out of date.

## Adding your device

1. Connect it as [docs/TESTING.md](../docs/TESTING.md) describes, and check that
   `cargo xtask devices` lists it.
2. Run `cargo xtask tv report <name>`. The name is lower-case words joined by dashes, such
   as `onn-google-tv-4k-pro`. If the device already has a description here, use its name.
   The report:
   - plays every scenario on the device and compares each picture with the reference;
   - measures moving along a row, down a grid and through a menu, seven cold starts,
     memory, and what Tvio does when left alone;
   - writes `results/<name>.toml`, starts `<name>.toml` if there was none, and remakes the
     page.

   It force-stops Tvio several times. Android switches off an app's accessibility service
   when the app is force-stopped, so the report switches Tvio's Home button service back on
   afterwards, if it was on.
3. If it started `<name>.toml`, finish it: the proper name, `kind` (television, box or
   stick), `released`, `system` in words, `api` as the first and last Android API levels it
   has shipped with, and at least one source.
4. Send both files and `docs/DEVICES.md` in a pull request.

The report needs a development build, so it installs one alongside any release build of
Tvio. `cargo xtask tv remove` takes it away again.

## Describing a device without testing it

Write `<name>.toml` with a source for everything it says, and run `cargo xtask matrix`. The
device appears as *Expected, untested*. If Tvio cannot run there at all, say why in
`unsupported`.

## Fields

| Field | Meaning |
|---|---|
| `name`, `maker` | As the maker writes them |
| `kind` | `television`, `box`, `stick` or `emulator` |
| `released` | Year, if known |
| `system` | In words, such as "Google TV, Android 12 at launch; Android 14 from 2025" |
| `api` | First and last Android API level, such as `[31, 34]`. Leave it out if unpublished |
| `processor`, `graphics`, `memory` | As published |
| `unsupported` | Why Tvio cannot run there, if it cannot |
| `used` | `true` if somebody has Tvio on one as their own television. Until a report runs there, the page calls it *Battle-tested* |
| `notes` | Things a user of this device should know |
| `sources` | Links backing everything above |
