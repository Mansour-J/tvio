# Devices

<!-- Made by `cargo xtask matrix` from devices/*.toml and devices/results/*.toml. Edit those, not this page. -->

Tvio runs on Android TV and Google TV from Android 5.0 (API 21), on any processor that Android TV uses. This page says how far that has been checked, device by device. [devices/README.md](../devices/README.md) says how to add yours.

- **Verified on hardware**: `cargo xtask tv report` ran on the device itself and every picture came out right.
- **Battle-tested**: somebody uses Tvio on it as their own television. No report has run there yet, so nothing has been measured.
- **Verified on emulator**: the same as on hardware, on Google's Android TV emulator. That checks Tvio against that version of Android, but says nothing about a real chip's speed.
- **Expected, untested**: going by its published specifications, nothing stands in the way. Nobody has tried it yet.
- **Fails tests**: a report found pictures that came out wrong.
- **Not supported**: Tvio cannot run there, for the reason given.

## Devices

| Device | Status | Android | Processor | Graphics | Memory |
|---|---|---|---|---|---|
| [Google TV Streamer](#google-tv-streamer) | Battle-tested | 14 | MediaTek MT8696, 4 × Cortex-A55 (found in its firmware; Google does not name the chip) | Imagination PowerVR GE9215 | 4 GB |
| [Amazon Fire TV Stick 4K Max (2nd gen)](#fire-tv-stick-4k-max-2nd-gen) | Expected, untested | 11 | MediaTek MT8696T, 4 × Cortex-A55 | Imagination PowerVR GE9215 | 2 GB |
| [Google Chromecast with Google TV (4K)](#chromecast-google-tv-4k) | Expected, untested | 10 to 14 | Amlogic S905D3, 4 × Cortex-A55 | Arm Mali-G31 MP2 | 2 GB |
| [Google Chromecast with Google TV (HD)](#chromecast-google-tv-hd) | Expected, untested | 12 | Amlogic S805X2, 4 × Cortex-A35 | Arm Mali-G31 MP2 | 1.5 GB |
| [NVIDIA Shield TV (2015 and 2017)](#nvidia-shield-tv-2015) | Expected, untested | 5.1 to 11 | NVIDIA Tegra X1 | NVIDIA, 256 cores | 3 GB |
| [NVIDIA Shield TV and Shield TV Pro (2019)](#nvidia-shield-tv-2019) | Expected, untested | 9 to 11 | NVIDIA Tegra X1+ | NVIDIA, 256 cores | 2 GB; 3 GB in the Pro |
| [Xiaomi TV Box S (2nd Gen)](#xiaomi-tv-box-s-2nd-gen) | Expected, untested | not published | 4 × Cortex-A55 | Arm Mali-G31 MP2 | 2 GB |
| [onn. (Walmart) Google TV 4K Pro](#onn-google-tv-4k-pro) | Expected, untested | 12 to 14 | Amlogic S905X4, 4 × Cortex-A55 | Arm Mali-G31 MP2 | 3 GB |
| [Amazon Fire TV Stick 4K Select](#fire-tv-stick-4k-select) | Not supported |  |  |  |  |

## Emulators

| Emulator | Status | Android | Processor | Graphics | Memory |
|---|---|---|---|---|---|
| [Google Android TV emulator, Android 6.0](#emulator-api-23) | Verified on emulator, 2026-12-21 | 6.0 |  | The computer's graphics card, through the emulator's OpenGL ES 2.0 |  |
| [Google Android TV emulator, Android 9](#emulator-api-28) | Verified on emulator, 2026-12-21 | 9 |  | The computer's graphics card, through the emulator's OpenGL ES 2.0 |  |
| [Google TV emulator, Android 14](#emulator-api-34) | Verified on emulator, 2026-12-21 | 14 |  | The computer's graphics card, through the emulator's OpenGL ES 3.1 |  |
| [Google TV emulator, Android 16, 16 KB pages](#emulator-api-36) | Verified on emulator, 2026-12-21 | 16 |  | The computer's graphics card, through the emulator's OpenGL ES 3.1 |  |

## By Android version

| Android | API | Status |
|---|---|---|
| 5.0 | 21 | Untested. Today's emulator cannot start Google's Android 5 TV images, so this needs a real device |
| 5.1 | 22 | Untested. Today's emulator cannot start Google's Android 5 TV images, so this needs a real device |
| 6.0 | 23 | Verified on emulator: [emulator-api-23](#emulator-api-23) |
| 7.0 | 24 | Expected, untested |
| 7.1 | 25 | Expected, untested |
| 8.0 | 26 | Expected, untested |
| 8.1 | 27 | Expected, untested |
| 9 | 28 | Verified on emulator: [emulator-api-28](#emulator-api-28) |
| 10 | 29 | Expected, untested |
| 11 | 30 | Expected, untested |
| 12 | 31 | Expected, untested |
| 12L | 32 | Expected, untested |
| 13 | 33 | Expected, untested |
| 14 | 34 | Verified on emulator: [emulator-api-34](#emulator-api-34) |
| 15 | 35 | Expected, untested |
| 16 | 36 | Verified on emulator: [emulator-api-36](#emulator-api-36) |

## Details

### google-tv-streamer

**Google TV Streamer**: Battle-tested.
Box, 2024. Google TV, Android 14.

- Google TV keeps its own home screen; expect to use Tvio's Home button service (Settings, Home button).

Sources: [1](https://store.google.com/product/google_tv_streamer_specs), [2](https://9to5google.com/2024/08/06/google-tv-streamer-specs-memory-storage-chip/), [3](https://www.androidauthority.com/google-tv-streamer-processor-3468418)

### fire-tv-stick-4k-max-2nd-gen

**Amazon Fire TV Stick 4K Max (2nd gen)**: Expected, untested.
Stick, 2023. Fire OS 8, based on Android 11.

- Fire OS has its own home screen and no Google services, so Tvio would depend on its Home button service there.
- Since early 2026 Fire OS blocks the installation of some sideloaded apps. Whether Tvio is one of them is not known.

Sources: [1](https://www.cnx-software.com/2023/09/22/amazon-fire-tv-stick-4k-max-2023-features-a-2-ghz-mediatek-mt8696t-cpu-support-wifi-6e/), [2](https://9to5google.com/2026/01/31/amazon-fire-tv-is-now-blocking-the-installation-of-some-sideloaded-apps/)

### chromecast-google-tv-4k

**Google Chromecast with Google TV (4K)**: Expected, untested.
Stick, 2020. Google TV, Android 10 at launch; Android 14 from 2025.

- Google TV keeps its own home screen; expect to use Tvio's Home button service (Settings, Home button).

Sources: [1](https://support.google.com/chromecast/answer/3046409), [2](https://www.cnx-software.com/2020/10/01/google-chromecast-with-google-tv-runs-android-tv-os-ships-with-a-remote-control/), [3](https://9to5google.com/2025/06/24/new-android-14-chromecast-update/)

### chromecast-google-tv-hd

**Google Chromecast with Google TV (HD)**: Expected, untested.
Stick, 2022. Google TV, Android 12.

- With under 2.2 GB of memory Tvio keeps at most 16 MB of artwork (10 MB under 1.2 GB), and lets go of more when Android asks.
- Google TV keeps its own home screen; expect to use Tvio's Home button service (Settings, Home button).

Sources: [1](https://support.google.com/chromecast/answer/3046409), [2](https://www.cnx-software.com/2022/09/23/chromecast-with-google-tv-hd-amlogic-s805x2-cpu-av1-video/)

### nvidia-shield-tv-2015

**NVIDIA Shield TV (2015 and 2017)**: Expected, untested.
Box, 2015. Android TV, Android 5.1 at launch; Android 11 from the end of 2021.

- Units never updated past Android 5.1 are in the range nobody has tested, because today's emulator cannot start Android 5.

Sources: [1](https://en.wikipedia.org/wiki/Nvidia_Shield_TV)

### nvidia-shield-tv-2019

**NVIDIA Shield TV and Shield TV Pro (2019)**: Expected, untested.
Box, 2019. Android TV, Android 9 at launch; Android 11 from the end of 2021.

Sources: [1](https://www.nvidia.com/en-us/shield/specs/), [2](https://en.wikipedia.org/wiki/Nvidia_Shield_TV)

### xiaomi-tv-box-s-2nd-gen

**Xiaomi TV Box S (2nd Gen)**: Expected, untested.
Box. Google TV. Xiaomi's pages do not give the Android version.

- Google TV keeps its own home screen; expect to use Tvio's Home button service (Settings, Home button).

Sources: [1](https://www.mi.com/global/product/xiaomi-tv-box-s-2nd-gen/specs)

### onn-google-tv-4k-pro

**onn. (Walmart) Google TV 4K Pro**: Expected, untested.
Box, 2024. Google TV, Android 12 at launch; Android 14 from 2025.

- Google TV keeps its own home screen; expect to use Tvio's Home button service (Settings, Home button).

Sources: [1](https://liliputing.com/walmarts-new-onn-4k-google-tv-streamer-is-a-50-box-with-an-upgraded-processor-memory-storage-and-ports/), [2](https://www.aftvnews.com/android-tv-14-update-arrives-for-the-onn-4k-and-onn-4k-pro/)

### fire-tv-stick-4k-select

**Amazon Fire TV Stick 4K Select**: Not supported.
Stick, 2025. Vega OS, which is based on Linux, not Android.

Not supported: Vega OS cannot run Android apps. Amazon says the Fire TV Sticks after this one will run Vega OS too.

Sources: [1](https://www.aftvnews.com/amazon-launches-vega-os-for-fire-tv-heres-how-it-affects-new-old-fire-tvs-apps-and-sideloading/), [2](https://www.aftvnews.com/amazon-confirms-all-future-fire-tv-sticks-will-run-vega-os-no-more-android-or-sideloading-on-new-models/)

### emulator-api-23

**Google Android TV emulator, Android 6.0**: Verified on emulator.
Emulator. Google's Android TV system image for x86, Android 6.0. The oldest TV image that today's emulator can start.

- Before Android 7 the home app cannot be chosen from a computer: `cargo xtask tv home set` says so, and `--button` works.

Report of 2026-12-21 on the emulator, Tvio 0.1.0: unknown sdk_google_atv_x86 (x86), Android 6.0 (23), 1920x1080, 60 Hz.

- Pictures: 23 of 23 right
- Graphics: Android Emulator OpenGL ES Translator (NVIDIA GeForce RTX 2080 Ti/PCIe/SSE2), OpenGL ES 2.0 (4.5.0 NVIDIA 610.88)
- Cold start: 252 ms; memory: 9 MB; left alone: 0 frames, 0 ms of processor a minute
- Along a row: 206 frames, 0 late; at most 1.6 ms of processor time for one frame
- Up and down a grid: 126 frames, 4 late; at most 1.2 ms of processor time for one frame
- Opening a menu: 295 frames, 3 late; at most 0.7 ms of processor time for one frame

An emulator's times and late frames depend on the computer running it, and on what else that computer is doing.

Sources: [1](https://developer.android.com/training/tv/get-started/create#emulator)

### emulator-api-28

**Google Android TV emulator, Android 9**: Verified on emulator.
Emulator. Google's Android TV system image for x86, Android 9.

- The Android TV home screen keeps the Home button, as on many real televisions. `cargo xtask tv home set --button` has Tvio answer it.
- Continue watching works: the system asks once for permission to read the programmes other apps publish.

Report of 2026-12-21 on the emulator, Tvio 0.1.0: unknown sdk_google_atv_x86 (x86), Android 9 (28), 1920x1080, 60 Hz.

- Pictures: 23 of 23 right
- Graphics: Android Emulator OpenGL ES Translator (NVIDIA GeForce RTX 2080 Ti/PCIe/SSE2), OpenGL ES 2.0 (4.5.0 NVIDIA 610.88)
- Cold start: 388 ms; memory: 23 MB; left alone: 0 frames, 0 ms of processor a minute
- Along a row: 199 frames, 1 late; at most 3.3 ms of processor time for one frame
- Up and down a grid: 120 frames, 2 late; at most 2.1 ms of processor time for one frame
- Opening a menu: 287 frames, 0 late; at most 2.7 ms of processor time for one frame

An emulator's times and late frames depend on the computer running it, and on what else that computer is doing.

Sources: [1](https://developer.android.com/training/tv/get-started/create#emulator)

### emulator-api-34

**Google TV emulator, Android 14**: Verified on emulator.
Emulator. Google's Google TV system image for x86, Android 14.

- Like a real Google TV, it keeps its own home screen. `cargo xtask tv home set --button` has Tvio answer the Home button.
- TalkBack is installed, so this is where the screen reader was checked.

Report of 2026-12-21 on the emulator, Tvio 0.1.0: Google AOSP TV on x86 (x86), Android 14 (34), 1920x1080, 60 Hz.

- Pictures: 23 of 23 right
- Graphics: Android Emulator OpenGL ES Translator (NVIDIA GeForce RTX 2080 Ti/PCIe/SSE2), OpenGL ES 3.1 (4.5.0 NVIDIA 610.88)
- Cold start: 565 ms; memory: 24 MB; left alone: 0 frames, 0 ms of processor a minute
- Along a row: 182 frames, 36 late; at most 2.7 ms of processor time for one frame
- Up and down a grid: 111 frames, 21 late; at most 2.3 ms of processor time for one frame
- Opening a menu: 206 frames, 102 late; at most 2.5 ms of processor time for one frame

An emulator's times and late frames depend on the computer running it, and on what else that computer is doing.

Sources: [1](https://developer.android.com/training/tv/get-started/create#emulator)

### emulator-api-36

**Google TV emulator, Android 16, 16 KB pages**: Verified on emulator.
Emulator. Google's Google TV system image for x86-64 with 16 KB memory pages, Android 16.

- 16 KB memory pages, which Google Play requires TV apps to handle from August 2026.

Report of 2026-12-21 on the emulator, Tvio 0.1.0: Google sdk_google_atv64_amati_x86_64_16k (x86_64), Android 16 (36), 1920x1080, 60 Hz.

- Pictures: 23 of 23 right
- Graphics: Android Emulator OpenGL ES Translator (NVIDIA GeForce RTX 2080 Ti/PCIe/SSE2), OpenGL ES 3.1 (4.5.0 NVIDIA 610.88)
- Cold start: 711 ms; memory: 27 MB; left alone: 0 frames, 0 ms of processor a minute
- Along a row: 186 frames, 29 late; at most 1.7 ms of processor time for one frame
- Up and down a grid: 110 frames, 24 late; at most 1.5 ms of processor time for one frame
- Opening a menu: 260 frames, 43 late; at most 3.5 ms of processor time for one frame

An emulator's times and late frames depend on the computer running it, and on what else that computer is doing.

Sources: [1](https://developer.android.com/training/tv/get-started/create#emulator), [2](https://developer.android.com/guide/practices/page-sizes)
