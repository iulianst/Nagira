# Spec: the viewer on Android

The first half of M2 item 6 of the [roadmap](../plans/2026-12-19-development-roadmap.md): an Android app that shows
the viewer. The document picker is the second half and is not covered here.

## Goal

The viewer runs on a phone, so reading and scrolling can be tried by hand on real hardware, and the picker has an
app to go into.

## Behavior

- `apps/android` shows the viewer instead of the M1 tap counter, in Read mode, with the file panel closed.
- Until there is a picker it shows a document bundled into the app: the 20k-line stress document, so scrolling is
  tried on the hard case.
- The window keeps clear of the status bar and the navigation bar.
- The app uses the GPU. On chips where setting it up is known to crash, listed by name in `nagira-platform`, it
  draws on the CPU instead (`CpuFirst::Only`). Today that is the Exynos 8895, as in the Galaxy S8
  ([known issue 14](../known-issues.md)). The crash cannot be caught, so there is no fallback for a chip not on
  the list.
- The `measure` feature still prints the harness numbers before the window starts.

## Acceptance

1. Headless tests: the bundled document is shown with the panel closed and no file, and the view moves in by the
   safe-area insets.
2. `rune android build -p nagira-android --abi arm64-v8a --release` builds, and on the Galaxy S8 the app starts,
   shows the document, scrolls by touch and does not crash.
3. fmt, clippy and tests are clean on the workspace.

## Out of scope

- Opening a file from the phone, saving, and keeping settings ([known issue 8](../known-issues.md)).
- Editing on a phone.
