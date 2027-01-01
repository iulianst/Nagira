# Architecture

How Nagira's code is split and how data moves through it. The stack itself is in
[stack-decision.md](stack-decision.md); the rules this structure enforces are in [coding-rules.md](coding-rules.md)
and [round-trip-fidelity.md](round-trip-fidelity.md).

## Data flow

One direction only:

```
input → command → source edit → incremental re-parse → render model update → view
```

The viewer uses the same path without the edit step: load bytes → parse → render model → view. Nothing in the
view changes document state directly.

The source buffer holds the file's raw bytes and is the only copy of the text. Everything derived from it
(blocks, styles, hidden markers, widgets, search hits) is keyed by source byte range and rebuilt from it.

## Crates

```
nagira-core        no dependencies on UI or platform

nagira-i18n        no dependencies on the other crates (Fluent and the system language only)
   ▲
nagira-markdown    depends on core, rune-markdown
   ▲
nagira-render      depends on core, markdown (no UI framework)
   ▲
nagira-ui          depends on render, platform, Rune  ← the only crate that uses Rune
   ▲
apps/*             thin shells: desktop binary, Android and iOS projects
```

`nagira-platform` sits beside the stack: `nagira-ui` and the apps use it, the core crates never do. What
`nagira-core` needs from the system, such as how a saved file takes the old one's place, is passed in.

| Crate | Folder | Owns |
|---|---|---|
| `nagira-core` | `crates/core` | Source buffer (raw bytes, never normalized). `ByteOffset`, `ByteRange`, `BlockId` newtypes. Detection (not conversion) of encoding, BOM and line endings. Load and save. What the address of a link means, and whether it may open. Later: edits, undo, search. |
| `nagira-markdown` | `crates/markdown` | Wraps `rune-markdown`. Turns parse events into a nested block tree keyed by byte range (nested lists, quotes and code blocks are kept, not flattened). Finds the plain addresses, for Read mode only, and the formulas, and reads their TeX into parts to edit them. Reads a flowchart with the byte range of each box and arrow, and turns an action on them into a few changed bytes. Cuts a document into pieces for the editor's fields, each with the quotes and items around it. Later: incremental re-parse by block. |
| `nagira-render` | `crates/render` | Framework-free render model: per-block styled spans, hidden or dimmed markers, widgets (image, table, code block), all keyed by byte range. Says what the editor's field for a piece shows and hides. Lists the links of each row and cell, and finds a heading by its name. Finds the language of a code block and what each part of its code is. Bounded caches for decoded images. |
| `nagira-i18n` | `crates/i18n` | Every text the user reads, as a `Message` enum. Fluent catalogs compiled in, the English one as the source. The system language picks the catalog. |
| `nagira-ui` | `crates/ui` | Nagira's thin view layer over Rune: virtualized block list, painting of the render model, input to commands, light and dark theme from the system setting. Draws formulas and Mermaid diagrams in the background, and keeps the pictures of the formulas. Gives code its colors, and keeps them as long as a built row shows them. Follows links, and shows where they lead. Takes its text from `nagira-i18n`. |
| `nagira-platform` | `crates/platform` | OS services: today the config folder, the bytes of a path, what a replaced file keeps, downloads and peak memory; later document pickers, app lifecycle and memory-pressure signals. Per-OS implementations live inside it. The only place for `cfg(target_os)` in product code and for `unsafe`. |
| app shells | `apps/desktop`, `apps/android`, `apps/ios` | Startup, allocator (`mimalloc`), logging setup, packaging. No logic. |

All library crates except `nagira-platform` use `#![forbid(unsafe_code)]`. Library crates use `thiserror`;
only the app shells use `anyhow`.

## Threads

The UI thread only applies results. File reads, parsing of large inputs, image decoding, diagram and math
rendering, file watching and search run on background workers and send results back to it. A still window does no work.

Code gets its colors on the UI thread. Once this has taken 4 ms in a frame, no further block is read in it, and the
next frame goes on ([code highlighting](specs/2026-12-25-code-highlighting.md)).

A formula is drawn on a thread that runs RaTeX, writes the result as an SVG with the outlines of the letters, and lets
Rune turn that into a picture. A second thread gives up a formula that takes too long. Both run only while a formula near
the visible part has to be drawn ([math](specs/2026-12-24-math.md)).

A diagram is worked out on a thread that runs `rune-mermaid` up to its SVG and reads that back into shapes and labels.
A second thread gives up a diagram that takes too long. Both run only while a diagram near the visible part has to be
drawn ([diagrams](specs/2026-12-24-diagrams.md)). The same layout gives the places of the boxes and arrows of a
flowchart, so that they can be clicked. In Edit mode a diagram is one piece, and its code never shows. The one with the
caret has a thread of its own, so a slow one beside it does not hold it up
([editing them](specs/2026-12-25-diagram-editing.md)).

A click on a link in Read mode asks `nagira-core` what its address means (`links.rs`). An address of the web or of mail
goes to the system, which opens the browser or the mail program. A heading is found by its name, and the page scrolls. A
Markdown file goes the way of the files in the list (`crates/ui/src/links/open.rs`): it is looked up and read on a
worker thread, and `request.rs` keeps the one thing that was asked for last. All else is refused with a message, before
anything looks at it ([links](specs/2026-12-25-links.md)).

Each file has a line of jobs of its own (`crates/ui/src/io/lines.rs`): its reads, its saves and the looks at it after a
change come one after the other. So what the app learns of a file comes in the order in which it was so.

The app goes online only for the images of a document that are on the web, and only when Settings allows it
([images](specs/2026-12-24-images.md)).

## Tests

- Unit tests next to the code in each crate.
- Integration and property tests in each crate's `tests/` folder.
- Round-trip golden corpus in `tests/fixtures/roundtrip/` at the workspace root, shared by all crates,
  including the 20k+ line stress document.
- Benchmarks (`criterion`) in each crate's `benches/` folder.
- Headless UI tests in `crates/ui/tests/`.
- Scenarios of the whole app in `tests/fixtures/scenarios/`: a file, clicks and keys, and the file that is expected.
  `apps/desktop/tests/scenarios/` starts the app for each, without a window
  ([scenario tests](specs/2026-12-30-scenario-tests.md)). On one PC, their pictures are compared with approved ones.

## Folder layout

```
.github/workflows/      CI: fmt, clippy, tests, cargo-deny, builds for all five targets
apps/desktop/           Windows, Linux and macOS binary
apps/android/           Android project around the UI crate
apps/ios/               Xcode project around the UI crate
crates/core/
crates/i18n/            messages and catalogs (locales/*.ftl)
crates/markdown/
crates/render/
crates/ui/
crates/platform/
docs/                   all documentation (specs/ and plans/ inside)
tests/fixtures/roundtrip/
tests/fixtures/scenarios/
```
