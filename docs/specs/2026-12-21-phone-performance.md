# Spec: phone performance

M2 item 9 of the [roadmap](../plans/2026-12-19-development-roadmap.md) on Android: the viewer's frame work and
memory with the 20k+ line stress document, measured on a device with the same harness as the desktop
([large-documents spec](2026-12-21-large-documents.md)).

## Goal

The desktop budgets hold on Android too, measured on the device itself: first frame, steady scroll, fling and
memory, printed to logcat.

## Harness

- The harness is the desktop one, moved into `nagira-ui` as `measure` behind the `measure` feature, so the desktop
  example and the Android build run the same code.
- The Android build of the Rune spike (`apps/android`) with `--features measure` loads the stress document from the
  repository at build time, runs the harness before its window starts, and prints the numbers. Rune sends the app's
  stdout to logcat under the tag `Rune`.
- Memory is the process's peak resident set (`VmHWM` in `/proc/self/status`), read on Linux and Android.
- The measurement is headless: layout and display-list work on the CPU. The GPU's share of a real frame, and
  the display's refresh, are not included.

## Devices

- The dev PC's Android emulator (x86_64, Android 15, `nagira_api35`) runs the harness. It is a stand-in for
  the device's software path only: it runs on the host's CPU, so its numbers are not a phone's numbers, and they
  are recorded as emulator results.
- A mid-range phone needs a physical device. Until one is measured, item 9 stays open for the phone.

## Budgets

The budgets of the [large-documents spec](2026-12-21-large-documents.md) apply: first frame 500 ms or less, steady
scroll p95 8 ms or less, a drawn idle frame 1 ms or less, working set 250 MB or less. The device numbers are
compared with the same budgets; a miss is recorded in `docs/performance.md` and `docs/known-issues.md`.

## Acceptance

1. The harness is shared: the desktop example and the Android build call `nagira_ui::measure`.
2. `rune android build -p nagira-android --abi x86_64 --features measure` builds, installs and runs on the emulator,
   and its logcat lines under `Rune` hold the load time, first frame, idle, steady scroll, fling and peak memory.
3. Results are in `docs/performance.md`, labelled as emulator results, with the device model and Android version.
4. `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` all clean, and the
   desktop example still runs.

## Out of scope

- A physical phone, and an arm64 device run (the emulator is x86_64 only).
- Display presentation time and the GPU cost of a frame.
- The mobile document picker (M2 item 6): the harness opens the bundled document, not a picked file.
