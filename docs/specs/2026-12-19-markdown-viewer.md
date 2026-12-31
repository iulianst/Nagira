# Spec: basic Markdown viewer (open and render a file)

Date: 2026-12-19. Status: **done** (2026-12-20). This is the first test version from the project
overview: one window, the Markdown source on disk is the only source of truth. Source Edit was added
after it (see Editing below).

## Result

All acceptance items met on Windows: `cargo run -p nagira-desktop -- tests/fixtures/markdown/sample.md`
opens and renders the fixture (verified by headless `--snap` PNG and a DPI-aware screen capture of the
real window); 58 tests pass across the five crates; `cargo fmt` and `cargo clippy --all-targets
-- -D warnings` are clean. Content sits in a centered page column capped at 800 points, with light or
dark theme following the system setting. Ctrl + mouse wheel zooms all text (headings, body, code and
tables) in small 5% steps, clamped to 50%–300%, keeping the 1.45× line-height ratio; plain wheel still
scrolls, and Ctrl+wheel keeps the viewport center anchored (the text in the middle of the screen stays
in the middle of the screen, as in a browser zoom) rather than drifting, while Ctrl+Alt/Option+wheel
stays an ordinary scroll. Notched wheels step once per notch and pixel-precise scrolling accumulates to
whole notches (verified in headless Runtime tests and by real-window capture on Windows). UI text
(headings, body, tables) uses the font stack `-apple-system, BlinkMacSystemFont, 'Segoe WPC',
'Segoe UI', system-ui, 'Ubuntu', 'Droid Sans', sans-serif`, while code stays monospace. Dark-theme text
is softened to `#BBBEBF` to match the reference app, and all text uses a 1.45× line height (Rune's
1.25× default plus 0.20 extra spacing). Code blocks render
in bordered cards whose text wraps inside the box; inline code renders as monospace chips with the
code-card fill, border, padding and rounded corners, in prose rows and table cells alike. Single
source newlines inside text blocks flow as spaces so paragraphs and list items wrap to the window
width; explicit hard breaks stay line breaks. Tables render as a shared-column grid within the page,
with bold header cells, per-column alignment from the GFM delimiter row (`:---`, `:---:`, `---:`)
and grid lines; cell text wraps inside its column and each cell carries its own styled spans keyed
into the cell's text. A table whose longest words need more room than the page has scrolls sideways.

Findings worth keeping, now pinned by tests in `crates/markdown`:

- Block `range`s are the parser's own source spans: a heading range covers its whole source line
  (ATX marker included), a fenced code block's range covers the fences. Nothing is re-derived.
- Code-block content arrives as `Event::Text` lines while the code leaf is open; the block's `text`
  is their concatenation, not a slice of the block range.
- The spaces between inline elements are `Text` inlines of their own; inline structure tests must
  filter them out.
- Line endings arrive as `Event::SoftBreak` (rendered as a space so prose reflows) or
  `Event::HardBreak` (kept as `\n` for explicit line breaks).
- Table headers are not wrapped in `TableRow` by `rune-markdown`: header cells sit directly under
  `TableHead`, so the header is flushed on `End(TableHead)`.

## What it does

- Opens Markdown files: a path from the command line, a file dropped onto the window, or the open
  button in the file panel, which shows the OS file dialog (Rune's `native-file-dialog` feature). Each
  opened file joins a file list in a left panel; opening an already listed file shows it instead of
  listing it twice. A drop or dialog answer shows the new file, starting at its top, and names it in
  the title. A failed load keeps the current document, list and title. There is no extension filter:
  like the command-line path, any file is opened as Markdown text.
- Left file panel, toggled by a chevron button that stays visible. Its toolbar has the open button
  (plus icon). Each row shows the file name in a small font, on one line; a name too long for the row
  fades out at its end. Pressing a row shows that file. A right press on a row opens its menu, whose
  Close item removes the file from the list. Closing the shown file shows a neighbour;
  closing the last file empties the document and resets the title to the app name. The panel is
  shown by default.
- The shown file reloads when it changes on disk, for example when an editor saves it. The new
  content replaces the document after the file has been quiet for 150 ms, and keeps the scroll
  position and zoom. A file that can't be read keeps the current document. Only the shown file is
  watched; a file in the list is read again when it is shown. The file is written only by Save (see
  Editing below).
- Renders, from parse events keyed by source byte range: headings H1–H6, paragraphs, emphasis, strong,
  strikethrough, inline code, links, bullet and ordered lists (nested), task lists (a box, ticked when done), block quotes, fenced code
  blocks, thematic breaks, GFM pipe tables and [images](2026-12-24-images.md).
- Quotes look alike in Read and Edit mode: gray text, and at the end of the indent of each quote a bar, without a gap
  along everything in it. Links, code blocks, diagrams and images keep their colors. The bar is only drawn: it is no text,
  and is never selected, copied or read out.
- Light and dark themes following the system setting.
- Ctrl + mouse wheel zooms text in 5% steps between 50% and 300%, keeping the viewport center anchored
  so the text you are reading stays put; plain wheel scrolls as usual.
- Text selection and copy: drag across headings, paragraphs, list items, code blocks and table cells.
  Ctrl+A (Cmd+A on macOS) selects the whole document and Ctrl+C (Cmd+C) copies the selection: one line per
  block, and a tab between table cells. The right-click menu offers Copy and Select All. Copy takes the
  rendered text, not the Markdown source, and the file is never written.
- Toolbar across the top, with a settings gear at its right. The settings dialog sets the theme (Light,
  Auto or Dark) and the accent (System, or one of Rune's named accents: Blue, Purple, Pink, Orange, Green,
  Graphite). Choices apply at once and are saved to `Nagira/settings.txt` in the user's config folder
  (`%APPDATA%` on Windows, `~/Library/Application Support` on macOS, `$XDG_CONFIG_HOME` or `~/.config`
  elsewhere).
- The open files are saved to `Nagira/open-files.txt`, one line per file: the time it was opened in seconds
  since the Unix epoch, a tab, then the path. A path is made absolute, with links followed, before it
  is listed. Showing a file updates its time. They reopen at the next start, and the most recently opened
  file that still exists is shown. A file that was deleted, renamed or moved stays in the list, struck
  through, until it is found again or closed. Its state is checked at startup, when it is opened, and when
  the shown file changes on disk; a file that is not shown is not rechecked while the app runs.
- The file panel is one step darker than the window. The shown file's row has a gray fill (Rune's control
  track color, visible in both appearances), padding around its name and a small corner radius.
- Editing (Source Edit):
  - Three modes: Read, Edit and Source Edit. At the left of the document toolbar are a Read and an Edit button, each
    with an icon and its name, and the current one is marked. A small button beside Edit lists Edit and Source Edit. In
    Source Edit, the Edit button has that name and icon. From Read, it always goes to Edit.
  - The shortcuts are Ctrl+Shift+1 Read, Ctrl+Shift+2 Source Edit and Ctrl+Shift+3 Edit (Cmd on macOS, where Edit has
    none). They avoid the Ctrl shortcuts of common IDEs (Ctrl+/ comments, Ctrl+E recent files). Edit has
    [its own spec](2026-12-22-live-preview-editing.md).
  - Each file opens in the mode it was last shown in, also after it was closed, and a new file in Read. The modes are
    saved to `Nagira/file-modes.txt`: one line for each file that is not in Read, with the mode, a tab and the path.
    The 500 files changed last are kept.
  - Source Edit shows the file's Markdown text in a monospace editor. Typing, paste, selection and undo
    (Ctrl+Z) work as in a text field. Enter and paste use the document's own line ending (CRLF or LF), so
    a file never gets mixed endings. Tab types a tab, and Shift+Tab moves the focus. Dragged and
    dropped text keeps its line endings, and text dropped from another app takes the document's. The editor opens at
    the top, and a reload keeps the caret. Leaving Source Edit rebuilds the rendered view from the edited text.
  - Ctrl+S (Cmd+S on macOS) saves the shown file. The write keeps the BOM and line endings, goes through
    a new temporary file that is flushed to disk and renamed over the original, and keeps the file's
    permissions, owner and attributes. A file a new one cannot stand in for (other hard links, or an owner or
    attribute that cannot be passed on) is rewritten in place, with the temporary file kept until that
    succeeds. A line feed an edit added in place of the file's line ending takes that ending on save; the file's own
    breaks stay. A swap that fails is reported as a failed save, and nothing is overwritten. A symbolic link stays
    a link and its target is written. A read-only file is not replaced. Saving is only
    ever done by Ctrl+S; the viewer never saves on its own.
  - The toolbar shows "Unsaved changes" while the text differs from the last saved text.
  - Leaving the shown file (showing or opening another file, closing it, or quitting) while there are
    unsaved edits asks Save, Discard or Cancel. Showing the file that is already shown keeps its edits.
  - A file changed on disk while it is shown: a clean document takes the new text at once; a document with
    unsaved edits asks Overwrite, Reload from disk or Cancel. Saving over a file that changed on disk asks
    the same question first. Overwrite writes only over the version of the file that the question was about: if
    the file has changed again by then, Nagira asks again and says so. With a program that writes all the time it
    asks each time; Reload from disk and Cancel are the ways out.
  - A shown file that another program replaced by something that is no text is reported, and the page counts as
    unsaved, also without edits: only the page still has the text. Saving asks the question above, and leaving asks
    Save, Discard or Cancel. It ends when the file has the text again. A program can be in the middle of
    writing, so the report waits until a second look, a moment later, finds the same. If that finds a text, a page
    without edits takes it.
  - A shown file that cannot be read after a change, such as one that is locked, is looked at again a few times in
    about 10 seconds. The page takes what is found then. If the file still cannot be read, a message tells of it. The
    page does not count as unsaved for that.
  - A discard keeps the edits until the next file has loaded. A quit, open or close that was waiting when
    the file changed on disk goes ahead after Overwrite or Reload from disk.
  - A file that cannot be opened, saved or reloaded, and settings or a file list that cannot be read or
    saved, are reported in a dialog. A file of Nagira's own that could not be read is not written over.
- Virtualized scrolling of large documents is the next step of M2, not part of this goal.

## Constraints

- **Round-trip fidelity** ([round-trip-fidelity.md](../round-trip-fidelity.md)): the file changes only
  when it is saved. Loading reads raw bytes; saving writes the editor text, which keeps the original BOM
  and line endings, and nothing is normalized. The parsed model is keyed by source byte ranges so every
  rendered element can point back at the bytes it came from.
- **Byte ranges are the shared language**: block and span boundaries are source byte ranges, never
  line numbers or re-derived strings.
- **The UI thread only applies results**: once the window is open, files are read, parsed on load and
  written on worker threads, for each file one job at a time, so what the app learns about a file comes
  in the order in which it was read and written. A save goes before a read that has not started. At
  startup the settings, the file list and the first document are still read before the window opens.
  Parsing the edited text when leaving Source Edit stays on the UI thread for now.
  - The latest file asked for wins. Text typed while another file is read is not dropped: the app asks
    again. Quitting waits for the writes under way, for at most five seconds for the app's own files.
- HTML, block or inline, and front matter are not rendered: they show as source. Unsupported input
  is never corrupted on disk.

## Acceptance

1. `cargo run -p nagira-desktop -- <file.md>` opens the file and renders the elements above in one
   window; verified by a headless `--snap` PNG and a screen capture on Windows.
2. Opening and saving an untouched file gives the same bytes, and an edit changes only the bytes it has
   to. Covered by headless tests (save, Enter and paste in CRLF files, undo) and checked in the real
   window on Windows.
3. Tests: byte-exact load; parser offsets for nested structures, CRLF and BOM; the block tree keeps
   nesting instead of flattening; the render model maps blocks to styled spans keyed by byte range.
4. `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all clean.
