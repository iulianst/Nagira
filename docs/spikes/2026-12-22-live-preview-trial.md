# Live-preview editing: the stage 0 trial

Date: 2026-12-22. Verdict: **go, with one check open**. Wrapped paragraphs and read-only fields work as
[the spec](../specs/2026-12-22-live-preview-editing.md) needs, and so do compositions in headless tests. The
check with a real input method on Windows moved to stage 4 of the spec.

Prototype: `spikes/edit-trial` (crate `edit-trial-spike`), throwaway code. It reuses the overlay from
`spikes/live-preview`. The plan is [here](../plans/2026-12-22-live-preview-trial.md).

## A. Wrapped paragraphs: works

The field holds a copy of the block in which a line break inside a paragraph is a space. The copy has the
length of the source, so an offset means the same in both.

- **Drawing.** A paragraph, a quote and a list item over three lines each draw pixel for pixel like the same text
  written on one line, also with bold across a break and with CRLF.
- **Caret.** The arrow keys stop once at each character. A click on each character puts the caret there.
- **Typing.** A character typed at every place the caret stops goes there, and no other byte changes. Tried
  with LF, CRLF, lone CR, text outside ASCII, an indent and quotes.

What it takes, now in the spec:

- **A break is one unit** with its `\r` and the quote markers or indent after it. Without that, Delete before a
  CRLF removes only the hidden `\r`, so nothing changes on screen.
- **The caret tells where an edit was.** Comparing the texts cannot tell a typed space from the one shown for a
  line break beside it.
- **Markdown at the start of a hidden line counts.** `- ` typed after the space of a break starts a list, in
  what looks like the middle of a paragraph. This follows from keeping the document's line breaks.
- **Arrow keys must be kept from the field at its end.** At the end of a quote or code block, Right and Down make
  Rune add a line to the text, so moving the caret would change the file. The trial stops those keys
  (`on_input_key`), and a test covers all the keys that move the caret.

## B. Read-only fields: they draw the same

- Every field of two documents has the same place and size read-only as writable, and the page has the same
  pixels. When a click makes a block writable, only the caret is added.
- The first version of the trial showed the symbols at the caret, which moved the text after them. They are now
  always hidden, as the spec has it since.
- **`selectable` is not usable.** Rune draws a read-only field with `selectable(true)` as plain text: a table or
  image in it is gone, its height differs, and a click does not focus it.

Timings, headless, release build, on the dev PC (Windows 11), `tests/fixtures/stress/stress-20k.md` (20,476
lines, 5,588 blocks), 900 x 700 points at scale 2. They leave out presentation on the GPU. One block has
the caret. Each layout ran twice; the table has the slower run.

| Other blocks | First frame | Idle p95 | Steady scroll p50 / p95 / max | Typed character p95 / max |
|---|---|---|---|---|
| Read-only | 37.1 ms | 0.003 ms | 0.52 / 0.61 / 0.83 ms | 0.52 / 0.75 ms |
| Writable | 44.8 ms (37.4 ms when not first in the process) | 0.003 ms | 0.53 / 0.62 / 1.05 ms | 0.54 / 0.73 ms |
| Budget | 500 ms | 1 ms | p95 8 ms | p95 16 ms |

Read-only fields cost what writable ones do. 20 fields were mounted. Splitting the document takes about
30 ms of the first frame.

## C. Input methods: works headless

- **The page can change.** A composition goes on while blocks are added, changed and removed around it, while its
  own block is changed from code, and while its field is scrolled out of view. The next key
  brings the field back into view.
- **It is written once** by the input method, by a click in another block, and by code.
- **Committing from code needs the focus to move.** `TextEdit::finish_composition` writes the text, but Rune does
  not reset the platform's input method, although its documentation says so. A late commit from the input method
  then doubles the text; a test shows it. `Tx::blur` writes the text and resets the input method. Giving the
  focus back must wait for the field's `on_focus_change`: in the same handler as the blur, the two cancel out. The
  text is there within the same frame, and the caret stays.
- **Over a selection across blocks** it works from both ends. The first text of the composition deletes the
  selection and the composition goes on in what is left.

### Open: the check by hand

Moved to stage 4 on 2026-12-22: it needs someone who types with an input method.

`cargo run -p edit-trial-spike -- <file.md>` opens a window with the steps at the top; the terminal shows the text.
To check with a Japanese input method: typing, each of Ctrl+1 to Ctrl+4 with a composition open when the check
runs, and Ctrl+5 followed by a composition. Text must be neither lost nor doubled. Ctrl+3 is expected to double
it or not to, and shows whether the reset matters on Windows.

## Found by using it

- **Blank space at the bottom while scrolling.** The first version mounted blocks by estimated heights, as the
  [block-fields spike](2026-12-21-block-fields.md) did. A wrapped paragraph takes fewer lines on a wide page than
  in its source, so too few blocks were mounted: up to 111 points at the bottom were blank. With Rune's
  `virtual_rows`, which measures the blocks, nothing is blank at 40, 300 and 900 points a frame, and the timings
  above are with it. A field out of view keeps its focus, typing and composition.
- **Editing across blocks** is not in the trial. Tab moved the focus to the next block, where it should only
  change the indent; the spec had no rule for it and has one now. It also says more exactly what Backspace does
  in a list and how the arrow keys go from block to block.

## What this does not prove

- Other platforms' input methods: macOS, Linux, Android and iOS.
- Splitting blocks again after an edit, Enter and Backspace between blocks, undo, and painting a
  held selection. They belong to stages 1 to 4.
- The copy is made by parsing the whole block at each edit. A very long paragraph was not timed.
