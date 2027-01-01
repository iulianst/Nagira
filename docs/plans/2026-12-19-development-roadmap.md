# Development roadmap

High-level order of work. Each milestone gets its own spec in `docs/specs/` and detailed plan in `docs/plans/`
before it starts. Structure: [architecture.md](../architecture.md). Stack: [stack-decision.md](../stack-decision.md).

## M0: Repository setup (done 2026-12-19)

- Git repository, `.gitattributes` with no line-ending conversion.
- Architecture and folder structure.
- Tools on the dev PC: cargo-deny, cargo-nextest, cargo-machete. Android SDK/NDK deferred.

## M1: Spikes

Answer the open risks before building on them. Each spike ends with a short written result in `docs/`.

1. **Rune on every target.** A window with text, built from the pinned Rune commit, on Windows, Linux,
   macOS, Android and iOS (the last two may start in CI only).
2. **Live preview fit.** Can `rune-edit` show hidden ranges, per-range styles and embedded widgets over raw
   Markdown? Decides between `rune-edit` and Nagira's own editor view.
3. **Math rendering.** Compare Rust math layout options: quality, size, speed, license.
4. **`rune-markdown` offsets.** Confirm exact byte ranges for nested structures, CRLF and BOM input.

## M2: Basic viewer (first test version)

The seven items under "First test version" in the project overview, in this order:

1. Cargo workspace, toolchain, lints, release profile, `cargo-deny` config (done 2026-12-21): pedantic clippy
   for the shipping crates, release profile (`lto`, `codegen-units = 1`, `strip`), static CRT on Windows,
   and `deny.toml` with the license allow list the tree needs.
2. Localization foundation (done 2026-12-21): `nagira-i18n`, with every visible string taken from an English
   catalog, the system language choosing the catalog, and Rune's own menu words following it. It came before
   the viewer adds more text, because strings are harder to move later. See [the spec](../specs/2026-12-21-i18n.md).
3. `nagira-core`: byte-exact load, newtypes, encoding and line-ending detection.
4. `nagira-markdown`: block tree from parse events, keyed by byte range.
5. `nagira-render` and `nagira-ui`: render the supported elements, virtualized (done 2026-12-21, see [the spec](../specs/2026-12-21-large-documents.md)), light/dark theme.
6. `nagira-platform`: document picker on mobile (the desktop file dialog is in `nagira-ui`). The Android app that
   shows the viewer, with a bundled document, is done (2026-12-22, see [its spec](../specs/2026-12-22-android-viewer.md)). The Android picker is done (2026-12-22, tried
   on a Galaxy S8, see [its spec](../specs/2026-12-22-android-picker.md)); the iOS app is not started.
7. Round-trip corpus and 20k+ line stress document in `tests/fixtures/` (done 2026-12-21, see [the corpus spec](../specs/2026-12-21-round-trip-corpus.md) and [the large-documents spec](../specs/2026-12-21-large-documents.md)). Edit-locality and property tests come with M3.
8. CI for fmt, clippy, tests, deny and builds of all five targets: the workflow is written (2026-12-21, see [the CI spec](../specs/2026-12-21-ci.md)); the first run on GitHub is pending. iOS is checked for the UI crate until the iOS shell exists.
9. Performance check: startup, RAM and scrolling on desktop (done 2026-12-21, see [docs/performance.md](../performance.md)) and the Android emulator (done 2026-12-21, see [the phone spec](../specs/2026-12-21-phone-performance.md)); a physical phone (measured 2026-12-22; open: the app crashes there, [known issue 14](../known-issues.md)).

## M3: Live-preview editing

Editing over the raw source, with the round-trip test suite as the gate for every editing command. Caret,
selection, undo, IME, save, external-change detection. Progress is by stage in
[its spec](../specs/2026-12-22-live-preview-editing.md); writing, and undo and redo, are done (2026-12-23), and so are
[selection across blocks](2026-12-23-selection.md) and [commands](2026-12-23-commands.md) (2026-12-24). Edit mode can be
chosen on the desktop. The last stage, finishing, is open.

## M4: Rich blocks

Tables, images, code highlighting, Mermaid diagrams, math. All lazy, with bounded caches, and off the UI thread. Only
the colors of code are worked out on it, with a limit on the time in a frame.

Images are shown on the desktop since 2026-12-24 ([spec](../specs/2026-12-24-images.md)). In Edit mode, those in a line
with other text still show their alt text.

Tables are edited on the page in Edit mode, cell by cell, since 2026-12-24 ([spec](../specs/2026-12-24-tables.md)). The
alignment of a column is not changed there yet.

Formulas and chemistry are drawn in Read mode since 2026-12-25 ([spec](../specs/2026-12-24-math.md)). In Edit
mode they are drawn too since 2026-12-30, and a click opens one to change it in its drawing
([spec](../specs/2026-12-25-formula-editing.md)). Matrices and chemistry open a line with their TeX. Still to come:
inserting a formula from the toolbar, buttons for its parts, names such as `\alpha` in the drawing, selecting in it, and
the cells of a matrix.

Mermaid diagrams are drawn in Read mode since 2026-12-25 ([spec](../specs/2026-12-24-diagrams.md)). In Edit mode they
are drawn too since 2026-12-31, and can be deleted, copied and quoted there. One that
cannot be drawn says why and leads to its line in Source Edit ([spec](../specs/2026-12-25-diagram-editing.md)).
The first version of the flowchart editor is complete since 2027-01-01: a click selects a box or an arrow, its text is
typed on the picture, and Backspace or Delete takes it out of the code. Ctrl+Enter, the plus on a box and the right-click
menu add a box. Still to come: connecting two boxes that are there, shapes, colors and kinds of arrows, and inserting a
flowchart.

Code has colors in Read and Edit mode since 2026-12-25 ([spec](../specs/2026-12-25-code-highlighting.md)).

Each code block shows its language and has a button to copy its code since 2026-12-26
([spec](../specs/2026-12-26-code-block-header.md)). In Edit mode the language is changed there.

Links can be followed in Read mode since 2026-12-27 ([spec](../specs/2026-12-25-links.md)). In Edit mode they cannot.

Since 2026-12-31 scenarios test the whole app: it opens a file without a window, gets clicks and keys, and saves
([spec](../specs/2026-12-30-scenario-tests.md)). Their pictures are compared on one PC.

## M5: Editor features

Find/replace, spellcheck, accessibility, keyboard shortcuts, touch selection on mobile.

## M6: Workspace

Folder view, folder watching, workspace search, recent files.

## M7: Hardening and release

Performance budgets enforced in CI, binary size tracking, packaging and signing per platform.

## M8: Version history and device sync

Direct sync between a desktop and a phone on the same Wi-Fi, with one version history shared by both, and no
account or server. See [the spec](../specs/2026-12-22-nagira-version-history-and-device-sync.md). Stages, in
the spec's order:

0. Connection trial: a throwaway app on a desktop, a real iPhone and a real Android phone. It is the biggest
   risk and runs before any sync product code, so it need not wait for M3–M7.
1. History on desktop: snapshot store, history list, diff, restore and cleanup. Builds on saving and
   external-change detection (M3).
2. One-way sync: pairing, then desktop to phone, read-only on the phone.
3. History on the phone: the shared history list, the 30-day limit and fetching older versions.
4. Editing on the phone: two-way sync, conflicts, deletes and renames. Needs editing on mobile (M3, M5).

The spec leaves some values to confirm before stage 1, and two technical questions for stage 0. The
libraries it names (iroh, SQLite, zstd) go into [stack-decision.md](../stack-decision.md) before they are
added.

