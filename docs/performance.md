# Performance

Measured numbers for the viewer, with the method, so each change can be compared with the rows above it.
Budgets and what they cover: [docs/specs/2026-12-21-large-documents.md](specs/2026-12-21-large-documents.md).

## Method

- Harness: `cargo run --release -p nagira-ui --example measure -- <file.md>`. It opens the file headless at
  900 x 700 points, scale 2.0, and prints the load time, the first frame, a drawn idle frame, a steady scroll
  (60 points a frame, 60 frames) and a fling (5,000 points a frame, 30 frames).
- Working set: the harness runs as a child process and the caller samples `WorkingSet64` every 20 ms
  (PowerShell `Start-Process`, polled until exit). A short spike between samples can be missed, so the peak is
  a lower bound.
- Document: `tests/fixtures/stress/stress-20k.md`, 20,476 lines, 9,308 display items.
- Machine: dev PC, Windows 11 Pro, release profile (`lto`, `codegen-units = 1`, `strip`).

## Baseline: viewer before virtualization (2026-12-21)

The viewer mounts one element per display item in a scroll column, so every item is laid out on every frame.

| Measure | Result | Budget |
| --- | --- | --- |
| Load (parse and build the items) | 15.5 to 18.2 ms | not budgeted |
| First frame, including setup | 146 to 167 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.74 / 0.75 to 0.83 ms | 1 ms |
| Steady scroll, p50 / p95 | 37.3 to 40.1 ms / 40.9 to 45.6 ms | p95 8 ms |
| Fling, p50 / p95 | 42.0 to 43.4 ms / 45.3 to 54.2 ms | not budgeted |
| Working set, peak sampled | 118 MB | 250 MB |

Four runs; the ranges give the spread between them.

Scrolling misses the 8 ms budget by about five times, so the viewer needs virtualization before the other budgets
matter. The first frame and the working set are within budget at 20k lines.
