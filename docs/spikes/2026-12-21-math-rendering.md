# Spike 3 result: math rendering

Date: 2026-12-21. Verdict: **use RaTeX's parser and layout crates (`ratex-parser`, `ratex-layout`, MIT) for
math in M4**, behind a cargo feature, and draw the display list with Rune. The choice is made from measured
coverage, speed and binary size. Visual quality was checked by eye on 11 of the 51 formulas that render, and
one defect was found (`\tag`, see [known-issues.md](../known-issues.md)). The rest of the M4 gate is listed
below.

Prototype: `spikes/math-render` (crate `math-render-spike`). Corpus: `spikes/math-render/corpus.txt`, 56
formulas in 10 groups, written for this spike (not copied from another engine's corpus).

## Options compared

| Option | Status | Coverage (corpus) | Speed | Binary cost | Platforms | Licence | Verdict |
|---|---|---|---|---|---|---|---|
| **RaTeX parser + layout** (`ratex-parser`, `ratex-layout` 0.1.16) | Built and measured | 51 of 56 render; the 5 failures are 2 unsupported commands (`multline`, `\mbox`), 1 unknown command and 2 malformed inputs. No panics | Layout and display list 2 to 186 µs per formula (p50 2 to 121 µs, p90 max 186 µs, `\ce`) | +1.83 MB without `mhchem`; `mhchem` (`\ce`, `\pu`) adds +2.42 MB | Pure Rust. `cargo check` passes for `aarch64-linux-android` and `aarch64-apple-ios` (not linked or run) | MIT; KaTeX fonts SIL OFL 1.1 | **Chosen** |
| RaTeX inside Rune's sandbox (`rune-kit-core`, feature `math`) | Read, not built | Same engine (RaTeX), so the same formulas | Runs off the UI thread with a 250 ms deadline, 16 KiB input cap, 40M fuel, 16 MiB memory cap | Not measured as a whole. Assets: wasm 298 KB and KaTeX fonts 268 KB, both deflated, plus the `wasmi` interpreter (not measured) | Native and web targets | Rune is MIT | Rejected for Nagira. Its `view` is `pub(crate)`, so it renders only inside Rune's Kit Markdown renderer. Using it would add the whole Kit crate, which the stack document does not list |
| typst + MiTeX | Not built | n/a | n/a | Not measured here. Public reports give about +40 MB, which I did not verify | n/a | Apache-2.0 | Rejected: much larger than the RaTeX path, and LaTeX is translated to Typst math, a second place where formulas can break |
| `pulldown-latex` (LaTeX to MathML) | Read, not built | n/a | n/a | n/a | n/a | MIT | Rejected for rendering: it produces MathML and has no layout. Nagira has no MathML engine |
| `katex-rs` | Read, not built | n/a | n/a | n/a | n/a | n/a | Rejected: it produces HTML and MathML and needs a DOM |

## Measurements

Dev PC (Windows 11, release build, stripped for size). Speed numbers are per formula over 50 runs, with the
display list built and then the SVG string:

- Cold first formula: 0.42 ms, including the lazy font metrics.
- Layout and display list: p50 2 to 121 µs. The slowest formula at p90 was `\ce{H2SO4 + 2NaOH -> Na2SO4 + 2H2O}`,
  at 186 µs. Nothing approaches the 16 ms frame budget.
- SVG string (only for the spike's PNG check): p50 1 to 95 µs.
- Binary, stripped, Windows x64: no RaTeX 124 KB; parser and layout without `mhchem` 1.95 MB; with `mhchem`
  4.37 MB; with `ratex-svg` 4.39 MB. `ratex-svg` is not needed to draw the display list, so the lean number is
  the one that matters.
- KaTeX font files (the glyph outlines a painter needs): 20 TTF files, 514 KB in total, under SIL OFL 1.1.
  Rune's bundled pack is 268 KB deflated.

## Failures

- `\begin{multline}`: `No such environment`. Unsupported.
- `\mbox{...}`: `Undefined control sequence`. Unsupported.
- `\unknowncommand{x}`: `Undefined control sequence`. Correct: an error, the user sees the source.
- `\frac{a}{` and a stray `}`: parse errors with positions. Correct.

These are the cases where Nagira shows the source with an error mark instead of a formula. Nothing is hidden.

## Visual check

I rendered each formula to PNG with resvg, using the KaTeX outlines, and looked at 11 of them:

- Good: the quadratic formula (fractions, roots, scripts), the `\ce` chemistry line, a matrix and `cases`,
  an `array` with `\hline` (the rules are drawn), `\xleftarrow[g]{f}`, colour (`\color`, `\textcolor`), `gather`
  with equation numbers, `\mathscr`, decorations (`\overline`, `\underline`, braces with labels), and nested
  fractions in script style.
- Defect: `x \tag{1}` renders as `x(1)`, not as a right-aligned equation number. Logged in
  [known-issues.md](../known-issues.md).
- Minor: the overbrace and underbrace joints look slightly segmented at this size. Check at display size in M4.

The other 40 rendered formulas were not looked at. The M4 gate below covers them.

## Decision and M4 gate

Use `ratex-parser` and `ratex-layout`, pinned exactly (`=0.1.16`) in the workspace, with the display list painted
through Rune. Keep math behind a `math` cargo feature, and `mhchem` behind its own feature, because it costs
2.4 MB. The UI thread never runs formula layout.

Before M4 ships math, these have to be in place. The first three are the gaps this spike found:

1. **Panics and time.** RaTeX has no deadline and no input cap, and the spike saw no panics on 56 inputs.
   Run layout on a worker thread, cap input at 16 KiB (Rune's limit), catch panics at the worker, and set a
   wall-clock deadline. Add a fuzz-style test over random TeX before trusting the engine with user files.
2. **`\tag` placement.** Report upstream, and pre-process `\tag{n}` in display math until fixed.
3. **Coverage.** Report `multline` and `\mbox` upstream; `\mbox` can map to `\text` in the meantime.
4. **Visual check of the whole corpus** at display size, with the outlines drawn by Rune, not by resvg.
5. **Single publisher.** The RaTeX crates on crates.io are published by one account (checked for
   `ratex-layout` and `ratex-svg`), and `ratex-layout` was first published about nine months ago. Pin the
   version exactly, keep the renderer behind one module so the engine can be replaced, and check the licence
   and the measured corpus split on every upgrade.

Fallback, if RaTeX stops working: Rune's `rune-kit-core` path, which runs the same engine in a sandbox. It
needs the Kit crate or a copy of its math module.

## Not covered

- Inline math (`$...$`) and its baseline. The spike measured display style only; inline style differs by
  one flag in the layout options and needs its own check in M4.
- Linking and running on Android and iOS devices. Both pass `cargo check`; the device build is part of the M4
  work and of the mobile CI.
