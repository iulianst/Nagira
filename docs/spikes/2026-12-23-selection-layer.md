# Spike: a layer that takes the mouse

Date: 2026-12-23. Verdict: **go**. A see-through layer over the page can carry a selection across blocks, as
[stage 4](../plans/2026-12-23-selection.md) needs. A composition over a selection works with the Japanese input method
of Windows 11.

Prototype: `spikes/edit-trial`, `src/layer.rs`, with its tests in `tests/layer.rs`. All of this but the check by hand is
headless, on the pinned Rune commit.

## Why a layer

Rune tells the page about pointer moves only inside the window, and gives a drag that begins in a field to that field.
A drag then ends at the edge of the window, or when its first block is no longer drawn. A layer with `on_drag` hears
the whole drag.

## What works

- A click puts the caret and the keyboard in its block. `preserve_focus_on_press` keeps the field's focus until then.
- Clicks are counted, in blocks without the caret too.
- A drag goes on below the window, scrolls the page, and keeps its start when that block is no longer drawn, also when
  it began in the block with the caret. After the release, moves change nothing.
- A drag upwards selects too.
- A task box takes its click, and the pointer has the shape of a hand over it. The elements under the layer are found
  with `Tx::element_at_in`, and say what they are with `El::data`. That will find tables and rules too.
- A right-click finds its block. The wheel scrolls the page (`wheel_passes_below`).
- A composition replaces what was dragged over. A click during a composition writes its text once.

## Found on the way

- What is asked for in the answer to a question (`text_at_in` in `element_at_in`) comes a frame later. The first moves of
  a drag are lost then. Both must be asked for in the handler itself.
- A word and a block are not selected by the layer: Rune gives the count of the clicks, and Nagira has to do the rest.

## By hand on Windows

With `edit-trial-spike.exe <file.md>` and Microsoft's Japanese input method, on 2026-12-23:

- Composing over a selection made with the mouse: `First block日本語 the end.`, once.
- Composing over one with the caret at its end (Ctrl+5): `F日本語`, once.
- A composition that code ends by taking the focus and giving it back (Ctrl+4), as a save does: `にほんご`, once.

Typing on after that last one was not seen in the log. It is in the check at the end of the stage.
