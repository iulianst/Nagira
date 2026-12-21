# Spec: large documents (viewer scrolling, stress document, performance check)

Covers M2 items 5, 7 and 9 of the [roadmap](../plans/2026-12-19-development-roadmap.md) on desktop: the viewer
draws only what is visible, a 20k+ line stress document is in the repository, and startup, memory and
scrolling are measured against budgets. Mobile measurements wait for the Android SDK. CI (item 8) and the mobile
document picker (item 6) have their own specs.

## Goal

A document of tens of thousands of lines opens quickly, scrolls smoothly and stays within a memory budget,
and the numbers are recorded so a regression shows up.

## Behavior

- The viewer lays out and draws only the items near the visible part of the document. Items above and below
  are not built; the scroll height is kept by spacers, so the scrollbar and the scroll position stay correct.
- Scrolling, Ctrl+wheel zoom anchoring and the scroll thumb behave as in the
  [viewer spec](2026-12-19-markdown-viewer.md). Nothing a reader sees changes, only the cost.
- Opening a file, zooming and scrolling do work only for what changed. An idle window costs no frames.

## Stress document

- `tests/fixtures/stress/stress-20k.md`: at least 20,000 lines, LF, UTF-8 without BOM. It repeats sections that
  cover every element the viewer renders: headings of all levels, paragraphs with emphasis, strong,
  strikethrough, code, links and images, nested and ordered lists, block quotes, fenced code, tables with
  alignment, and thematic breaks.
- The file is committed, so every machine measures the same bytes.

## Budgets

Provisional, to be checked against the baseline and then fixed in `docs/performance.md`:

| Measure | Budget (desktop, dev PC, release build) |
| --- | --- |
| First frame with the stress document open | 500 ms or less |
| Steady scroll, frame time at p95 | 8 ms or less |
| A drawn frame with nothing changing | 1 ms or less; no frames are requested while idle (checked in the app, not by the harness) |
| Working set with the stress document open | 250 MB or less |

## Measurement

- `cargo run --release -p nagira-ui --example measure --features measure -- <file.md>` opens a document headless, prints the first
  frame time, idle frame time, steady-scroll and fling frame times (p50 and p95), and the frame count.
- The working set is read from the process after the run (`Get-Process` on Windows, `/proc` on Linux).
- Results and their date go in [docs/performance.md](../performance.md). Each change that claims a speedup
  adds a row with the same measurement, before and after.

## Acceptance

1. The stress fixture exists, has at least 20,000 lines, and a test checks its line count, that it loads
   byte-exact, and that the viewer's items cover every element above.
2. The measurement harness runs in release and prints the measures above.
3. `docs/performance.md` has the baseline of the viewer before virtualization, and the same measures after.
4. Every budget above is met on the dev PC, or the miss is written in `docs/known-issues.md` with the numbers.
5. `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all clean.

## Out of scope

- Phone measurements (waiting for the Android SDK and a mid-range device).
- Editing over the raw source (M3); Source Edit keeps its current single field until M3 replaces it.
- Real per-item heights from layout beyond what the viewer needs for the window. The block-fields spike's gap 1
  (estimated heights are 1.44 times too small at 20k lines) is closed here only if the scroll position drifts in
  the measurements.
