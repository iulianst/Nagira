# Spike 1 result: Rune on Linux and Android

Date: 2026-12-21. Verdict: **cleared on Linux and Android (emulator)**. macOS and iOS are still pending
(spike 1 remainder, via CI or a Mac). The Windows result is in
[2026-12-19-rune-on-windows.md](2026-12-19-rune-on-windows.md).

Pinned commit `8a0a7bd74a68ae85f100450e9be3883fde8e5bce`. Toolchain Rust 1.99.1 (from
`rust-toolchain.toml`) on every host and target.

## Linux

Host: WSL2, Ubuntu 24.04, WSLg (Wayland, `wayland-0`), Mesa Vulkan drivers (lavapipe on this host).
Packages (the same set as Rune's CI): `mesa-vulkan-drivers libvulkan1 libxkbcommon-dev libwayland-dev mold`,
plus `pkg-config build-essential libfontconfig1-dev libssl-dev libdbus-1-dev libasound2-dev libudev-dev
libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxinerama-dev libgl1-mesa-dev`. The repo was copied to the
Linux filesystem (`~/src/nagira`) and built there; building from `/mnt/c` is much slower.

- **Build.** `cargo build -p nagira-desktop` (debug) finished in 1 m 27 s, no warnings.
- **Tests.** `cargo test --workspace`: all pass, including the 88 UI tests. The UI tests drive input
  (clicks, keys, scrolling) through the headless runtime, so input works on this target.
- **Headless render.** `nagira-desktop tests/fixtures/markdown/sample.md --snap out.png` renders the fixture
  with 236 glyphs and 58 layout nodes. GPU init 229 ms, first frame 7 ms.
- **Real window.** The app opens a window on WSLg titled "Nagira - tests/fixtures/markdown/sample.md". A
  screen capture shows the rendered document (headings, lists, quote, code block, table), light theme.

## Android

Host: Windows 11 (the dev PC), emulator with WHPX acceleration.

Tools, all installed under `%LOCALAPPDATA%\Android\Sdk` and `%LOCALAPPDATA%\Java` and `%LOCALAPPDATA%\Kotlin`:

- Android SDK command-line tools (latest), platform-tools 37.0.3, emulator 37.3.10.
- Platform `android-35`, build-tools 35.0.0, NDK 27.2.12479018 (r27c).
- System image `system-images;android-35;google_apis;x86_64`.
- JDK 21.0.13.1 (Temurin), Kotlin compiler 2.1.20 (`kotlinc`).
- Rune's `rune` CLI from the pinned commit: `cargo install --git ... --rev 8a0a7bd... rune-cli --locked`.
- Rust targets `aarch64-linux-android` and `x86_64-linux-android`.

The app is `apps/android` (crate `nagira-android`, package `dev.nagira.android`). It is the desktop spike's window,
title, text and tap counter, with `rune::android_main!`. Its headless test presses the button through
`Runtime`; it passes on the host.

Build: `rune android build -p nagira-android --abi x86_64` produced a 165 MB debug APK (native library stripped
for packaging, unstripped copy in `target/`). `--abi arm64-v8a` builds the phone ABI.

Run, on the AVD `nagira_api35` (Pixel 6, API 35, x86_64, 1080x2400):

- `adb install -r` and `am start` launch the activity. The Rune GL logs appear under tag `Rune`, and the
  screen shows the title, "Taps: 0" and the Tap button.
- Real touch input: `adb shell input tap` on the button gives "Taps: 1", then "Taps: 2". Each tap counts once.

## Findings

- **Unexplained count on first launch.** On the first launch after install, the counter read "Taps: 2" before
  any tap was sent. A fresh relaunch read "Taps: 0", and the two taps after that gave 1 and 2. The cause is not
  known yet. See [known-issues.md](../known-issues.md).
- **Debug native library is 670 MB** unstripped (`target/`). Rune's build note suggests a `[profile.dev]`
  split (`debug = "line-tables-only"`, no debug info for dependencies). Not applied here; it belongs with the
  workspace profile config planned for M2.
- **R8 metadata warnings** during the build ("kotlinx-metadata-jvm cannot write metadata for future compiler
  versions") come from Kotlin 2.1.20 being newer than the R8 bundled with build-tools 35.0.0. They don't
  affect the APK.
- **Windows PowerShell and `sdkmanager`.** Package names with `;` must be quoted for the `.bat` wrapper, or
  they are split.
- **Emulator is x86_64.** The arm64 APK builds but has not been run; a physical or arm64 device is the next
  check, and it is also the mid-range phone of the M2 performance test.

## Not verified yet

- macOS and iOS (spike 1 remainder: CI runners or a Mac).
- Android on a physical device, and the arm64 build on a device.
- CI jobs for Linux and Android (M2 item 7, pulled forward per [todo.md](../todo.md)).
- Keyboard and IME input on Linux and Android in a real window (the headless tests cover the input path).
