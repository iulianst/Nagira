# Plan: selection across blocks (stage 4)

Date: 2026-12-23. Spec: [live-preview editing](../specs/2026-12-22-live-preview-editing.md), "Selection".
Status: **built** (2026-12-24). Open: the check by hand with an input method.

**Goal:** in Edit mode, select from anywhere to anywhere on the page, and copy, delete, replace, indent and compose
over it. Menus work on Linux.

**How:** inside one block the selection stays the field's own. Beyond it, `Page` holds two offsets in the document and
paints every block it covers with `text_highlights`. A layer over the page takes the mouse. `nagira-markdown` gets one
function that replaces a range over several pieces.

## Rules for every task

- Test first: write the tests, see them fail, then write the code.
- Each task ends with a reviewed diff, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings` and `cargo nextest run --workspace` clean, also with the feature `edit-mode`, and one commit. Work
  on the branch `selection`.
- Tests of edits use LF, CRLF, lone CR, mixed endings and a BOM. Files stay under about 500 lines.

## Checked before planning

Headless, on the pinned Rune commit, unless it says read.

- **Pointer moves do not carry a drag.** Outside the window nobody hears them, nor the release. `on_drag` on the page
  gets nothing for a drag that starts in a field. A layer over the page with `on_drag` hears all of it, with click
  counts, also once the first block is out of view.
- **Cutting out only the selected bytes breaks code.** The closing fence that is left opens a new block over what
  follows. Joining step by step with the functions of stage 2 goes wrong too, because the text in between reads
  differently.
- **An edit during a composition ends it on the page.** `Page::activate` makes a new `TextEdit`, and Rune does not reset
  the input method.
- **A press that Nagira takes resets Rune's click count.**
- **`text_at_in` never finds a table or a rule,** only the text nearest to it.
- **`on_input_copy` is not called** when the field has nothing selected. The keys do reach `on_input_key`.
- **`text_highlights` works** on read-only fields with hidden text. It differs a little from Rune's own selection.
- **`rune-kit`** with only its `menu` feature adds three crates, all from Rune.
- **Speed at 20k lines:** moving the caret to another block and drawing takes under 2 ms, copying all 9 ms.

## Decisions

1. **Edit mode stays behind the feature `edit-mode`** until the end of stage 5.
2. **A held selection opens no empty row,** and the block with the caret changes only when the button is released, so
   nothing moves under the pointer. A selection that starts in a row that is not written closes the row.
3. **Joining:** the ends join when both hold running text: a paragraph, heading, item or quote. The first block keeps
   its type. If all of its text was selected, the last one keeps its own. Otherwise what is left of each stays as it was,
   fences included, and the caret goes to the end of the first.
4. **Bytes that may change outside the selection:** marks that close or open again, an underline, a blank line, a quote
   mark, an indent. Blocks after the last one touched keep their type, level and text.
5. **Copy** gives Markdown that reads the same when pasted. A block selected whole comes with its marker. The quotes and
   indent around the first block are taken off every line, and code that is cut gets its fences.
6. **Tab** moves each selected item once. A nested item goes with the one around it.
7. **The language of code** goes with all of its block. When only some of the code is selected, or the selection ends on
   that line, it stays, and is not marked as selected.
8. **A composition over a selection** is one step with the deletion. When it is cancelled, the deletion is a step alone.

## Task 1: the trial

Throwaway code in `spikes/edit-trial`: the layer over the page. It passes when a click places the caret, a task box and
its pointer shape work, a right-click reaches its block, the field keeps the focus and the input method, and a drag goes
on outside the window with its first block out of view. By hand on Windows: composing over a selection. If one fails,
the design comes back for a decision. The result goes in `docs/spikes/`.

## Task 2: the held selection, painted

`crates/ui/src/page/selected.rs`: `Selected {anchor, caret}`, `Page::selected`, `select`, `clear_selected`, and the part
of it in a piece. Every edit, undo, reload and caret move says what becomes of it.

Tests: each kind of piece at the start, middle and end; whole tables, images, rules and empty items; the page does not
move; a reload keeps or clears it.

## Task 3: the mouse

The layer: press, drag, repeat while outside, release; Shift; two and three clicks. Task boxes and right-clicks go
through it.

Tests: both directions; over a table, a rule and the space below; outside the window; the first block out of view.

## Task 4: the keyboard

Shift with the arrows, Home, End, the word keys and Page Up and Down; Select All; what a plain key does to a selection.

Tests: across each kind of block; no key changes the document; the caret stays in view, but Select All does not scroll.

## Task 5: copy

`nagira_markdown::edit::source_between(text, split, range)`, and the keys for copy and cut.

Tests: each kind of block cut at its start, middle and end; pasted, it reads as what was selected; blocks out of view.

## Task 6: replacing a selection

`nagira_markdown::edit::delete_between(text, ending, split, range)`. Delete, cut, typing, paste, Enter and Shift+Enter
use it. The new text then goes in at the caret by the rules there already are, in the same step of the history. The
blank line that Delete adds in `1. a`, `2. b`, `3. c` goes.

Tests: every pair of block types, each end at the start, middle and end: the text seen is the old text without the
selection, later blocks are the same, and other bytes change only as decision 4 says. Everything selected and deleted
leaves an empty document, with the last line break of the file if it had one.

## Task 7: undo, modes and Tab

`Held` gets the selection. A step made in Source Edit shows its selection in Edit mode, and a change of mode keeps it.
Tab and Shift+Tab over several items.

Tests: undo and redo of each edit of task 6; a parent and its child selected together; items mixed with other blocks.

A build for the person to try comes here.

## Task 8: input methods

The deletion makes a new `TextEdit`, which gets the text composed so far again. The input method goes on without
knowing. The history gets the deletion with the composed text, however long the composition takes.

Tests: the first letter shows; from both ends; a save, a mode change, undo and a cancel during it; one step.

## Task 9: the right-click menu

Cut, Copy, Paste, Select All, Undo and Redo on every block, in the four catalogs.

Tests: over a selection and beside it; on a table; greyed items; Paste reads the clipboard.

## Task 10: menus on Linux

`rune-kit` in `docs/stack-decision.md` with its measured size, then `App::on_popup_menu` for all menus. Tested on
Windows with `in_window_popup_menus`, and in a window under WSL.

## Task 11: the whole

- Random edits with selections in `selection_tests.rs`, with a byte check of their own.
- Measure at 20k lines: Select All, a frame of a drag, copy and delete all. A frame of a drag fits in 16 ms.
- By hand on Windows with an input method: at the start of a block, in an empty row, over a selection, and a save
  during a composition.
- Update `docs/performance.md`, the roadmap, the spec and the known issues. Review the whole branch.

## Not included

Formatting commands and the link form (stage 5), dragging selected text to move it, touch selection, editing tables,
and the speed work of stage 6.
