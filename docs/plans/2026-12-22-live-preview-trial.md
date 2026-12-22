# Plan: stage 0 trial for live-preview editing

Date: 2026-12-22. Results: [the trial](../spikes/2026-12-22-live-preview-trial.md).

**Goal:** answer the open questions in [the spec](../specs/2026-12-22-live-preview-editing.md) before any
product code. Throwaway code; nothing in `crates/` or `apps/` changes.

## Setup
1. Add a crate `spikes/edit-trial` to the workspace. It reuses the overlay from `spikes/live-preview`; the older
   spikes stay as they are.
2. Give it headless tests, a `--measure` mode, and a small window for the checks by hand.

## Trial A: wrapped paragraphs
3. Show a paragraph with spaces in place of its line breaks, parsed from the original text. Cover LF, CRLF
   (hidden `\r`), lone CR, hard breaks, and `> ` or indents on the wrapped lines.
4. **Passes if** it draws as one flowing paragraph, and every click, caret move and typed character maps to the
   right byte in the original.

## Trial B: read-only fields
5. Render the same blocks read-only and writable, with hidden symbols, and compare size, position and pixels.
6. Time 20k lines, windowed, with one writable field and the rest read-only: first frame, idle, steady scroll.
7. **Passes if** nothing shifts when a block becomes writable, and the budgets hold: 500 ms, 1 ms, and 8 ms at
   p95.

## Trial C: input methods
8. Drive a composition headless with `Runtime::ime`. Rune keeps composed text outside the field's text until it
   is committed, which suits the design.
9. While composing: change the blocks around the field, scroll it out of view while it stays mounted, and
   rebuild the view.
10. Commit from code with `finish_composition`, as a save or mode change would. The text must arrive exactly
    once.
11. Start a composition over a selection across two blocks: delete it, focus the field that is left, then
    compose. The spec leaves this to stage 4, but it is cheap to try here.
12. **By hand:** type Japanese with the Windows input method in the trial window, since headless tests do not
    use the real one.
13. **Passes if** no text is lost or doubled, and the composition survives steps 9 and 11.

## Finish
14. Write the results in `docs/spikes/`, with numbers and a verdict per trial, and update the spec where they
    change it.
15. Run fmt, clippy and tests, review the diff, and commit locally. No push.

**If a trial fails,** the design comes back for a decision and stage 1 does not start. Likely fallbacks: A, show
wrapped lines as separate lines; B, draw the other blocks as plain text; C, hold back block changes for longer.

**Order:** A, B, C. A and B can change the design most. Step 12 needs a person at the keyboard.

**Not included:** Enter and Backspace rules, undo, painting the selection, menus, and the stage 1 fix for known
issue 21.
