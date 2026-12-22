# Spike 2 follow-up: a field per block

Date: 2026-12-21. Verdict: **go, with the window**. One editable field per top-level block, inside one scroll
viewport, where only the blocks near the viewport are mounted, is the editing model for M3. At 20,026 lines
it shows its first frame in 29 ms (the single field of spike 2 took 2.7 s) and scrolls at 0.4 to 0.5 ms a
frame. Mounting every block's field is not viable: 250 to 320 ms a scroll frame. Seven gaps must close in M3
before the editor relies on this; they are listed below.

Prototype: `spikes/block-fields` (crate `block-fields-spike`). It reuses the overlay, `State` and `add_widgets`
from `spikes/live-preview`.

## Design

- **The document is its blocks.** `Doc` splits the source at each top-level block start. The segments cover the
  whole source, so joining their texts gives the source back (tested for 1k, 3k and 20k lines). Each block owns
  a `TextEdit` and its overlay, the spike 2 model. Nothing else holds a copy of the text.
- **The view is a window.** The scroll viewport keyed `doc` holds a spacer for the blocks above the window, one
  field for each block in the window, and a spacer for the blocks below. The window is the blocks that overlap
  the viewport, plus one viewport of overscan on each side.
- **Heights are estimated** (lines times 24 pt) until layout reports real ones. See gap 1.
- **Scrolling** updates the window. The view is rebuilt only when the window changes; otherwise the update is
  `live_only`, as in the Read mode.
- **Edits** go to the block's own field: `on_edit_opt` refreshes that block's overlay and returns its model.
- **Find** searches the joined text, so a match can span two blocks.
- **Keys:** each field is keyed `block-<index>`. `auto_grow` is not used per block, because it adds a scroll
  viewport keyed `scroll` to each field, and the keys would collide.

## Measurements

Headless (`block-fields-spike --measure`), release build, dev PC (Windows 11). Frames are the runtime's layout
and paint work per frame, without GPU presentation. Documents are the spike 2 sample repeated to 20,026 lines
(5,798 top-level blocks). 60 steady frames of 60 pt, and 30 fling frames of 5,000 pt, which is seven
viewports a frame and so a stress case rather than a real fling.

| Layout | Fields mounted | First frame | Idle frame | Steady scroll p50 / p95 | Fling p50 / p95 |
|---|---|---|---|---|---|
| Single field (spike 2) | 1 | 2,687 ms | n/a | n/a (no scroll viewport) | n/a |
| Field per block, all mounted | 5,798 | 54 ms with a bare input; 100 ms with overlays (earlier run) | 0.3 ms (overlays, earlier run) | 263 / 308 ms (bare); 318 / 370 ms (overlays, earlier run) | 306 / 372 ms (overlays, earlier run) |
| Plain text per block, all mounted | 5,798 | 28 ms | not measured | 1.9 / 2.0 ms | not measured |
| **Field per block, windowed** | 26 to 27 | **29 ms** | **0.0 ms** | **0.38 / 0.43 ms** | **0.46 / 0.50 ms** |

Smaller documents, windowed fields: 1,000 lines, first frame 14 ms, steady scroll 0.31 ms a frame; 3,000 lines,
16 ms and 0.32 ms. The single field at those sizes: 16 ms and 65 ms, so the single field grows faster than the
document.

What the numbers show:

- Rune culls plain text properly (1.9 ms a frame with every block mounted). It does not cull `text_input`s:
  every mounted input costs about 45 to 55 µs a frame, on or off screen. That is why the window is needed. The cost
  is in the input, not in the overlay: a bare input with no overlay, no handlers and no label is as slow.
  Logged upstream in [known-issues.md](../known-issues.md).
- The window works: with the steady scroll it mounts blocks 36 to 62 at a position that holds block 45, and
  the field at the scroll position exists. The check runs after every scroll.
- A fling moves the window one frame late. After 5,000 pt jumps, the window holds the previous position until
  the next frame. One extra frame makes the window hold the right block (verified). See gap 2.
- Round trip: the joined block texts equal the source for 1k, 3k and 20k lines.
- Typing: a headless test clicks into block 1, types `X`, and checks that only block 1 changed in the joined
  text (`typing_in_a_mounted_block_changes_only_that_block`).
- Idle: a frame with nothing changing costs 0.0 ms in the windowed layout.

Tests: 7 in `spikes/block-fields` (block partition, empty document, an edit in one block, find across a block
boundary, find with several matches, the window following the scroll, and typing in a mounted block).

## Visual check

`block-fields-spike --snap` on the sample fixture shows the same styles as spike 2: marks, nested and numbered
lists, the quote bar, the code fill and the heading sizes. It also shows gap 3: blank lines between blocks
appear as empty rows.

## Gaps to close in M3

1. **Real heights.** At 20k lines the layout's real height is 1.44 times the estimate, on average, for the
   mounted blocks (1.72 in the 1k sample). The spacers are therefore wrong by about 40%, and the content moves
   when a block mounts. `rt.elements()` reports each element's drawn rectangle (`rect`), so the view can keep a
   height per block from layout and use the estimate only for blocks never mounted.
2. **Window lag on a fling.** A jump of more than one overscan leaves a spacer on screen for a frame. The
   fix is to mount one more viewport in the direction of the scroll, or to mount ahead from the scroll velocity.
   A steady scroll is not affected.
3. **Blank lines are rows.** Each block keeps the blank lines after it, so they draw as empty rows inside the
   preceding field. The fix is to keep blank lines out of the fields, as spacer rows, without losing their bytes
   (the text must still round-trip). This is the hidden-line height gap from spike 2, and it needs a design.
4. **Undo is per block.** Each `TextEdit` has its own history (`TextEdit.history`), so a single undo reverts
   only the field that has the caret. A document undo needs its own log of edits (block, byte range, old text,
   new text), and it has to survive a block being re-split.
5. **A drag does not select across fields** (tried 2026-12-22, headless). With the column as a
   `selection_group`, a drag from the first field into the second selects only in the first field, and the group
   has no selected text. The same drag over two selectable plain texts selects both (`alpha\nbravo`). So the
   editor has to handle a selection that spans blocks itself, or keep unedited blocks as something Rune can
   select across. M3 has to choose.
   **Handling it in Nagira is feasible** (tried 2026-12-22, headless, throwaway code on the pinned commit):
   - `Tx::text_at_in` gives the block and source byte offset at a window point, also over concealed syntax.
   - A click can make a block editable and put the caret there; the next key types at that place.
   - A container's `on_pointer_move_local` still reports moves during a drag that began in an editable field, so
     the drag can be followed into other blocks. A container `on_drag` does not get that drag, and it stops the
     group selection.
   - Fields with `read_only(true).selectable(true)` join a `selection_group`: a drag across them returns the
     Markdown source, with a byte range per block, while the syntax stays hidden and the height stays the same.
   - Not tried: painting a selection Nagira holds itself, typing, deleting, pasting and input methods over it,
     Shift and the arrow keys, scrolling during a drag, touch, and the frame cost of read-only fields.
6. **Structure changes do not re-split.** Typing a blank line between two paragraphs leaves them in one block
   until the document is split again. The overlay is still right, because it is parsed per block, but keys,
   the window and find highlights assume the split. Re-split the touched block on each edit.
7. **Find highlights** need the block start offsets (a running sum) to map a document range back to its block.
   `find` returns document ranges; the mapping is not built.

## What this does not prove

- GPU presentation, device timings and the mid-range phone. The headless numbers exclude presentation, and no
  device was measured. The stress rule (20k lines on every platform) applies at M3.
- Behaviour on Android and iOS. Nothing here is platform-specific, but the input and selection behaviour is
  untested on touch.

## Decision

Use one field per top-level block in a windowed scroll viewport as the M3 editing model, with gates 1 to 7 as the
work that comes with it. Source Edit stays a single field until M3 replaces it, and the single field's 2.7 s
first frame at 20k lines is logged in [known-issues.md](../known-issues.md).
