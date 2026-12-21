# Plan: phone performance

Spec: [docs/specs/2026-12-21-phone-performance.md](../specs/2026-12-21-phone-performance.md). Each step ends green:
fmt, clippy, tests.

## 1. Spec and plan (this step)

- Spec and this plan, committed alone.

## 2. Shared harness

- Move the harness from `crates/ui/examples/measure.rs` into `crates/ui/src/measure.rs`, behind a `measure`
  feature in `crates/ui/Cargo.toml`. `run(state: State)` prints the same lines as before, plus peak memory where
  `/proc/self/status` is readable.
- The desktop example becomes a thin caller: `startup`, then `measure::run`.
- Test: the percentile pick and the memory line parser, on fixed inputs.
- Check: fmt, clippy, tests, and `cargo run --release -p nagira-ui --example measure --features measure`.

## 3. Android build with the harness

- `apps/android`: a `measure` feature that enables `nagira-ui/measure` and loads the stress document with
  `include_str!` from `tests/fixtures/stress/stress-20k.md`. Before `App::run`, it parses the document, builds the
  state and calls `measure::run`. Without the feature the spike is unchanged.
- Check: `rune android build -p nagira-android --abi x86_64 --features measure` on the dev PC; the spike's headless
  test still passes.

## 4. Emulator run

- Start the emulator (`nagira_api35`), install the APK, start the activity, and collect the logcat lines under the
  tag `Rune` after the run. Three runs, with the same cold start each time (force-stop before each).
- Record the device model, Android version, the host CPU, and the numbers in `docs/performance.md`, labelled as
  emulator results.

## 5. Review and roadmap

- Review the diff: the desktop numbers still reproduce, no AI attribution, the feature is off by default in
  release builds.
- Update the roadmap: M2 item 9 is done for the emulator; the physical mid-range phone stays open.
- Commit each step with Conventional Commits messages. Never push.
