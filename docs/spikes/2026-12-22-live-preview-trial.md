# Live-preview editing: the stage 0 trial

Date: 2026-12-22. Verdict: **go, with one check open**. Wrapped paragraphs and read-only fields work as
[the spec](../specs/2026-12-22-live-preview-editing.md) needs, and so do compositions in headless tests. The
check with a real input method on Windows is not done yet.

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
the caret. Each layout ran four times over two processes; the table has the slowest run.

| Other blocks | First frame | Idle p95 | Steady scroll p50 / p95 / max | Typed character p95 / max |
|---|---|---|---|---|
| Read-only | 37.3 ms | 0.001 ms | 0.55 / 0.61 / 0.81 ms | 0.44 / 0.54 ms |
| Writable | 44.9 ms (37.1 ms when not first in the process) | 0.001 ms | 0.55 / 0.61 / 0.83 ms | 0.46 / 0.56 ms |
| Budget | 500 ms | 1 ms | p95 8 ms | p95 16 ms |

Read-only fields cost what writable ones do. 28 fields were mounted: the window, and the block with the caret,
which was out of view. Splitting the document takes about 30 ms of the first frame.

## C. Input methods: works headless

- **The page can change.** A composition goes on while blocks are added, changed and removed around it, while its
  own block is changed from code, and while its field is scrolled out of view but stays mounted. The next key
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

`cargo run -p edit-trial-spike -- <file.md>` opens a window with the steps at the top; the terminal shows the text.
To check with a Japanese input method: typing, each of Ctrl+1 to Ctrl+4 with a composition open when the check
runs, and Ctrl+5 followed by a composition. Text must be neither lost nor doubled. Ctrl+3 is expected to double
it or not to, and shows whether the reset matters on Windows.

## What this does not prove

- Other platforms' input methods: macOS, Linux, Android and iOS.
- Real heights, splitting blocks again after an edit, Enter and Backspace between blocks, undo, and painting a
  held selection. They belong to stages 1 to 4.
- The copy is made by parsing the whole block at each edit. A very long paragraph was not timed.
