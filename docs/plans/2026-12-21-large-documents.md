# Plan: large documents

Spec: [docs/specs/2026-12-21-large-documents.md](../specs/2026-12-21-large-documents.md). Architecture:
[docs/architecture.md](../architecture.md). Each step ends green: fmt, clippy, tests, and the step's own check.
Measure before and after every performance change; the numbers go in [docs/performance.md](../performance.md).

## 1. Spec and plan (this step)

- Spec and this plan, committed alone.

## 2. Stress document and its test

- Generate `tests/fixtures/stress/stress-20k.md` with a deterministic script (sections repeated with their
  number), LF, no BOM. The script is not committed; the file is.
- Test in `crates/markdown/tests/stress.rs`: at least 20,000 lines; loads byte-exact through `nagira-core`;
  the parsed blocks include every block role the render model has.
- Check: fmt, clippy, tests.

## 3. Measurement harness and baseline

- `crates/ui/examples/measure.rs`: opens the file headless with `Runtime` at the same size and scale as the
  spike harness, runs idle, steady scroll and fling, and prints the numbers. Release only.
- Run it on the stress document on the dev PC. Record the baseline (viewer as it is, every item mounted) in
  `docs/performance.md`, with the working set from `Get-Process`.
- Check any budget miss against the list in the spec; misses go to `docs/known-issues.md` with the numbers.

## 4. Virtualized viewer

- In `crates/ui`, the viewer lays out only the items near the visible part: a spacer above, the mounted items,
  a spacer below. The window is computed from item heights, which start as an estimate per row and become the
  measured height of the rows that have been drawn. The window math is a small pure module with unit tests:
  the window holds the item at the offset, overscan on both sides, and the spacers sum to the document height.
- Scroll events and Ctrl+wheel anchoring keep working; the existing zoom and wheel tests in `crates/ui` must
  still pass, and new tests cover a jump across the document (the window follows at once, not one frame late).
- Re-run the measurement harness; record the after numbers next to the baseline.

## 5. Performance gate

- Compare the numbers with the budgets in the spec. Record the result and the date in `docs/performance.md`.
- Update the roadmap (M2 items 5, 7 and 9) and `docs/todo.md`.
- Commit each step separately with Conventional Commits messages. Never push.
