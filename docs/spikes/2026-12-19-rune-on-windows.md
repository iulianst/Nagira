# Spike 1 result: Rune on Windows

Date: 2026-12-19. Verdict: **cleared on Windows**; Linux, macOS, Android and iOS still pending (spike 1
remainder, via CI).

Pinned commit `8a0a7bd74a68ae85f100450e9be3883fde8e5bce` ("fix(rune-text-fonts): align CJK PingFang
fallback order with Apple cascade (#10247)"). Toolchain: Rust 1.99.1 (pinned by our `rust-toolchain.toml`),
MSVC from Visual Studio Community 2026, Windows 11 Pro. Spike app: `apps/desktop` (window, text, tap
counter).

## What was verified

- **Build.** Cold debug build of the whole Rune tree plus the app: 2 m 03 s, no warnings. Debug exe
  96 MB (debuginfo; release size is an M7 concern).
- **Headless render.** `nagira-desktop --snap out.png` renders the UI to a PNG with no window: light theme,
  title, counter, button; 15 glyphs, 17 layout instances. GPU init 549 ms, first frame 147 ms on this machine.
- **Input.** The headless runtime test (`cargo test`) presses the button through `Runtime` and the counter
  increments: the input → state → view path works without a window, on any target.
- **Real window.** The process opens a window titled "Nagira" that renders the same light-theme UI on the
  desktop (verified by screen capture), stays alive, and exits cleanly when killed. Rune also creates a
  hidden 16×16 "Rune Event Target" window for its event pump.

## Findings

- **The toolchain pin is in place and verified** (todo item 1): our `rust-toolchain.toml` and Rune's
  resolve to the same rustc 1.99.1 / cargo in both workspaces, and everything builds with it. One trap on
  the way in: hand-porting example code dropped a pair of parentheses (`State::default` vs
  `State::default()`) and produced confusing type errors — `Runtime::new` takes the state **by value**
  (`state: S`). The pinned repo's examples match its pinned API exactly. When we upgrade the rev,
  re-read the signatures the spike app uses and re-run it.
- **The debug binary is console-subsystem**, so launching it directly also opens a conhost window (Rust bin
  default, not Rune). Packaging in M7 must set the Windows subsystem; CI and headless runs are unaffected.
- **Screen-capturing the window needs a per-monitor DPI-aware process.** A DPI-unaware PowerShell captured
  neighbouring windows instead of ours (looked like a black window). Tooling note, not an app problem; the
  window itself is DPI-aware and rendered crisply.
- **First-frame cost** on this machine: ~104–147 ms including shader compile, per Rune's own perf log.
  Startup feel is fine; idle CPU and RAM are not measured yet (M2 performance check).
- **Cosmetic:** a plain `el()` child text is not centred inside the button card in the spike view; layout
  details belong to the M2 viewer work, not to this spike.

## Not verified yet

- Linux, macOS, Android and iOS (spike 1 remainder).
- Idle CPU / RAM / scrolling with a large document (M2 performance check).
