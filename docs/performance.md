# Performance

Measured numbers for the viewer, with the method, so each change can be compared with the rows above it.
Budgets and what they cover: [docs/specs/2026-12-21-large-documents.md](specs/2026-12-21-large-documents.md).

## Method

- Harness: `cargo run --release -p nagira-ui --example measure --features measure -- <file.md>`. It opens the file headless at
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

## After virtualization (2026-12-21)

The rendered items are rows built only near the viewport (`virtual_rows` with `growth`, inside the `doc` scroll
viewport). Rows outside the window are not built; their height is the estimate until they are drawn, then the
measured height. Rows are keyed by the items revision and the zoom, so a new document or a zoom measures again.

| Measure | Before | After | Budget |
| --- | --- | --- | --- |
| Load (parse and build the items) | 15.5 to 18.2 ms | 15.1 to 15.6 ms | not budgeted |
| First frame, including setup | 146 to 167 ms | 30.3 to 31.1 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.74 / 0.75 to 0.83 ms | 0.02 / 0.15 ms | 1 ms |
| Steady scroll, p50 / p95 | 37.3 to 40.1 ms / 40.9 to 45.6 ms | 0.42 to 0.43 ms / 0.56 to 0.57 ms | p95 8 ms |
| Fling, p50 / p95 | 42.0 to 43.4 ms / 45.3 to 54.2 ms | 1.00 to 1.03 ms / 1.31 to 1.35 ms | not budgeted |
| Working set, peak sampled | 118 MB | 27 to 30 MB | 250 MB |

Three runs after the change, release build, same harness and machine.

Every budget is met on the dev PC for the desktop. The phone measurement is still open (Android SDK not installed).

Checks that run with the change (`crates/ui` tests): the window holds the first rows at the top and the last rows
after one frame of a jump to the end; Select All selects the whole document, including rows that are not built;
the wheel, zoom anchoring and drop-to-top tests pass.

## Android emulator (2026-12-21)

Not a phone measurement. The emulator is an x86_64 image (Android 15, API 35, `sdk_gphone64_x86_64`) on an Intel
Core Ultra 7 270K Plus, and it runs the host's CPU. A mid-range phone needs a physical device; that row stays open.

Build: `rune android build -p nagira-android --abi x86_64 --features measure --release` (APK 39.5 MB). The harness runs
at app start with the bundled stress document, and prints to logcat under tag `Rune`. A debug build of the same
APK was run once and is not recorded: debug numbers do not compare with release.

| Measure | Run 1 | Run 2 | Run 3 | Budget |
| --- | --- | --- | --- | --- |
| Load (parse and build the items) | 39.6 ms | 38.9 ms | 35.7 ms | not budgeted |
| First frame, including setup | 56.1 ms | 58.3 ms | 55.9 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.02 / 0.19 ms | 0.03 / 0.34 ms | 0.02 / 0.06 ms | 1 ms |
| Steady scroll, p50 / p95 | 0.61 / 1.20 ms | 0.60 / 1.11 ms | 0.59 / 1.03 ms | p95 8 ms |
| Fling, p50 / p95 | 1.54 / 2.05 ms | 1.48 / 2.52 ms | 1.40 / 2.24 ms | not budgeted |
| Peak memory (VmHWM) | 133.3 MB | 133.2 MB | 133.4 MB | 250 MB |

Each run is a cold start: force-stop, clear logcat, launch. Every budget is met on the emulator with a wide margin.
The desktop sections above use the same harness on the dev PC's own CPU, so the two compare in method, not in device.

## Android phone (2026-12-22)

Samsung Galaxy S8 (SM-G950F, Exynos 8895, 4 GB, Android 9), on USB power. A 2017 flagship, standing in for a
mid-range phone. Same build and harness as the emulator, for arm64-v8a. The harness is headless, so these numbers
are the CPU's share of a frame only; on this phone the app then crashes while setting up the GPU
([known issue 14](known-issues.md)).

| Measure | Run 1 | Run 2 | Run 3 | Budget |
| --- | --- | --- | --- | --- |
| Load (parse and build the items) | 66.2 ms | 79.8 ms | 61.4 ms | not budgeted |
| First frame, including setup | 193.3 ms | 218.0 ms | 200.5 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.34 / 1.37 ms | 0.35 / 1.38 ms | 0.32 / 1.40 ms | 1 ms |
| Steady scroll, p50 / p95 | 3.14 / 4.55 ms | 3.29 / 4.68 ms | 3.30 / 4.68 ms | p95 8 ms |
| Fling, p50 / p95 | 7.48 / 10.14 ms | 8.02 / 11.05 ms | 8.17 / 11.27 ms | not budgeted |
| Peak memory (VmHWM) | 161.3 MB | 162.1 MB | 164.5 MB | 250 MB |

Each run is a cold start, 30 seconds after a force-stop. Every budget is met except the drawn idle frame at p95
([known issue 15](known-issues.md)).

### Scrolling on the phone (2026-12-22)

The viewer app itself, drawing on the CPU, with the bundled 20k-line document. Frame times are when each frame
reached the screen (`adb shell dumpsys SurfaceFlinger --latency`), during `adb shell input swipe`. The screen
refreshes at 60 Hz. The phone was charging and short of free memory.

| Gesture | Interval p50 | Interval p95 | Frames a second |
| --- | --- | --- | --- |
| Fling (3 runs) | 16.7 to 33.3 ms | 18.1 to 50.3 ms | 30 to 60 |
| Slow drag (2 runs) | 17.3 to 28.0 ms | 35.2 to 35.9 ms | 40 to 44 |

The app used no CPU time over 10 seconds left alone.

## Edit mode (2026-12-23)

Method: the same harness with `--edit` after the file. It opens the page, scrolls it as above, then types 60 letters in
the middle of the document, undoes steps there and from the top, and types a code fence at the top. A key is timed from
the press to the end of the frame that shows it. Release build, the dev PC, `stress-20k.md`, three runs. The
list is one block of 20,000 items, two runs.

| Measure | `stress-20k.md` | List of 20,000 items | Budget |
| --- | --- | --- | --- |
| First frame, including the split | 24.6 to 24.9 ms | 22.6 to 22.7 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.16 / 0.36 to 0.38 ms | 0.23 / 0.49 to 0.50 ms | 1 ms |
| Steady scroll, p50 / p95 | 0.79 / 1.00 to 1.02 ms | 0.94 / 1.00 to 1.01 ms | p95 8 ms |
| Fling, p50 / p95 | 2.03 to 2.04 ms / 2.15 to 2.19 ms | 3.10 to 3.12 ms / 3.23 to 3.25 ms | not budgeted |
| A letter in the middle, p50 / p95 | 1.75 to 1.77 ms / 2.21 to 2.23 ms | 16.4 to 16.8 ms / 17.3 to 18.7 ms | 16 ms |
| An undo in the middle, p50 / p95 | 1.77 to 1.87 ms / 2.18 to 2.32 ms | 17.0 ms / 17.8 to 19.4 ms | 16 ms |
| An undo in the middle, seen from the top, p50 / p95 | 3.81 to 4.04 ms / 3.89 to 4.13 ms | 19.5 to 19.6 ms / 20.1 to 21.2 ms | 16 ms |
| 1,000 undos at once | 4.87 to 5.03 ms | 20.3 to 20.4 ms | not budgeted |
| A fence at the top | 3.23 to 3.31 ms | 17.3 to 17.5 ms | 16 ms |

Recording each edit for undo added 0.4 ms to a letter: it was 1.36 to 1.38 ms at p50 before.

Only the long list is over the budget, because all of a block is split again for each edit. That is left for stage 6 of
[the live-preview spec](specs/2026-12-22-live-preview-editing.md). Memory was not measured.

### A selection over many blocks (2026-12-24)

The same harness and PC, `stress-20k.md`, one run. A press or a move is timed to the end of the frame that shows it.

| Measure | p50 / p95 | Budget |
| --- | --- | --- |
| A frame of a drag, in view | 0.78 / 0.98 ms | 16 ms |
| A frame of a drag that scrolls the page | 0.97 / 1.16 ms | 16 ms |
| Shift+Down | 1.40 / 1.58 ms | 16 ms |
| Select All | 0.78 / 0.83 ms | 16 ms |
| Copy all | 2.29 / 2.44 ms | 16 ms |
| Tab over all | 6.55 / 7.33 ms | 16 ms |
| Delete all | 1.21 / 1.44 ms | 16 ms |
| Its undo | 15.9 / 16.6 ms | 16 ms |

The undo splits all of the text again, which takes most of its time.

### Commands over the whole document (2026-12-24)

The same harness and PC, `stress-20k.md`, three runs. Each command is given with everything selected.

| Measure | p50 / p95 | Budget |
| --- | --- | --- |
| A caret that moves, with the state of all buttons | 0.74 to 0.79 / 0.87 to 0.93 ms | 16 ms |
| Bold, italic, strikethrough or inline code | 53.3 to 57.9 / 53.4 to 60.3 ms | 16 ms |
| Select All after one of these | 9.2 to 10.5 / 9.4 to 11.5 ms | 16 ms |
| Paragraph, heading 1 or 2 | 47.8 to 51.6 / 48.7 to 52.2 ms | 16 ms |
| Heading 3 to 6 | 56.9 to 60.5 / 57.4 to 65.0 ms | 16 ms |
| Bulleted, numbered or task list | 59.0 to 65.0 / 59.5 to 67.4 ms | 16 ms |
| Quote | 37.5 to 39.6 / 37.7 to 39.7 ms | 16 ms |
| Code block | 7.9 to 8.3 / 22.0 to 24.0 ms | 16 ms |
| The undo of any of them | 15.0 to 17.5 / 15.1 to 17.9 ms | 16 ms |

A command over all 20,000 lines is over the budget: it takes three or four frames, once. A block command also reads its
result again, to leave out what would change another block. That is left for stage 6. The rest of Edit mode is as fast as
before the commands: a steady scroll took 0.97 to 0.99 ms at p50 without them and 1.01 to 1.06 ms with them, measured
in turns.

Read mode did not change: load 15.7 to 15.8 ms, first frame 29.2 to 29.4 ms, steady scroll 0.41 to 0.42 ms at p50
and 0.59 to 0.62 ms at p95.

## Math (2026-12-25)

Method: release builds before the branch and after it, on the dev PC, three runs each, one after the other in turns.
`stress-20k.md` has no formula, so the numbers have to stay within the spread of those before.

| Measure | Before | After |
| --- | --- | --- |
| Load (parse and build the items) | 18.9 to 24.4 ms | 19.1 to 20.4 ms |
| First frame, including setup | 34.0 to 39.2 ms | 33.4 to 36.7 ms |
| Drawn idle frame, p50 / p95 | 0.02 / 0.05 to 0.07 ms | 0.02 to 0.03 / 0.05 ms |
| Steady scroll, p50 / p95 | 0.43 / 0.60 to 0.64 ms | 0.43 to 0.44 / 0.62 to 0.65 ms |
| Fling, p50 / p95 | 1.15 to 1.20 / 1.36 to 1.42 ms | 1.16 to 1.25 / 1.35 to 1.45 ms |
| Working set, peak sampled | 32.5 to 33.1 MB | 33.0 MB |

Measured again beside the diagrams, and with tables that scroll sideways, against the app without formulas: a steady
scroll took 0.48 to 0.49 ms at p50 and 0.65 to 0.68 ms at p95, before 0.46 and 0.66 to 0.69 ms. In Edit mode it took
1.13 to 1.18 ms at p50, before 1.14 to 1.21 ms. The PC was busy with other work.

Reading for Read mode, which looks for formulas, takes 10.6 ms for this document, and 10.5 ms without looking. For
10,000 short paragraphs with two formulas each it takes 28 ms in place of 10.

The slowest formulas found that are drawn, on the thread that draws: 100 areas as large as a picture of 1,806 by 1,806
pixels, one over the other, 0.5 s; a matrix of 3,000 letters, 0.06 s.

## Diagrams (2026-12-25)

Method: the same harness with `--diagrams` after the file. It opens the page, goes down 350 points at a time and waits
at each stop until the diagrams there are drawn. Then it goes back up, 60 points a frame, and draws 30 frames of the
still page. In between it zooms eight steps in and out at the top of the page. A frame that shows a new drawing is timed
from when the drawing is taken to the end of the frame. The harness is headless, so what the GPU does is not in these
numbers. What has to hold is in [the spec](specs/2026-12-24-diagrams.md#limits). Release build, the dev PC, three runs.

`tests/fixtures/markdown/diagrams.md` has one diagram of each type, and a flowchart of 150 nodes and 240 links:

| Measure | Result | Budget |
| --- | --- | --- |
| Until the last of the 18 diagrams has arrived | 66 to 67 ms | not budgeted |
| Frames until then, p50 / p95 / max | 0.29 / 2.5 to 2.6 / 4.5 to 4.6 ms | not budgeted |
| Steady scroll once all is drawn, p50 / p95 / max | 0.42 / 0.94 to 0.99 / 1.2 to 1.4 ms | max 16 ms |
| Idle frame, p50 / p95 | under 0.01 ms | 1 ms |
| Frames asked for when idle | 0 | 0 |

### The worst diagrams (2026-12-25)

The worst ones found within the limits, each alone with 60 paragraphs below it. In place of a file the harness gets
`--worst` and a name. The engine works on after a diagram is given up, and its time goes on until it is done. The
longest frame is one of all after the page is set up, the first with the drawing included.

| Name | Diagram | Engine done, budget 5 s | Longest frame, budget 16 ms, the first 45 ms |
| --- | --- | --- | --- |
| `links` | 19 boxes that each link to 19 others, with a label on each link | 3.9 s, given up after 2 s | 1.2 to 1.8 ms |
| `labels` | 40 boxes with 50 lines of text each | 28 to 32 ms | 31 to 39 ms |
| `branches` | A Git graph with 53 branches, whose SVG has 4.08 MB | 33 to 34 ms | 10 to 11 ms |

Only the first frame of `labels` is over 16 ms. While scrolling, all after it took at most 6 ms, and a step of the zoom
9 to 13 ms. When the next step comes before the page has settled, it can take 28 to 36 ms, and 23 to 27 ms for
`branches`. The drawing is scaled as a whole: with a new font size for each label, a step took 27 to 29 ms on a settled
page. Longer lines take longer, but fewer of them fit into 32 KB of code: 1,900 lines of 12 letters took 42 ms, once 50
ms while the PC was busy, and 1,200 of 22 letters 38 to 44 ms. The first frame with a database of 28 tables with 14
columns took 16 to 17 ms.

Since January 2027, `branches` is a Git graph with 133 branches, the most with 400 items. See
[the upgrade of Rune](#upgrade-of-rune-2027-01-01).

### A document without diagrams (2026-12-25)

`stress-20k.md` in Read mode, before the branch and after it, three runs each. The numbers after it have to stay within
the spread of those before.

| Measure | Before | After |
| --- | --- | --- |
| Load (parse and build the items) | 20.5 to 31.0 ms | 19.7 to 20.5 ms |
| First frame, including setup | 35.9 to 46.8 ms | 35.6 to 36.7 ms |
| Drawn idle frame, p50 / p95 | 0.02 to 0.03 / 0.05 ms | 0.02 / 0.05 to 0.06 ms |
| Steady scroll, p50 / p95 | 0.44 to 0.45 / 0.63 to 0.65 ms | 0.44 to 0.45 / 0.62 to 0.65 ms |
| Fling, p50 / p95 | 1.22 to 1.25 / 1.46 to 1.57 ms | 1.20 to 1.23 / 1.43 to 1.51 ms |
| Working set, peak sampled | 31.8 to 32.9 MB | 32.1 to 32.9 MB |

## Code in colors (2026-12-25)

Method: release builds of the app without colors and with them, on the dev PC, three runs each, in turns, with little
else running. Every document was timed in both modes with the harness above. "Before" is `main` with the harness running
`poll` in each frame, as the app does. The peak memory is the one that Windows keeps for a process. What has to hold is
in [the spec](specs/2026-12-25-code-highlighting.md#in-a-release-build) and in
[its plan](plans/2026-12-25-code-highlighting.md#task-8-look-measure-and-document).

`stress-20k.md`, which has 620 short blocks of Rust:

| Measure | Before | After | Budget |
| --- | --- | --- | --- |
| Read mode: load | 15.9 to 17.4 ms | 16.1 to 17.7 ms | not budgeted |
| Read mode: first frame, including setup | 29.7 to 32.3 ms | 30.7 to 32.0 ms | 500 ms |
| Read mode: drawn idle frame, p50 / p95 | 0.03 / 0.06 ms | 0.03 / 0.06 to 0.08 ms | 1 ms |
| Read mode: steady scroll, p50 / p95 | 0.44 to 0.46 / 0.58 to 0.60 ms | 0.45 / 0.59 to 0.61 ms | p95 8 ms |
| Read mode: fling, p50 / p95 | 1.04 to 1.07 / 1.25 to 1.27 ms | 1.08 to 1.12 / 1.31 to 1.37 ms | not budgeted |
| Read mode: peak memory | 33.1 to 33.5 MB | 33.8 to 34.7 MB | 250 MB |
| Edit mode: first frame, including the split | 26.0 to 30.2 ms | 25.7 to 26.2 ms | 500 ms |
| Edit mode: steady scroll, p50 / p95 | 1.05 to 1.09 / 1.23 to 1.28 ms | 1.05 to 1.06 / 1.22 to 1.23 ms | p95 8 ms |
| Edit mode: a letter in the middle, p50 / p95 | 1.96 to 2.05 / 2.09 to 2.28 ms | 1.97 to 1.99 / 2.08 to 2.11 ms | 16 ms |

### A document without a known language (2026-12-25)

The same document with no language on its fences. The numbers after have to stay within the spread of those before. In
the first three runs in Read mode, the first frame took 30.4 to 30.9 ms, before 30.0 to 30.2 ms. So Read mode was timed
in 20 more runs each, which are the ones here:

| Measure in Read mode | Before | After |
| --- | --- | --- |
| Load (parse and build the items) | 15.4 to 19.0 ms | 15.5 to 16.5 ms |
| First frame, including setup | 29.6 to 33.3 ms | 29.5 to 30.7 ms |
| Steady scroll, p50 / p95 | 0.43 to 0.45 / 0.56 to 0.60 ms | 0.43 to 0.45 / 0.57 to 0.59 ms |
| Peak memory | 33.2 to 33.6 MB | 33.2 to 33.7 MB |

In Edit mode, with three runs, the first frame took 26.1 to 27.4 ms, before 25.6 to 26.6 ms. A steady scroll took 1.21
to 1.26 ms at p95, before 1.23 to 1.24 ms, and a letter 2.03 to 2.04 ms, before 2.10 to 2.19 ms.

### Long and slow blocks (2026-12-25)

One block of Rust with 300, 1,000 or 5,000 lines (13, 42 and 211 KB), and 40 different blocks of 16 KB that are slow to
read. The first are `_a` as Wolfram and `<?php> ` as Svelte in turns, once with each of them in the middle. The others
are `{""@@` as LESS, among the slowest found. Read mode:

| Document | First frame, before | After | Steady scroll at p95, before | After |
| --- | --- | --- | --- | --- |
| 300 lines | 11.7 to 12.1 ms | 12.4 to 12.7 ms | 0.25 to 0.27 ms | 0.32 to 0.33 ms |
| 1,000 lines | 16.3 to 16.5 ms | 16.6 to 17.1 ms | 0.32 to 0.34 ms | 0.42 to 0.44 ms |
| 5,000 lines | 42.9 to 43.8 ms | 43.8 to 44.6 ms | 0.37 to 0.38 ms | 0.46 to 0.48 ms |
| 40 blocks of Wolfram and Svelte | 44.1 to 45.3 ms | 53.9 to 55.3 ms | 0.39 to 0.48 ms | 0.40 to 0.96 ms |
| 40 blocks of LESS | 43.5 to 44.1 ms | 64.5 to 65.2 ms | 4.5 ms | 24.7 to 24.9 ms |

Edit mode, with a letter in the middle of the document:

| Document | First frame, before | After | A letter at p95, before | After | Budget for a letter |
| --- | --- | --- | --- | --- | --- |
| 300 lines | 12.0 to 12.9 ms | 12.7 to 13.4 ms | 0.82 to 0.85 ms | 1.12 to 1.17 ms | 16 ms |
| 1,000 lines | 15.2 to 15.6 ms | 15.8 to 16.1 ms | 1.01 to 1.04 ms | 1.03 to 1.06 ms | 16 ms |
| 5,000 lines | 16.4 to 16.9 ms | 16.8 to 16.9 ms | 1.45 to 1.46 ms | 1.45 to 1.54 ms | 16 ms |
| 40 blocks of Wolfram and Svelte | 55.0 to 56.8 ms | 64.8 to 68.2 ms | 2.8 to 2.9 ms | 12.4 to 13.6 ms | 42 ms |
| 40 blocks of LESS | 55.7 to 56.2 ms | 75.3 to 76.2 ms | 3.5 ms | 45.3 to 46.2 ms | not budgeted |

All budgets here are met but one: the blocks of LESS scroll at three times the 8 ms, in Edit mode too, with 25.7 to 26.1
ms at p95 and 5.1 to 5.2 ms before. They are made to be slow, and this is accepted. In the blocks of 1,000 and 5,000
lines the letter is below the part with colors. With text before the block, so that the letter is within that part, it
took 1.38 to 1.44 and 1.98 to 2.02 ms at p95, before 1.15 to 1.18 and 1.64 to 1.72 ms.

### Reading code (2026-12-25)

`cargo bench -p nagira-render --bench code`, for 16 KB each. The slowest came from a search over 183 languages, with
13.6 million texts of a few pieces repeated:

| Code | Result | Budget |
| --- | --- | --- |
| Usual code, Rust | 0.105 ms | 0.5 ms |
| SCSS | 21.3 ms | 25 ms |
| LESS | 19.9 ms, 21.2 ms with another text of the search | 25 ms |
| CSS | 19.8 ms | 25 ms |
| Sass, with the text of SCSS (not in the bench) | 21.2 ms | 25 ms |
| Svelte | 10.1 ms | 25 ms |
| ABAP and Wolfram | 9.3 and 9.2 ms | 25 ms |
| Astro, HTML and MDX | 8.5, 7.0 and 5.7 ms | 25 ms |

The search missed Sass with 16 KB, and other languages can have slower texts too. The slowest it found in those that are
not style sheets took 11 ms. With 8 KB the slowest took 21.0 ms, in a search of 24.4 million texts. 29 files of CSS
found on the PC took 0.22 ms at most for each 16 KB.

The Windows release binary has 52,756,480 bytes, and had 51,723,264 without colors. A phone and the GPU were not
measured.

## The header of code blocks (2026-12-26)

Method: release builds of the harness before and after [the header](specs/2026-12-26-code-block-header.md), on the dev
PC, three runs each, in turns, with other work taking about 15 % of the processor. "Before" has the code that the branch
started from. The peak memory is the one that Windows keeps for a process. `stress-20k.md`, which has 620 short blocks of
Rust:

| Measure | Before | After | Budget |
| --- | --- | --- | --- |
| Read mode: load | 16.8 to 18.0 ms | 18.4 to 20.3 ms | not budgeted |
| Read mode: first frame, including setup | 32.5 to 33.8 ms | 33.4 to 35.7 ms | 500 ms |
| Read mode: drawn idle frame, p50 / p95 | 0.03 / 0.06 ms | 0.03 / 0.14 ms | 1 ms |
| Read mode: steady scroll, p50 / p95 | 0.46 / 0.60 ms | 0.49 / 0.66 to 0.69 ms | p95 8 ms |
| Read mode: fling, p50 / p95 | 1.12 to 1.15 / 1.34 to 1.37 ms | 1.07 to 1.11 / 1.24 to 1.30 ms | not budgeted |
| Read mode: peak memory | 33.2 to 34.2 MB | 33.8 to 34.4 MB | 250 MB |
| Edit mode: first frame, including the split | 26.2 to 29.1 ms | 27.5 to 28.7 ms | 500 ms |
| Edit mode: drawn idle frame, p50 / p95 | 0.22 to 0.23 / 0.26 to 0.27 ms | 0.22 to 0.24 / 0.42 to 0.51 ms | 1 ms |
| Edit mode: steady scroll, p50 / p95 | 1.08 to 1.12 / 1.30 to 1.55 ms | 1.10 to 1.13 / 1.30 to 1.35 ms | p95 8 ms |
| Edit mode: a letter in the middle, p50 / p95 | 2.05 to 2.09 / 2.17 to 2.82 ms | 2.09 to 2.23 / 2.20 to 2.60 ms | 16 ms |
| Edit mode: peak memory | 80.0 to 80.9 MB | 81.7 to 82.0 MB | 250 MB |

All budgets are met. In Read mode the load takes up to 2.3 ms more, and the scroll up to 0.09 ms at p95. A drawn idle
frame at p95 takes 0.08 ms more there, and up to 0.25 ms in Edit mode. The harness has 41,581,056 bytes, and had
41,537,536. A phone and the GPU were not measured.

## Links (2026-12-27)

The document of 20,000 lines, which has 620 plain addresses, before Read mode knew addresses and links and after. The
median of five runs in turns on the dev PC, with the harness above:

| Measure | Before | After | Budget |
| --- | --- | --- | --- |
| Load (parse and build the items) | 16.8 ms | 23.2 ms | not budgeted |
| First frame, including setup | 31.1 ms | 37.8 ms | 500 ms |
| Drawn idle frame, p50 / p95 | 0.03 / 0.06 ms | 0.03 / 0.06 ms | 1 ms |
| Steady scroll, p50 / p95 | 0.46 / 0.60 ms | 0.47 / 0.60 ms | p95 8 ms |
| Fling, p50 / p95 | 1.11 / 1.33 ms | 1.13 / 1.34 ms | not budgeted |

Finding the addresses is half of what the load takes longer: `cargo bench -p nagira-markdown --bench parse` gives 18.1 ms
for Read mode, before 14.8 ms. For the other modes, which look for none, it gives 11.9 ms, before 14.7 ms. 20,000
paragraphs with three addresses each take 110.9 ms.

`cargo run --release -p nagira-ui --example measure --features measure -- --links` has a paragraph of 10,000 links, the
most that work in one, and 2,000 headings. Each time includes the frame:

| Measure | p50 | p95 |
| --- | --- | --- |
| A move of the mouse over the paragraph | 4.65 ms | 5.02 ms |
| A jump to the heading in the middle | 4.80 ms | 5.04 ms |

A phone was not measured.

## Typing in a flowchart (2027-01-01)

`--flowchart` after the file types 60 letters in the first box of the flowchart at its start, one after the other, and
waits for each drawing. Before and after the open diagram got a thread of its own, two runs each in turns, on the dev
PC. The last chart has 600 lines of text in its boxes, so its drawing waits for a pause of 0.3 seconds:

| Chart | Measure | Before, p50 / p95 | After, p50 / p95 |
| --- | --- | --- | --- |
| 50 boxes | A letter and its frame | 1.8 / 2.3 ms | 1.8 / 1.9 ms |
| | Until its drawing shows | 6.6 / 7.1 ms | 6.0 / 6.5 ms |
| 150 boxes | A letter and its frame | 4.8 / 6.0 ms | 4.8 / 5.2 ms |
| | Until its drawing shows | 27.7 / 30.3 ms | 27.2 / 28.3 ms |
| 150 boxes of 4 lines | A letter and its frame | 6.4 / 7.5 ms | 6.7 / 7.4 ms |
| | Until its drawing shows | 32.7 / 34.8 ms | 294 / 298 ms |

No frame took more than 10.5 ms. The thread draws as fast as before. What it gains is that a slow diagram above or below
does not hold up the one that is typed in, and that a very large one is not laid out anew with each letter.

### The first version (2027-01-01)

Each measure is the middle one of three runs, in turns with the version before adding with the mouse, which has neither
the plus nor the names for a screen reader. The chart of 150 boxes is the one in `diagrams.md`. In the last rows it
stands above all of `stress-20k.md`:

| Chart | Measure | Before, p50 / p95 | After, p50 / p95 |
| --- | --- | --- | --- |
| 50 boxes | A letter and its frame | 2.1 / 2.2 ms | 2.1 / 2.5 ms |
| | Until its drawing shows | 9.4 / 9.9 ms | 9.6 / 10.1 ms |
| 150 boxes | A letter and its frame | 5.3 / 6.0 ms | 5.6 / 6.1 ms |
| | Until its drawing shows | 24.5 / 25.1 ms | 25.2 / 25.9 ms |
| | A new box and its frame | | 5.1 / 6.6 ms |
| | A deleted box and its frame | | 4.5 / 5.4 ms |
| 150 boxes, 20,000 lines below | A letter and its frame | 7.0 / 7.5 ms | 7.3 / 7.8 ms |
| | Until its drawing shows | 27.1 / 27.8 ms | 27.7 / 28.8 ms |
| | A new box and its frame | | 8.6 / 10.8 ms |
| | A deleted box and its frame | | 8.3 / 10.1 ms |

- While other programs kept the PC busy, a few frames of the last chart took up to 26 ms. 95 of 100 took less than 16.
- A paste of 10 MB on a box is refused in 5 to 11 ms, and nothing is written.
- With a box selected and nothing typed, a frame takes 0.01 ms. No drawing is made.
- Typing a letter and taking it back 500 times holds 1 to 6 MB more than doing so 50 times. Then it stays as it is: in a
  run of 8,000 such keys, 40.7 MB were held after 1,000 and 41.2 MB at the end. The undo list keeps 1,000 steps.
- `stress-20k.md` takes the same time as before in Read and in Edit mode, to start, to scroll and to type.
- The Windows app has 54.9 MB. That is 660 KB more than before the first diagram in Edit mode. The plan expected less
  than 300 KB. About 290 KB is the code that writes the changes of a chart. It has the shapes, the kinds of arrows and
  the directions already, which the page does not offer yet. The rest is mostly the page itself.

## Upgrade of Rune (2027-01-01)

From `8a0a7bd` to `5f6a44b`, old and new in turns on the dev PC, with other programs running. Each measure is the middle
one of 5 to 9 runs, of 3 for links, tables and the largest drawings:

| Document | Measure | Before | After | Budget |
| --- | --- | --- | --- | --- |
| `stress-20k.md`, Read mode | First frame, including setup | 57.8 ms | 49.5 ms | 500 ms |
| | Steady scroll, p50 / p95 | 0.64 / 1.05 ms | 0.62 / 0.99 ms | p95 8 ms |
| | Fling, p50 / p95 | 1.59 / 2.21 ms | 2.30 / 3.01 ms | not budgeted |
| | Peak memory | 34.8 MB | 35.2 MB | 250 MB |
| `stress-20k.md`, Edit mode | First frame, including the split | 37.5 ms | 33.1 ms | 500 ms |
| | Steady scroll, p50 / p95 | 2.31 / 3.49 ms | 2.79 / 4.23 ms | p95 8 ms |
| | Fling, p50 / p95 | 4.71 / 6.66 ms | 7.62 / 9.73 ms | not budgeted |
| | A letter in the middle, p50 / p95 | 4.05 / 5.49 ms | 4.96 / 5.98 ms | 16 ms |
| | Peak memory | 83.7 MB | 78.3 MB | 250 MB |
| `diagrams.md` | Until the last drawing | 91 ms | 85 ms | |
| | Steady scroll, p50 / p95 | 0.74 / 2.04 ms | 0.89 / 2.32 ms | p95 8 ms |
| | A letter in the flowchart, p50 / p95 | 0.79 / 1.24 ms | 1.45 / 2.09 ms | 16 ms |
| 10,000 links | A move of the mouse, p50 / p95 | 7.3 / 8.7 ms | 9.1 / 10.3 ms | 16 ms |
| | A jump to a heading, p50 / p95 | 7.5 / 7.9 ms | 10.1 / 11.2 ms | 16 ms |
| | Peak memory | 43.2 MB | 49.0 MB | 250 MB |
| Table of 1,000 rows, Edit mode | A letter in the middle, p50 | 251 ms | 314 ms | 16 ms |
| Git graph of 53 branches | Until it shows | 62 ms | 18 ms | |
| | Steady scroll, p50 / p95 | 7.4 / 9.0 ms | 1.1 / 1.9 ms | p95 8 ms |
| | Peak memory | 61.8 MB | 39.4 MB | 250 MB |
| The Windows app | Size | 54.9 MB | 59.9 MB | |

- Only the first fling is slower. Over 7,500 frames of flings in one run, both versions take the same: 1.46 ms before
  and 1.39 ms after, at p50. No function of Rune stands out in the samples.
- The table was far over the budget before (issue 49). Two thirds of each frame are one loop of Rune in both versions:
  for each text field of the frame before, it goes through all the fields of the new one.
- Everything else that was within its budget still is.

A dashed line is one line in the drawing now, so diagrams with many of them have the general limit of 400 items instead
of 100. The worst found with mostly dashed lines, each alone in the window, with the peak memory of all of the app:

| Diagram | Peak memory |
| --- | --- |
| Entity relationships | 67 MB |
| Classes | 55 MB |
| Git graph | 54 MB |
| Requirements | 49 MB |
| Blocks | 43 MB |
| Flowchart, with solid arrows 40 MB | 38 MB |
| Sequence | 38 MB |

No frame took more than 16 ms. The largest drawing has 1.7 MB as the engine writes it. The Git graph with 133 branches
shows after 11 to 40 ms, and its longest frame takes 5 to 10 ms.

Long boxes are drawn as rectangles since then. As areas of points they became pictures as large as the window once they
reached past 8,191 pixels, and with many of them each frame made all anew. Peak private memory before and after:

| Diagram | Before | After |
| --- | --- | --- |
| Flowchart of 40 boxes in 8 subgraphs, 315 dotted arrows with 4 lines of text | 275 MB | 47 to 55 MB |
| Sequence of 390 messages that each start an activation | 177 MB | 27 MB |

A still page with the flowchart took 56 ms for each frame, and takes 0.01 ms. The most peak memory found now, as in the
first table, is 107 MB, for a user journey with 390 tasks. A Git graph with 380 cherry-picks takes 87 MB.
