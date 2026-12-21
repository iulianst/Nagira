# Plan: basic Markdown viewer (open and render a file)

Spec: [docs/specs/2026-12-19-markdown-viewer.md](../specs/2026-12-19-markdown-viewer.md).
Architecture: [docs/architecture.md](../architecture.md). Each step ends green: fmt, clippy, tests.

## 1. Crates (this step)

- `crates/core` (`nagira-core`): `Source` — raw bytes of a document, loaded byte-exact from disk;
  BOM and line-ending detection (detection only, never conversion); `ByteRange` newtype. No UI, no
  platform deps.
- `crates/markdown` (`nagira-markdown`): wraps `rune-markdown` (pinned git rev, GFM options: tables,
  strikethrough, tasklists). Turns the `(Event, Range<usize>)` stream into a nested block tree keyed by
  `ByteRange`: headings, paragraphs, quotes, lists (nested), fenced code, thematic breaks, tables.
  Inlines: text, emphasis, strong, strikethrough, code, link, image. Stack machine over the events;
  depth capped by the parser, deeper containers stay literal text.
- `crates/render` (`nagira-render`): framework-free display model. Items are rows of styled spans
  (role + text) for headings, paragraphs, code blocks and rules, or structured tables (header and body
  cells with per-column alignment and styled spans); role carries the visual meaning and theme colors
  stay in `nagira-ui`. Bounded caches come with the editor (M3/M4), none here.
- `crates/ui` (`nagira-ui`): the only crate that touches Rune. Maps the render model to `El` rows:
  headings at scaled sizes, code blocks in monospace bordered cards and inline code in matching
  bordered chips, quotes indented, tables as aligned grids, images as alt-text placeholders. UI text
  uses the requested CSS font stack (`-apple-system`, `BlinkMacSystemFont`, `Segoe WPC`, `Segoe UI`,
  `system-ui`, `Ubuntu`, `Droid Sans`, `sans-serif`); code stays monospace. Dark text is softened to
  `#BBBEBF`, and all text uses a 1.45× line height (Rune's 1.25× default plus 0.20 extra spacing).
  Light and dark themes follow the system setting. Ctrl + wheel zoom scales all text in 5% steps
  (50%–300%), keeping the viewport center anchored so the text being read stays put. Files open from
  the command line, a drop (first file wins) or the panel's open button (Rune's OS file dialog,
  `native-file-dialog` feature). Each opened file joins a left file panel: pressing a row shows it,
  its X button closes it, and a chevron button toggles the panel. Shown files start at their top and
  name the window. The shown file reloads when it changes on disk: a watcher thread (`notify`, which
  uses the OS change notifications) reads and parses it once it has been quiet for 150 ms, and the
  app shows it on its next poll. `nagira-ui` owns the one loading path (`load_items`), the watcher
  and the title format (`window_title`).
- `apps/desktop`: wiring only — read argv path, load, parse, render, run.

## 2. Tests (this step)

- core: load keeps bytes exact (CRLF, BOM, no trailing newline); detection reports, never converts.
- markdown: offsets of every block kind against a fixture; nested list-in-quote-in-list keeps nesting;
  CRLF and BOM input parse to the same tree as LF.
- render: block tree → display items mapping (rows and tables); spans keep their byte ranges.
- ui/desktop: headless `Runtime` test renders a fixture and asserts rows, Ctrl + wheel zoom steps,
  clamping, that plain wheel still scrolls, and that Ctrl + wheel keeps the viewport center anchored;
  headless drop tests (`Runtime::drop_files`) open a
  fixture, replace the document, keep it on a failed load, keep the zoom and start the new document
  at its top; headless tests drive the file panel (list, show, close, neighbour, toggle) and the open
  button's dialog (`Runtime::resolve_file_dialog`); headless `--snap` PNG of a real file is the visual
  evidence.

## 3. After this step (M2 continues, not in this goal)

- Document pickers on mobile (the desktop file dialog is in place).
- Virtualized scrolling of 20k+ line documents; parse off the UI thread.
- Round-trip corpus and stress document in `tests/fixtures/`; CI for all five targets.
