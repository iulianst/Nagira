# Plan: diagrams in Edit mode

Date: 2026-12-25. Spec: [diagrams in Edit mode](../specs/2026-12-25-diagram-editing.md). Status: **the
first version, S1 to S18, is built**.

**Goal:** Edit mode shows diagrams as Read mode does, and a flowchart is changed on its picture: click a box and type,
pull an arrow, delete. This plan has stages 1 to 4 of the spec. What is built next, and in which order, is in
[the first version](#the-first-version-in-small-tasks).

**How:** `nagira-markdown` gets a reader for flowcharts that keeps the byte range of all that it finds. Each action
becomes a few changed bytes of the code. They are made on a copy, read again and compared with the chart that is wanted,
and only then written into the document, with the quote marks and indents of the block. The thread for diagrams also
says where each box and arrow is, from the same layout as the picture. On the page the caret can be on a diagram
(`Where::On`) or on a part of it (`Where::Part`). A part has a real Rune text field over it, clear until one types.

## The first version, in small tasks

Written on 2026-12-31, after formulas, links and the scenario tests came in from `main`. It replaces the order of stages
2 to 4. The first version changes the texts of a flowchart, adds boxes, and deletes boxes and arrows. Tasks 1 to 28
below stay as the detailed descriptions, and each small task says which of them it takes from. Where they differ, what is
written here counts.

**Built:** 1, 7 to 11, 11b and 19 to 21: all that reads a flowchart, changes its code and finds its parts in the
picture. F2, F3, F9 and F10 are in `main`. With them came most of tasks 2, 4 and 5, for `math` blocks: one piece, the
caret on the block (`Where::On`), its frame, held keys, deleting, copying, selections over blocks and commands. A
diagram joins them where they ask `is_math` today.

**Each task** is one commit with its gate, and leaves an app that could be released, but for S4, which needs S5.

**"Scenario"** is its folder in `tests/fixtures/scenarios/`. The file has to differ at the end, so one that only selects
or walks ends with an edit: `box-selected` leaves the diagram and types below it, and `diagram-broken` and
`chart-with-odd-line` type in Source Edit, on the line where the click led. A step clicks the middle of the element
with its key. So the diagram with the caret, and only that one, has an empty element for each part: `chart-{id}-box-{n}`
over the box, and `chart-{id}-arrow-{n}` around the middle of the line by its length, since the middle of its rectangle
can be beside the line. `n` is the number in the chart, from 0. A scenario goes onto the diagram with Down first. The
buttons, the notes and the plus have keys too. What does not move, stays fast or goes through the clipboard is tested
in `nagira-ui`, since a scenario cannot show it.

| | Task | From | Scenario | What one can try after it |
|---|---|---|---|---|
| S1 | Show a diagram as its picture in Edit mode | 2, 3, 4, 5 | `diagram-drawn`, `diagram-deleted` | Walk over a diagram with the arrow keys, type below it, delete it, copy it, quote it. No code shows |
| S2 | Say why a diagram cannot be drawn, and open it in Source Edit | 3, 5 | `diagram-broken` | A click on the button under the reason leads to the line. The right-click menu has it for each diagram |
| S3 | Select a box or an arrow with a click | 12 | `box-selected` | Click boxes and arrows, leave with Escape or a click beside. No byte changes |
| S4 | Delete the selected box or arrow | 24, with `act` of 15 and the last picture of 13 | `box-deleted` | Click a box, press Delete, undo it. The first real change of a chart |
| S5 | Say what cannot be changed, and why | 12b | `chart-with-odd-line` | A note under a chart that can only be changed in Source Edit, for a line that is not shown, and for a refused edit |
| S6 | Type a new text for a box | 14, 15 | `box-text`, `box-text-crlf` | Click a box and type. A second click or Enter opens its text, Enter or Escape closes it |
| S7 | Type the text of an arrow | 14, 15 | `arrow-text` | Click an arrow and type, also one without a text and one of a list such as `A & B --> C` |
| S8 | Go through a flowchart with the keys | 12 | `flowchart-keys` | Enter on the diagram, then Tab and the arrow keys from box to box |
| S9 | Edit within an open text | 14, 17 | `box-lines` | Shift+Enter, selecting with the mouse, copy, cut and paste |
| S10 | Come back to the box after Undo and after a change on disk | 17 | `box-undone` | Undo while one types leaves the text open, with the caret where it was |
| S11 | Hold the box in its place while one types | 16 | `box-long-text` | The box one types in does not jump |
| S12 | Draw the open diagram with a thread of its own | 13 | `large-flowchart` | Typing in a chart of 150 boxes stays fast |
| S13 | Add a box behind the selected one | 23 | `box-added` | Ctrl+Enter on a box, then type its text |
| S14 | Add a box alone, and begin an empty flowchart | 23, 26 | `flowchart-begun` | Ctrl+Enter on the diagram. A click on the plus of an empty one |
| S15 | Add and delete with the right-click menu | 5, 25 | None: a scenario cannot open a menu of the system. Tests in `nagira-ui` | Right-click a box: Add box, Delete element, Cut, Copy, Paste |
| S16 | Add a box with a plus on the selected one | 22, without pulling | `box-plus` | Click the plus on the selected box |
| S17 | Name the parts for screen readers | 17 | None: tests of the tree | Narrator reads "Box Ready?, 2 of 4" |
| S18 | Press random keys, look, measure and document | 6, 18, 27, 28 | Those before | The first version is done |
| S19 | Connect two boxes by pulling the plus | 22 | `boxes-connected` | Pull the plus of a box onto another one. It comes after the first version |

**What can be released early:** after S2, diagrams are pictures in Edit mode, and are changed in Source Edit. After S5
boxes and arrows can be deleted, after S12 all texts can be changed, and S13 to S18 complete the first version.

**What each task has to watch:**

- **S1** adds `Piece::is_drawn`: a `math` block or a closed diagram. Each place that asks `is_math` is looked at: those
  about the picture ask `is_drawn`, those about TeX stay. `with_longer_fences` and `FormulaSpot::new` are two that stay.
  That is a commit of its own before S1, in which `is_drawn` is still `is_math` and nothing changes. The limit of
  `PIECE_BYTES` holds for `math` only. `is_diagram` reads the info string as `is_math_source` does, character
  references too, so that both modes name the same blocks. Until the picture is there the row is an empty room, and a
  diagram that cannot be drawn shows its reason in the frame, without its code. S2 adds the button to it. Drawings of
  codes that are no more in the document are let go as task 3 says: from S4 on each edit makes a new code. The random
  tests of the page and of documents have diagrams among their blocks already, so they hold from here on. The specs and
  the roadmap no longer say that Edit mode shows diagrams as code (task 6).
- **S3** reads the chart only for a click and for an edit, not for each row. That takes less than a millisecond, so no
  `OpenChart` keeps it: nothing can be out of step with the document then. A click on a chart that cannot be edited puts
  the caret on the diagram, as in S1. **What a selected part does not take yet does nothing,** by the keys and by
  the menu, until its task comes: typing, composing and Enter (S6, S7), Backspace and Delete (S4), Tab and the arrow
  keys (S8), copy, cut and paste (S9), and what an assistive tool or a correction sets. The commands of the page are
  greyed, as task 12 says, for their shortcuts too. None of it may act on the diagram as from the frame. Else Ctrl+X on
  a box would delete the whole block, a letter would begin a paragraph below, and Quote would go around the diagram. So
  `edited` and `pressed` give `None` for a part, and `own_drawn` does not name it. Escape, Ctrl+A, Undo, Save and the
  modes work.
- **S4** makes `act` the only way from the page into a chart. A held key takes one part. A refused edit changes nothing,
  and S5 says why, so S4 is not released without S5. The last picture stays until the new one is there, as
  `math/cache.rs` does it for an open formula. That is a first, small `OpenDrawing` (task 13) with the worker of today:
  the last picture, its code, and why the newest code has none. A chart without boxes shows its reason at once and not
  the last picture, which has a box that is no more (task 26). If the picture failed, only Undo and leaving work.
  `OpenDrawing` is a commit of its own before S4: Undo and a change on disk give a new code already. S4 also needs
  `nearest` without a side (task 12). `allows` (task 15) comes with S6: `change` itself keeps to the limits of the engine,
  and a delete makes no diagram larger than the engine takes. After Undo or Redo of a delete the part is selected that
  `Held` has as its place. Its number still holds, since the code is the same again.
  Deleting is the first thing that can lose text, so S4 has its random test on the page: clicks on parts, Backspace and
  Delete with repeats, and Undo, in the documents of the test for S1.
- **Before the first release with S4,** the random edits run once over 100,000 charts, as task 21 says. This was never
  done on this branch. Mermaid 12.2.0 hangs on nested subgraphs, so these are compared with the versions before it.
- **S5** uses the panel of the formula editor (`page/float.rs`) with its place and its notes. `page/bar.rs`, the place
  of the strip and its table of tests (task 12b) come with the bar (task 25) only. A refused delete has a text of its
  own: "This can only be deleted in Source Edit." for `Unwritable`, and the one of task 22 for `Counted`. "This text
  cannot be written in a flowchart." comes with S6.
- **S6** has the field with `Origin::Own`. Composed text waits, also on a box that is only selected: that belongs to S6,
  since else wrong bytes are written. It adds the blanks that wait at the ends of a text. Until S10, Undo selects the
  part with its text closed, and after a change on disk the caret is on the diagram.
- **S6, S7, S9 and S13** first let what is typed on a selected part replace its text. The owner changed that on
  2027-01-01, after trying S14: text is replaced only where it is drawn as marked. So a letter, composed text and a paste
  go to the end of the text, and only a new box, until it is left or changed, has all of its text marked and replaced.
  `PartText::New` says that it is such a box. The tasks below say what counts now.
- **S6 and S7** each write every key at once. A box without a text of its own, one in quotes, in an item and with CRLF
  are in the scenarios. The random test gets the letters and signs of task 18 with S6, and what each later task adds
  with that task.
- **S11** and the late picture: what [task 7](#task-7-try-the-picture-that-comes-late) found holds. The swap of
  picture, places and scroll in one frame, which task 13 describes, is a part of it.
- **S12** adds the thread of its own and the pause of a very large drawing. `is_settled` in `settled.rs` has to wait for
  both, else a scenario looks at the page too early.
- **S13:** until the picture has the new box, its field is where the plus would be. So `runs` and `handle` of task 22
  come with S13. S16 only draws the plus there and takes the click. The new box is selected and its text is not open, as
  the owner decided on 2027-01-01: typing replaces "New", which is drawn as marked, the arrow keys go to other boxes,
  Ctrl+Enter makes the next box, and Backspace deletes the new one.
- **S14:** "Empty flowchart" replaces the reason that S1 gives such a chart. The box that it makes is selected as one of
  S13 is.
- **S15:** "Delete element" is the one name for a box and an arrow, as the owner decided on 2027-01-01. The steps of Undo
  stay "Delete box" and "Delete arrow". An arrow has no Add box, since the bar has none for it. A diagram that takes no
  box has no Add box either. For a selected part that is not seen both are greyed.
- **S16:** the plus is there only for a box whose drawing is the one of now, and not while its text is open. All but a
  plain press takes it for its box, so a double-click or a right-click there is one on the box.
  The press adds the box at once, as the other buttons of the page work. S19 has to wait for the release.
- **S17:** the code of a flowchart is not told any more, in neither state of it. Other types still give theirs, since
  nothing else says what they show. The plus of an empty one is "Add box", as the menu has it. The name of a box has its
  text, so it changes with each letter that is typed: to be heard with Narrator.
- **S18:** the random test has the plus, the menu, both themes and the keys of a Mac. The edits ran over 100,000 charts
  again, and Mermaid 11 read 10,000 of the results: none has an error that was not there before. Shapes, kinds and the
  direction are tested in `nagira-markdown` only, since nothing on the page changes them yet. Open are the tries by hand
  of [task 28](#task-28-look-measure-and-document): Japanese input, a dead key, Narrator, a trackpad, macOS and Linux.

**Where it goes, and which tests come along.** Files of the page are in `crates/ui/src/page/`. The interfaces are those
of the tasks named above.

| | Files, new ones in bold | Tests of the detailed tasks |
|---|---|---|
| S1 | In `crates/markdown/src`: `pieces.rs`, `pieces/splitter.rs`, `edit/delete_between.rs`, `edit/block.rs`, `edit/block/wrap.rs`. `crates/render/src/lib.rs`. In `crates/ui/src`: `diagrams.rs`, `view/diagrams.rs`, `lib.rs`, `files.rs`, `undo/buttons.rs`. `on_block.rs`, `page.rs`, `replaced.rs`. `crates/core/src/history.rs`, `crates/i18n` | All of 2 and 4. Those of 3 and 5, but for the button and the menu |
| S2 | `on_block.rs`, `mouse.rs`, `menu.rs`, `lib.rs` (`show_source_at`) | `the_reason_has_a_button`, `the_menu_of_a_diagram` |
| S3 | **`diagram.rs`**, **`diagram/find.rs`**, **`diagram/draw.rs`**, and each match on `Where` | Those of 12 without Tab, arrow keys and the nearest box. New: `what_a_part_does_not_take_yet`, one row for each key, for composing, for the menu, for each command and for a text set by a tool |
| S4 | **`diagram/actions.rs`** (`act`, `delete_part`), **`diagram/random_tests.rs`**, **`diagrams/open.rs`**, `diagrams/engine.rs` (`allows`), `diagram/find.rs` (`nearest`), `keys.rs`, `held.rs`, `undo/buttons.rs`. `crates/core/src/history.rs`, `crates/i18n` | Those of 24, but for `delete_in_an_open_text` (S6) and the box held in its place (S11). `a_failure_leaves_the_last_picture` of 13. `delete_all_and_begin_again` up to the empty chart |
| S5 | `diagram.rs` (`Note`), `diagram/draw.rs`, `float.rs`, `menu.rs`, `diagrams/engine.rs`, `diagrams/picture.rs` (`unknown`), `crates/i18n` | `notes`, `a_press_on_the_note` |
| S6, S7 | **`diagram/typing.rs`**, `diagram/draw.rs` (`field_place`), `input.rs`, `composed.rs` | Those of 14 and 15: S6 for boxes, S7 for arrows. `delete_in_an_open_text` with S6 |
| S8 | **`diagram/keys.rs`**, `diagram/find.rs` | `the_nearest_box`, `tab_goes_through_all_parts`, `a_part_out_of_view_is_scrolled_to` |
| S9 | `diagram/typing.rs`, `mouse.rs`, `replaced.rs`, `menu.rs` | `a_drag_in_an_open_text`, `copy_cut_and_paste_on_a_part`, `a_paste_of_megabytes` |
| S10 | `held.rs`, `undo.rs`, `files.rs` | `undo_and_redo_in_a_diagram`, `a_change_on_disk` |
| S11 | **`diagram/hold.rs`**, `changes.rs`, `diagrams/open.rs` | All of 16. The box held in its place, of 24 |
| S12 | `worker.rs`, `diagrams/open.rs`, `settled.rs` | What is left of 13 |
| S13, S14 | `diagram/actions.rs`, `diagram/find.rs`, `diagrams/engine.rs`, `flowchart/edit.rs` (`first_box`) | Those of 23 without connecting. All of 26 |
| S15, S16 | `menu.rs`. `diagram/draw.rs`, `mouse.rs` | `the_menu_of_a_part`. `the_handle_covers_a_quarter_at_most` |
| S17 | **`diagram/names.rs`** | `what_a_screen_reader_gets` |
| S18 | `diagram/random_tests.rs`, `measure/diagrams.rs`, `docs/` | What is left of 6, 18, 27 and 28 |
| S19 | **`diagram/connect.rs`** | Those of 22 |

**Later:** pulling an arrow (22), which is S19, connecting with the keys (23), the bar with shape, kind and
direction (25), Insert flowchart (stage 5 of the spec). The code for shape, kind and direction is there and waits.

### Decided on 2026-12-31

1. The first version does not connect two boxes that are there already. S19 comes after it.
2. Before there is a bar, one adds and deletes with the mouse through the right-click menu (S15) and a plain plus on the
   selected box (S16).

## Rules for every task

- Test first. Each task ends with its diff read through, one commit, and these clean: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace` and
  `cargo clippy -p nagira-ui --all-targets -- -D warnings`.
- Work on the branch `diagrams-edit`. Each small task ends in an app that works, and can be merged and released
  then, but for S4 without S5.
- An edit is one `Replacement`, as small as it can be. Nothing else writes to the document. The tests compare whole
  texts, byte for byte.
- Files stay under about 500 lines and functions under about 50. `edit.rs`, `page.rs`, `page/draw.rs`, `page/keys.rs`
  and `page/mouse.rs` are over that already: what is new goes into files of its own, and these get calls only.
- No `unsafe`, no panic on any text, no new dependency. `nagira-markdown` knows nothing of the engine.
- Signatures here leave out the derives: `Debug` for all, `Clone`, `Copy` and `PartialEq` where they fit.
- What only a later task calls has `#[cfg_attr(not(test), expect(dead_code, reason = "…"))]` until then. Nothing of it
  is left at the end of stage 4.
- All texts for the user are in the four catalogs, and `Message::ALL` is counted again.
- A bug that is not of the task goes to [known issues](../known-issues.md), with the next free number.

**Values from the spec,** each a named constant next to the code that owns it:

| What | Value |
|---|---|
| Code of a diagram, a line of it | 32 KB, 1,000 bytes |
| Items; with more than 100 dotted arrows; depth | 400; 100; 8 |
| Room around the drawing in Edit mode | 8 points on the screen |
| A line is hit within | 6 points on the screen |
| The handle covers of its box at most | a quarter |
| Bar: from the edges | 8 points |
| Empty flowchart | 48 points high |
| A drawing counts as very large with more than | 500 lines of text; it then waits for a pause of 0.3 s |
| Key with its frame, and a move while pulling | under 16 ms with 150 boxes and in 20,000 lines |
| Picture for 50 boxes | by the second frame |

**At the end of the first version:** the measures of [task 28](#task-28-look-measure-and-document) that it touches, the
status of this plan and the spec, and a commit `docs: …` for them.

## What is shared with formulas

**All of it is in `main` since 2026-12-30, and here since 2026-12-31.** Of the table below, what the column "Diagrams" adds
is still to do. The rest of this section tells how it was planned.

Four tasks of the plan for formulas (`2026-12-25-formula-editing.md`) are needed here too. They are built on the branch
`math-edit` and are not planned again. F2, F3, F9 and F10 are its tasks 2, 3, 9 and 10.

| Task there | What it gives | Needed here before |
|---|---|---|
| F2, two faults in the rules for code | `edit/code_line.rs`: `Spot::write_code` writes lines of code and gives each what it lacks, `Spot::line_of_code` reads one. It is stage 1 of the spec but for `edit/fenced.rs` | Task 1 |
| F3, a `math` block is one piece | `is_math(info)`, `edit/fences.rs`, `is_bare` with the text of the block | Task 2 |
| F9, the caret on a `math` block | `Where::On(usize)`, `page/on_block.rs`, and each match on `Where` looked at | Task 4 |
| F10, the panel | `page/float.rs`: `place(area, row, size, caret)`, `el(s, inner)`, and a mouse layer that does not reach through | Task 12b |

- **How they come over:** each commit by itself, with `git cherry-pick`. The whole branch would bring half of the
  formulas along. F2 meets other changes only in `docs/known-issues.md`.
- **Until formulas are merged, a `math` block stays code here.** So one function says which blocks are drawn, and on
  this branch it names diagrams only ([decision 1](#decisions)). F3 and F9 ask `is_math` and test with `math` blocks. A
  second commit after each puts `is_drawn` in its place and `mermaid` into those tests. Else a `math` block would show
  as code and be deleted as a picture. Whoever joins the branches takes the tests of both.
- If F9 and F10 are not there when they are needed, tasks 7 to 11b and 19 to 21 go first. If both take long, F9 is built
  here, which needs only F3, and the formulas take it over.

**Where both plans change the same function in different ways.** Whoever is second joins them like this:

| Place | Formulas | Diagrams | Joined |
|---|---|---|---|
| `Splitter::push_lines` | One piece up to `PIECE_BYTES` | One piece, however long | The limit is asked for `math` only |
| `is_bare`, `is_gone`, `with_whole_blocks` in `edit/delete_between.rs`, and `delete_between/own.rs` | A `math` block of one piece | A closed diagram | Both ask `Piece::is_drawn` |
| `is_code` in `edit/block/wrap.rs` | Not in that plan: a `math` block is code for the commands | No for a diagram | No for each `is_drawn` |
| `place_of`, `Page::update`, `take_key`, `selectable_el`, `Under` | A formula in the text, a `math` block | A diagram, its parts, buttons in the page | The cases of both |
| `Page::has_field`, `field_piece`, `piece`, `backspace_below`, `table_above` | A `math` block opens on Enter, and an empty one is an empty code block | A diagram has no field of its own, only its parts have | `is_drawn` first, then the kind |
| Backspace and Delete held down | Not in that plan, though the spec here asks it for `math` too | Task 4 | Task 4 does it for each `Where::On` |
| `Where`, `Held`, `find_state` | `Formula`, `NewFormula` | `Part` | Both new cases. All commands are greyed in both |
| `Active::origin` | Task 11 there opens a field with `Own` | [Task 11b](#task-11b-what-the-bytes-of-a-field-are) | One commit, taken by both |
| `float::place` | Below what is edited, else above | Above, else below, else at the upper edge | Two functions for the place, one `el` |
| `page_el`, the version of the rows | Revision of the formulas | `diagrams.revision` | Both |
| `worker::Settings` | `left_behind` (task 13 there) | `left_behind` and `Worker::hold` | The same field, in place of `MAX_ENGINES`. Diagrams add `hold` |
| `Command::Text` and others greyed, a click beside closes | Task 11 there | Task 5, task 12 | `State::can_apply` is no for both |
| `StepKind`, `name_of`, `Message::ALL`, `WIDE` in the toolbar | New ones, wider | New ones, `WIDE` as it is | Count again |

## Checked before planning

The spec lists what its two trials showed. The reader and the edits of the first were run again for this plan, on 90
cases. The tables of tasks 9, 15 and 19 to 21 have what came out, but for the rows that have to be better (below). What
these tables have after an edit was then drawn with Mermaid 11.12.2 and 11.17.2: each row shows the wanted text, shape
and arrows. Only a `linkStyle` with the number of no arrow is an error there, before the edit as after it. The way to
write a `\` was run in the engine and in Mermaid 10.9.8, 11.12.2, 11.17.2, 12.4.1 and 13.0.0, before each letter, digit
and sign.

**Taken over from the trial:** the lexer for boxes, marks and links; the ways to write a text; how a list is cut into
statements; the count of `linkStyle`; the walk through the engine's tree; the generator for charts and the 43 usual
ones.

**What has to be better than in the trial** is in tasks 8, 9 and 19 to 21, each with a test: limits, open lines, four
readings at most, texts with `\`, `.` or `=`, `A[One]&B`, both the header and the `direction` line, arrows to subgraphs,
new statements behind a `;`, and `linkStyle` beside a line that is not understood. Names are found by a map.

**By reading,** in Rune at the pinned commit:

- `Drawing` has the element tree and `to_svg_bare()`, both from one layout. `prepare_drawing(..).labels()` gives the key
  and text of each label. Hidden are only the fields of the tree.
- Labels wrap at 200 points into even lines, and code at 320 (`rune-mermaid`, `canvas/builder.rs`). The function is
  private there. `rune::text::measure` is public, and all that it needs.
- `Tx::key_repeat`, `announce`, `read_layout`, `wake_at` and, for tests, `Runtime::repeat_key` are there.

## Decisions

1. **`Piece::is_drawn(text)` is the one answer** to "is this block a picture in Edit mode". The split, the rules for
   deletion, the commands and the page ask it.
2. **The place of a part is in `page/held.rs`,** as each other place of the caret is. The core gets only the names of
   the steps.
3. **A part is a number in the chart,** `ChartPart::Box(2)`. After an edit, the edit says the new number. After Undo the
   text is the old one, so the old number is right. Only a change on disk looks for the name.
4. **The code of a block is read as Read mode reads it.**
5. **The bar and all notes about the selected diagram are one strip,** placed by `page/bar.rs`. It lies over the page,
   so nothing moves when a note comes or goes. Only "1 line is not shown." is in the page, under the diagram, at all
   times.
6. **A second worker for the selected diagram,** kept until the app ends. It has one thread at most, one left behind
   included, and that of the others three, as today. So after a slow code the next one waits until that thread ends.
7. **The picture is drawn at once and held back,** not drawn later: only the drawing tells that it has more than 500
   lines of text.
8. **The handle is a circle 16 points wide** that takes presses in its square, half of it outside the box. On a small
   box it is at most `sqrt(w * h / 2)` wide, so its inner half is at most a quarter of the box.
9. **An arrow that is selected** has its line in the accent color, 2 points thicker, and a frame around its text.
10. **After Connect in the bar, a click beside all boxes** ends connecting and makes nothing. Only an arrow that is
    pulled makes a new box there.
11. **Keys that the spec does not name, with a part selected:** Home, End, Page Up, Page Down, Ctrl+Home and Ctrl+End do
    what they do from the frame. Shift with an arrow key selects from the diagram on, over blocks. A part that is out of
    view when it is selected is scrolled into view.
12. **A chart without any name** counts as one with capital letters only, so its first box is `A`.

## Order and size

**This was the order before the [small tasks](#the-first-version-in-small-tasks), which take its place.** The sizes are
those of the whole stages.

| Stage | Tasks | Lines with tests |
|---|---|---|
| 1. Rules | 1, with F2 | 400 |
| 2. Drawn in Edit mode | 2 to 6 | 1,300 |
| 3. Texts of a flowchart | 7 to 18, with 11b and 12b | 3,500 |
| 4. Boxes and arrows | 19 to 27 | 2,700 |
| Look, measures, documents | 28 | |

**Task 7 is done first of all:** it needs nothing of the others and holds the largest unknown. Beside stage 2 can be
built: 8, 9, 19, 20 and 21, which are in the Markdown crate and use only task 1, and 10 and 11, which need 8. The tasks
on the page follow each other, but for 11b, which can be built at any time before 12.

# Stage 1: rules

## Task 1: changes in the code of a block

**Needs:** F2. **Files:** new `crates/markdown/src/edit/fenced.rs`, `edit/fenced/tests.rs`,
`tests/code_line_random/fenced.rs`, and `tests/fixtures/markdown/flowcharts.md` with the 43 usual charts of the trial,
which were written for it; `edit.rs`, `edit/code_line.rs`, `indent.rs`, `pieces.rs`, `pieces/splitter.rs`.

```rust
/// Bytes of the code of a block, and what comes in their place.
pub struct CodeChange { pub range: ByteRange, pub text: String }

/// The code of a closed fenced block that is one piece. Front matter is none.
pub struct Fenced<'a> { /* the spot, the code, and where each line of it is */ }
impl<'a> Fenced<'a> {
    #[must_use]
    pub fn new(at: Spot<'a>) -> Option<Self>;
    /// As Read mode has it: without quote marks and indents, `\n` for each line break, none after the last line.
    pub fn code(&self) -> &str;
    /// Where byte `at` of the code is in the document.
    pub fn place(&self, at: u32) -> u32;
    /// The byte of the code at `caret`, or the nearest one.
    pub fn at(&self, caret: u32) -> u32;
    /// `changes`, in order and apart from each other, as one edit. The caret goes to byte `caret` of the new code.
    /// `None` if a line would not read as it should, or would close the block.
    pub fn write(&self, changes: &[CodeChange], caret: u32) -> Option<Edited>;
}
```

- `write_code` of F2 writes each change and gives each written line what it lacks. New lines get the line ending of the
  document, and the quote marks and indents of the first line of the block. For new code in a block without a line, they
  get those of the fence.
- **What a change has the same at its ends as the code** is not written. So a line break that is in the old and in the
  new text stays as it is.
- **Whole lines** that go take their own prefixes and their own line breaks along: such a change starts at the start of
  its line in the document. The code has no break after its last line. So a change that takes lines with the break
  before them is one of whole lines too, and the line above keeps its own break.
- A change that joins two lines ends behind the prefix of the second.
- Changes that touch, or that write on the same line, are made as one.
- The one replacement goes from the first change to the last, with what is between them as it is in the document.
- `write` reads the lines of the block again with the walk of F2 (`line_of_code`), and does not split the document
  again. The rule for a closing fence is that of the splitter (`is_closing_fence`). The random test does split it.
- In a document that starts with `---` or `+++` as front matter does, but has no end of it, a line of code with the same
  marks would be that end. It is refused.
- A tab that is partly indent has columns that are no byte. If other text comes before it on its line, or a change
  starts or ends within these columns, those that stay become spaces.
- A CR and a LF that meet would be one line break. What keeps them apart is added by `Replacement::apart`, as in each
  edit. `write` counts with it.

**Tests:** `a_change_keeps_the_block_around_it`:

| Document | Change in the code | After |
|---|---|---|
| ``> ```mermaid⏎> graph TD⏎> A --> B⏎> ```⏎`` | `⏎B --> C` behind `A --> B` | `> B --> C⏎` before the closing fence |
| ``- ```mermaid⏎  graph TD⏎  A --> B⏎  ```⏎``, CRLF | The same | `  B --> C⏎` with CRLF |
| ``>```mermaid⏎>graph TD⏎>   A --> B⏎>```⏎`` | `⏎  B --> C` | `>   B --> C⏎`: the first space is of the quote |
| ``> ```mermaid⏎>graph TD⏎> A⏎> B⏎> ```⏎`` | `A⏎` goes | `>graph TD⏎> B⏎`, each with its own prefix |
| ``> ```mermaid⏎> graph TD⏎> A⏎> ```⏎``, CRLF after `TD` and LF after `A` | `⏎A` goes | `> graph TD⏎`, still with CRLF |
| ``> ```mermaid⏎> graph TD⏎> A⏎>B⏎> ```⏎`` | The break between `A` and `B` becomes ` --> ` | `> A --> B⏎` |
| `~~~mermaid⏎graph TD⏎A --> B⏎~~~`, no break at the end | `LR` for `TD`, and `C` for `B` | `~~~mermaid⏎graph LR⏎A --> C⏎~~~` |
| `` ```mermaid⏎```⏎ `` | `flowchart TD⏎    A[New]` | `` ```mermaid⏎flowchart TD⏎    A[New]⏎```⏎ `` |
| `` ```mermaid⏎A⏎```⏎ `` | `` ``` `` for `A` | `None` |

`a_line_that_closes_the_block_is_not_written`: longer fences, one with an indent, and one that a joined line makes.
`a_line_that_ends_front_matter_is_not_written`. `one_replacement_for_two_changes`: in the first document, `LR` and `C`
give one replacement that starts at `TD` and ends behind `B`. `what_is_between_two_changes_stays`, also on one line and
beside whole lines. `the_code_of_the_fixtures_is_that_of_read_mode`, and the same for the 43 charts and random documents:
`code` is the text of the block in `parse`, but for its line breaks and the blanks in blank lines
([known issue 77](../known-issues.md)). `a_place_goes_there_and_back`, for each byte.

Random test `changes_stay_in_the_block`, in `tests/code_line_random/fenced.rs`, which has the documents of F2: blocks
in quotes, items, both, with `~~~`, CR, CRLF, mixed endings, tabs, a fence with an indent, without a final break; one to
four random changes. The document still has the same pieces, the block has the wanted code, no byte outside the
replacement differs, and between two changes neither. Only a line that could close the block or front matter is
refused.

**Commit:** `feat(markdown): change the code of a fenced block in place`

# Stage 2: drawn in Edit mode

## Task 2: a diagram is one piece

**Needs:** F3. **Files:** `crates/markdown/src/pieces.rs`, `pieces/splitter.rs`, `edit/delete_between.rs`,
`edit/delete_between/own.rs`, `edit/rows.rs`, `edit/block.rs`, `edit/block/wrap.rs`, `lib.rs`;
`crates/render/src/lib.rs`; tests.

```rust
// pieces.rs
/// Whether code with this info string is a diagram. Read mode and Edit mode ask the same.
#[must_use]
pub fn is_diagram(info: &str) -> bool;
impl Piece {
    /// Whether Edit mode shows the block as a picture: a closed diagram.
    #[must_use]
    pub fn is_drawn(&self, text: &str) -> bool;
}
```

- `is_diagram` is what `code_role` asks today, and calls then: the first word is `mermaid`, in any case.
- The splitter pushes a closed diagram as one piece with `Place::Only`, however long it is. An open one is cut as today.
- In the rules for deletion `is_drawn` is asked where `is_bare` is, so the block counts as `***` does.
- `backspace_on_row`: from an empty row the caret goes back into code, and so onto a diagram. `delete_on_row` stays.
- **`wrap::is_code` is no for a drawn block.** Else Code block makes text of two selected diagrams, or of one beside
  code, and `block_type` tells the toolbar "Code".
- `set_block` and `block_state`: Quote and the two lists take a diagram along. Paragraph, headings and Task list do not
  change it (`can_apply` is no if there is nothing else). Code block with only a diagram is no too. Over several blocks
  it takes the source of the diagram in, with longer fences around it, as it does with code today.

**Tests:** `a_diagram_is_one_piece`: 100 lines, 20 KB and 40 KB give one piece each; without its closing fence more than
one; the same with `rs` as today. `again.rs`: an edit in, above and below a long diagram splits as from the start, also
when `mermaid` is typed into the info string and taken out, and when the closing fence goes. `a_diagram_goes_whole`: at
each place where the tests for tables delete one, it leaves the same text, in quotes, items, CRLF and at the end of the
document:

| Document | Deleted | After, `¦` is the caret |
|---|---|---|
| ``a⏎⏎```mermaid⏎A⏎```⏎⏎b⏎`` | The block | `a⏎⏎¦⏎⏎b⏎` |
| ``> ```mermaid⏎> A⏎> ```⏎`` | The block | `> ¦⏎` |
| ``- ```mermaid⏎  A⏎  ```⏎`` | The block | `- ¦⏎` |
| ``a⏎⏎```mermaid⏎A⏎```⏎⏎b⏎`` | From within `a` to within `b` | No byte of the diagram |

`commands_and_a_diagram`: one row for each block command, alone, between two paragraphs, beside code and beside another
diagram: no fence of a diagram ever goes alone. The tests of `nagira-render` pass as they are.

**Commit:** `feat(markdown): keep a diagram whole when it is edited`

## Task 3: diagrams drawn on the page

**Files:** `crates/ui/src/diagrams.rs`, `view/diagrams.rs`, `page/draw.rs`, `page/mouse.rs`, `page.rs`, `files.rs`,
`lib.rs`; new `page/diagram/draw.rs`, `page/diagram.rs` with its tests; the catalogs.

```rust
// diagrams.rs
/// Lets go of all that is kept for code that is not among `codes`.
pub(crate) fn keep<'a>(&mut self, codes: impl Iterator<Item = &'a str>);
// view/diagrams.rs, shared by both modes
/// Which layout and colors the page wants.
pub(crate) fn look_of(t: &tok::Theme, page_width: f32) -> Look;
pub(crate) fn reason(failure: &Failure, localizer: &Localizer) -> String;
/// The scale of a drawing `width` points wide, at the zoom `scale`, with `room` points for it.
pub(crate) fn drawn_scale(width: f32, scale: f32, room: f32) -> f32;
// page/diagram/draw.rs
/// The row of a drawn block that has no caret.
pub(super) fn diagram_row(drawn: &Drawn<'_>) -> El;
// page/mouse.rs
pub(super) enum Under { /* … */ /** A button of the row, which shows this line of the code in Source Edit. */ Source(BlockId, u32) }
```

- `Shown::Picture` is the picture with 8 points of room on each side, inside the indent of the block. So
  `drawn_scale` gets 16 points less than in Read mode, and only a drawing that needs them is smaller. `Shown::Room` and
  `Shown::Working` are an empty room: of the size known, else 48 points high. No code shows.
- `Shown::Failed` is a frame with the reason and the button "Show in Source Edit". It goes to the line that the reason
  names, else to the first line of the code. The caret is there then:
  `State::show_source_at(&mut self, at: u32, tx: &mut Tx)` in `lib.rs`.
- **A button in a row** lies under the page's mouse layer, which takes every press. So it has `Under::Source` as its
  data, `press` runs it as it does the box of a task, and `hover` shows the hand over it. It has `on_click` too, for
  screen readers only.
- Before task 4 the caret passes a drawn block as it does a rule: `has_field` is no, and `selectable_el` counts it as
  one without text, for the tint of a selection and for `Under::Block`.
- `page_el` calls `row_built` for each row and has `diagrams.revision` in the version of the rows.
- A change of the text calls `keep` with the codes of the page once there are more than 16 entries and more than twice
  as many as the last call left, so that no key walks through a long document. On opening the page it is always called.
- **The language:** while the caret is in the language field (`Where::Language`), the block shows as code. It becomes a
  picture once the caret leaves. The other way round is the same. `Page::update` finds the place of the caret from the
  text alone (`place_of`), so it has to be told: if the caret was in the language of this block before the edit and is
  still on that line, it stays `Where::Language`. Else the last letter of `mermaid` would close the field.
- The scroll box of a wide diagram has the key `diagram-scroll-{id}` here.

**Tests:** `a_diagram_is_a_picture_in_edit_mode` at 100 and 200 %, in a quote, in an item: the same size as in Read mode
and 8 points around it, and for one wider than the page the scale for 16 points less.
`no_code_shows_before_the_picture`, for one that waits, one that is slow, one that fails. `the_reason_has_a_button`:
`graph LR⏎%%⏎((` names the line that Read mode does, and a press at its place on the screen goes to Source Edit with the
caret on that line. `mermaid_typed_into_the_language`: key by key it stays code, and is drawn after Down; `mermaidx`
stays code. `two_diagrams_with_the_same_code` have one drawing and two rows. `codes_of_the_page_are_kept`: after 1,000
edits of the page there are at most 16 entries, or twice as many as diagrams. `edit_mode_and_source_edit_show_the_code`
in `view/diagrams/tests.rs` holds what was before: it is for Source Edit only now.

**Commit:** `feat(ui): draw diagrams in edit mode`

## Task 4: the caret on a diagram

**Needs:** F9. **Files:** `crates/ui/src/page/on_block.rs`, `page/keys.rs`, `page.rs`, `page/mouse.rs`, `page/row.rs`,
`page/vertical.rs`, `page/diagram.rs`; the catalogs; tests.

```rust
// page.rs
pub(crate) struct Page { /* … */
    /// Backspace or Delete, still held down, has done what it does. Its repeats do nothing.
    is_press_spent: bool,
}
// page/mouse.rs
pub(super) enum Under { /* … */ /** The drawing of a diagram. */ Diagram(BlockId) }
```

- F9 has the place, the frame and the keys. A drawn block joins it: `Where::On(piece)` for each piece that `is_drawn`,
  also one with a reason, and one that waits. Enter does nothing before task 12.
- Tab does nothing. Down on the last block opens the empty row below, as after a table.
- **Held keys,** for each `Where::On`: at the start of `take_key`, a repeat (`tx.key_repeat()`) of Backspace or Delete
  is taken and does nothing if the caret is on a block or `is_press_spent`. A press that deletes a block sets the field.
  Each press that is no repeat clears it.
- A press of the mouse on the drawing or on its frame puts the caret on the diagram. **A drag that ends on the diagram
  where it began, and the second and third press of a double-click,** are such presses too. As on a rule today, they
  would leave the whole block selected, so that the next letter takes its place.

**Tests:** `each_key_on_a_diagram`, with ``a⏎⏎```mermaid⏎graph TD⏎A⏎```⏎⏎b⏎``: Down from `a` goes on it, Down again to
`b`, and Up the same way back. Left and Right too. `c` typed or pasted on it gives a paragraph `c` below it. Backspace
at the start of `b` and Delete at the end of `a` go onto it and change nothing. `from_an_empty_row`: with a second empty
line below, Backspace leaves the row and goes onto it, Delete takes the row away. `a_held_key_stops_on_it`: ten repeats
of Backspace from the end of `b` leave the diagram, and the caret is on it. The same with Delete from the start of `a`.
A new press then deletes the block, and ten repeats of that one delete no letter of `a`. The next press does.
`no_code_shows_at_any_caret`: through all of `flowcharts.md` and `diagrams.md` with Down, no text of the page has a
backtick fence or a `-->`. `moving_onto_it_moves_nothing`. `a_small_drag_is_a_click`: 5 points within the drawing, then
`c`: the diagram is there, with `c` below it. The same after a double-click and a third press. After Undo, a reload
and a change of mode the caret is on it.

**Commit:** `feat(ui): stop on a diagram with the caret`

## Task 5: delete, copy, select and commands

**Files:** `crates/core/src/history.rs` (`StepKind::DeleteDiagram`); `crates/ui/src/undo/buttons.rs`,
`page/selected.rs`, `page/cells.rs`, `page/vertical.rs`, `page/replaced.rs`, `page/commands.rs`,
`page/commands/table.rs`, `page/menu.rs`, `page/diagram.rs`; the catalogs; tests.

```rust
// page/diagram.rs
impl Page {
    /// The drawn block with the caret on it or on a part of it.
    pub(super) fn drawn_piece(&self) -> Option<usize>;
    /// Deletes the block with the caret, in one step.
    pub(super) fn delete_block(&mut self, doc: &mut Document);
}
```

- Deleting is `delete_selected` over the bounds of the block, as for a table, recorded as `DeleteDiagram`.
- Copy and cut on the frame take `bounds`, so the fences come along.
- **A selection over blocks has a drawn block whole or not at all,** as it has a table. `is_whole_selected` is only the
  tint of that. The ends are moved in `page/cells.rs` (`with_whole_tables` and what it calls, `select_table`,
  `back_to_table`), and the keys go over it in `page/selected.rs` (`has_line`, `next_text`, `leave_selection`,
  `is_beyond`). All of these get the drawn blocks. Else an end lies within the block, and deleting leaves the diagram
  out. From the frame, the first Shift with an arrow key selects the block, the next one goes on from there.
- `find_state`: on a diagram Quote, Bulleted and Numbered list go by task 2. All others are greyed. Insert table goes
  below it.
- The right-click menu has "Delete diagram" and "Show in Source Edit". That goes to the same line as the button in the
  row, if there is one, so the keys reach all that the mouse does. Else it goes to the first line of the code.
- Cut and Copy of the menu are greyed today when the selection is empty. On a drawn block they are not.

**Tests:** `backspace_deletes_the_block`, with Undo giving the first bytes and the caret on it. The same for one with
lines that cannot be read, one that is too large, and one of another type. `copy_takes_the_fences`, in a quote as
`selected_source` does it. `a_drag_over_a_diagram_takes_it_whole`, from above, from below, and from within it.
`shift_and_arrows_from_the_frame`, each way, over a paragraph and a second diagram and back: copy has whole blocks, and
Backspace deletes what copy took.
`which_commands_are_greyed`, one row for each command, on it and over three blocks. `quote_goes_around_it`: the caret is
on it after, and Quote again gives the first bytes. `the_menu_of_a_diagram`. The list of Undo says "Delete diagram".

**Commit:** `feat(ui): delete, copy and quote a diagram in edit mode`

## Task 6: random keys around diagrams, and the other specs

**Files:** new `crates/ui/src/page/diagram/random_tests.rs`; `crates/ui/src/measure.rs`, `measure/diagrams.rs`; docs.

- **Random keys, clicks and commands** over documents with diagrams in quotes, items, with both fences, CRLF and no
  final break, beside code, tables, rules and another diagram. After each act: no panic, the page is that of a new
  split, no code of a diagram shows, and the bytes of each diagram that was not deleted are the same. Undoing all gives
  the first bytes.
- `opening_and_leaving_changes_nothing`: each fixture file and each round-trip file is opened in Edit mode and walked
  through with Down. No byte, no step.
- **Measures:** `run_diagrams` runs in Edit mode too. A key in `stress-20k.md` with 100 diagrams added, and the frame in
  which 20,000 lines of code become `mermaid`.
- `2026-12-24-diagrams.md` and `2026-12-22-live-preview-editing.md` no longer say that diagrams are code in Edit mode.
  `architecture.md` and the roadmap follow.

**Commit:** `test(ui): press random keys around diagrams`, then the docs of the stage.

# Stage 3: texts of a flowchart

## Task 7: try the picture that comes late

Throwaway code on a branch of its own that is not merged. A chart of 4, one of 50 and one of 150 boxes in the middle of
a document, one box with a field over it at a fixed place in the tree. Each key gives a new code to the worker, and the
picture comes with `poll`. Looked at in each frame, for 60 keys, without a window and then in a real one on Windows:

| Question | Good | If not |
|---|---|---|
| Is there a frame in which field and picture are apart, or a text shows twice or not at all? | Never. The field stays on the old place until the new picture comes, and both move in one frame | The field is drawn from the state that was swapped with the picture, never from the new code |
| Does `tx.scroll_by_f64("doc", …)` from `poll` act in the frame that has the new height of the row? | The box moves less than 1 point in height in each frame | For one frame the page gets an `El::offset` of what is missing. It goes when `track_scroll` tells that the scroll has come |
| The same for `diagram-scroll-{id}` in width, and for a diagram that becomes wide enough to scroll | Less than 1 point | The same with an offset of the drawing |
| Does the picture for 50 boxes come by the second frame, in release? | Yes | Find out which part takes it. The wake of the app is the first to look at |
| Does the clear field take Japanese input, at the right place? | The window of the input method is at the box, and nothing is written before it is done | Ask the owner before going on |

**What came out** on 2026-12-26: each answer is "Good", with pictures up to 20 frames late, and a trial in a real window
on Windows was fine too. Field and picture were never more than 0.02 points apart. The code is on the branch
`late-picture`. Tasks 13 and 16 and "Risks" of the spec have what follows from it.

**Commit:** `docs(specs): say how a late picture and its field stay together`

## Task 8: read a flowchart

**Files:** new `crates/markdown/src/flowchart.rs` (the types, and `read`), `flowchart/lines.rs` (header, front matter,
lines, statements), `flowchart/statement.rs` (one statement: boxes, links, words), `flowchart/statement/marks.rs` (the
marks of a box), `flowchart/build.rs` (from statements to boxes and arrows, and the limits), `flowchart/open.rs`,
`flowchart/label.rs` (reading only), `flowchart/tests.rs` with `tests/limits.rs`, `tests/open.rs` and
`tests/ranges.rs`, `tests/common/charts.rs` (generated charts, for the UI too, which takes it by its path),
`tests/fixtures/markdown/flowcharts.md` with the 43 usual charts of the trial, which were written for it; `lib.rs`;
`benches/parse.rs`.

```rust
/// What a chart may have. The engine's own limits, given by the one who draws.
pub struct Limits { pub bytes: usize, pub line: usize, pub items: usize, pub depth: usize }

/// Why a chart cannot be edited.
pub enum Unread {
    /// The first word is not `graph` or `flowchart`.
    Other,
    /// Nothing but blank lines and comments.
    Empty,
    TooLarge,
    /// This line, counted from 1, leaves something open for the next one.
    Open(u32),
}

pub fn read(code: &str, limits: &Limits) -> Result<Chart, Unread>;

/// A box or an arrow, by its number in the chart.
pub enum ChartPart { Box(u32), Arrow(u32) }
pub enum End { Box(u32), Subgraph(u32) }
pub struct ArrowKind { pub line: Line, pub start: Head, pub end: Head }
pub enum Line { Solid, Dotted, Thick, Unseen }
pub enum Head { None, Arrow, Round, Cross }
pub enum Direction { Down, Up, Right, Left }

pub struct ChartBox { pub name: String, pub text: String, pub shape: Shape, pub subgraph: Option<u32>, /* … */ }
pub struct Arrow { pub from: End, pub to: End, pub text: Option<String>, pub kind: ArrowKind, /* … */ }
pub struct Subgraph { pub name: Option<String>, pub title: ByteRange, pub parent: Option<u32>, /* … */ }
impl Chart {
    pub fn boxes(&self) -> &[ChartBox];
    pub fn arrows(&self) -> &[Arrow];
    /// `End::Subgraph` and `ChartBox::subgraph` are numbers in it.
    pub fn subgraphs(&self) -> &[Subgraph];
    /// As the engine draws it: that of the last `direction` line outside all subgraphs and before the first arrow,
    /// else that of the header.
    pub fn direction(&self) -> Direction;
    /// The lines with something that is not understood, counted from 1.
    pub fn unknown_lines(&self) -> &[u32];
    /// The parts that Tab goes through: all boxes, then the arrows that are drawn.
    pub fn parts(&self) -> impl Iterator<Item = ChartPart> + '_;
    /// Not for start, stop and the like, nor for a box that is there for an empty subgraph.
    pub fn takes_text(&self, part: ChartPart) -> bool;
    pub fn takes_shape(&self, number: u32) -> bool;
    /// Where the text of the part is in the code, with its quotes. Without one it is the name of the box or the marks of
    /// the arrow.
    pub fn place(&self, part: ChartPart) -> ByteRange;
}
```

- `Shape` has the 14 kinds with brackets, `Loose` for an opener without its closer, and `Named` for `@{ }`. It says
  which marks it has. Which of the eight offered ones it is comes with `Offered` in
  [task 21](#task-21-shape-kind-direction-and-one-arrow-of-a-list).
- Order as in the engine: a box is where it is first named, an arrow where its link is, `A & B --> C & D` gives A–C,
  A–D, B–C, B–D. A box is in the first subgraph that names it, also if it was named outside before. An arrow to the name
  of a subgraph has `End::Subgraph`, also if that comes later. With an empty subgraph, the arrow ends at a box with its
  name, as the engine draws it.
- **A `\`** is `#92;#8203;` or `#92;`, and each `\` that stands there: in quotes too, but for the last of an odd number
  before a `"`, which only makes the `"` a sign of the text. `\n` is a line break. The engine gets it so in
  [task 10](#task-10-what-the-engine-and-the-reader-see). `#8203;` alone stays as it is typed. The
  `;` of such a sign ends no statement, in the line of the header neither.
- **A text with a formula,** `$$…$$` anywhere in it, has no `\n`: Mermaid takes it for the start of a word such as
  `\neq`, also outside of the `$$`. Only in `@{ }`, which is YAML, `\n` is a line break before Mermaid looks for a
  formula, and `\\n` is the start of a word. That holds for a text in quotes: without them YAML keeps each `\`.
- **Limits:** size and lines first. Boxes, arrows and subgraphs are counted before they are made, also those of a list,
  and reading stops at the first over the limit.
- **Open lines** (`open.rs`), one pass over each line outside comments, front matter and init directives. Each statement
  has to be whole: in a form that Mermaid reads to its end as the engine does, or one that Mermaid refuses for sure. All
  else is open. A list of what is open would always miss something.
- **Whole** are boxes with an arrow or a `&` between them. A name has letters, and single signs such as `-` and `.`
  between them. Its text has both its brackets, `@{ }` has only words with a plain or a quoted text, since Mermaid reads
  it as YAML, and an arrow has the marks of one kind. Behind a box and a space, Mermaid refuses all but an arrow and a
  `&`. So `A -> B` and `a.b --> c` are whole, and lines that are not understood. The other statements are whole with
  what belongs to them: `accDescr:`, `accTitle:`, `direction`, `click`, `click A` and `click A href` alone are open.
- **Words that Mermaid reads on behind:** an `end` with more in its statement is open, and a `subgraph` whose title has
  the word `click` or ends with the word `end`, without quotes or brackets around it. Empty quotes, `call ()` and
  `accDescr { }` behind a box are nothing for Mermaid, so they are open too.
- **More on a line:** Mermaid takes a line with `direction LR` anywhere in it for that alone, so with anything more it
  is open, also if the `LR` begins the next line. Behind `style`, `classDef`, `accTitle:` and `accDescr:`, and behind a
  sign such as `#amp;`, nothing can follow a `;`.
- **Without an end:** an init directive or front matter is open then, since the engine skips all behind it. So is a
  directive within a line, or in a comment if it hides a line: Mermaid takes it out wherever it is. One without a name,
  or with a second word behind it, is open as well, since Mermaid takes it for boxes or leaves a part of it. So is a
  comment such as `%%%{wrap}%% --> B`, of which Mermaid leaves `% --> B`.
- **Not told** is an `o` or `x` that touches the dashes, as in `A---oB` and `A -- no--> B`. Mermaid always takes it for
  a head ([known issue 71](../known-issues.md)).
- **A header or a `direction` line with a word that is no direction** is a line that is not understood.

**Tests:** `a_chart_is_read`, one row for each kind of box, link, list, subgraph, `:::`, `class`, `style`, `linkStyle`,
`click`, `e1@`, front matter, `;`, with names, texts and ranges. `the_ranges_cover_the_code`: each statement, mark and
text is the bytes it says, for all generated charts.

`what_a_line_leaves_open`:

| Line | |
|---|---|
| `A["one` · `A[one` · `B@{` · `A -->\|yes` · `A -- text` · `--> C` · `A -->` | Open |
| `accDescr {` · `accDescr:` · `accTitle:` · `direction` · `click` · `click A` · `click A href` | Open |
| `A -- x; y --> B` · `A>x #gt; y] --> B` · `A["C:\dir\"] --> B` | Open, for the engine |
| `A>flag] --> B` · `A["a [b"]` · `A[(db)]` · `A[/slanted/]` · `A -->\|one<br>two\| B` · `A --- B` · `A[it's]` | Not |
| `accDescr: The flow -- from A to B` · `accDescr: 5" wide` · `%% note [x` · `%%{init: {"a": "b"}}%%` · `---` around front matter | Not |

`the_reader_stops_at_its_limits`: `a&a&…` with 32 KB is `TooLarge` in less than 1 ms and holds under 1 MB; 400 items are
read and 401 are not; depth 8 and 9; a line of 1,000 and 1,001 bytes. `usual_charts`: of the 43 in `flowcharts.md`, 40
have no unknown line, two have one or more, and one is `Open`. Random: `reading_never_panics`, over generated charts
with characters taken out, put in and swapped.

**Bench:** 5, 25 and 150 boxes. Under 0.3 ms for the last.

**Commit:** `feat(markdown): read a flowchart with the place of each part`

## Task 9: change the text of a part

**Files:** new `crates/markdown/src/flowchart/edit.rs`, `flowchart/edit/text.rs`, `flowchart/edit/wanted.rs`,
`flowchart/edit/tests.rs`, `tests/flowchart_random.rs`; `flowchart/label.rs`.

```rust
pub enum Action {
    /// The text as it shows, with `\n` for a line break.
    Text(ChartPart, String),
    // Task 19: Connect { from: u32, to: u32 }, NewFrom(u32), NewAlone
    // Task 20: Delete(ChartPart)
    // Task 21: Shape(u32, Offered), Kind(u32, ArrowKind), Direction(Direction)
}

pub enum Refused {
    /// No way of writing it gives the wanted chart.
    Unwritable,
    TooLarge,
    // Task 19: Counted, if a line is not understood and `linkStyle` counts the arrows
}

pub struct Changed {
    /// In order and apart. Empty if the code has it already.
    pub changes: Vec<CodeChange>,
    pub chart: Chart,
    /// The part that was changed or made.
    pub part: Option<ChartPart>,
}

/// What `action` changes in `code`, whose chart is `chart`. Made on a copy and read again.
pub fn change(code: &str, chart: &Chart, action: &Action, limits: &Limits) -> Result<Changed, Refused>;
```

- **`wanted.rs`** has `Meaning`: direction, boxes with name, text, shape, subgraph and what styles them, arrows with
  ends, text, kind, length and style, subgraphs, the unknown lines as they are. `meaning.with_text(part, text)` is what
  has to come out, and the two are compared. A new text leaves the order of boxes and arrows alone, so for now they have
  to be equal. Tasks 19 and 20 compare without the order, and find a new box by its not being there before.
- `change` tries at most four ways, and the first that is alike is taken. Where an action can change the order (task 19
  on), the first that is alike and keeps it comes before.
- **Texts:** the last mention with a text is changed, else `[text]` goes behind the first mention, before a
  `:::`. `@{ }` without a label gets one. Quotes stay when they are there, and come for all but the texts that were seen
  to be safe without: letters, digits, spaces, `,!?'+_`, a backtick, and one `-`, `/`, `:`, `.` or `%` alone. In `@{ }`
  they always come, since YAML takes `no` for more than a word. For a text that is deleted whole, a box gets `" "` and an
  arrow loses its marks. A text that is there already changes nothing.
- **What stays in a text keeps its bytes** (`edit/text.rs`): the new text is laid beside the parts of the old one, which are
  signs, codes, line breaks, tags and formulas, for the longest common part. So `&nbsp;`, `<b>`, `&gt;`, each kind of
  `<br>` and blanks that do not show stay as they are typed. Quotes only come for a new sign that needs them, or if two
  signs now touch, or are at an end, that were not seen to be safe there (`SETTLED` has those that were). A
  part whose neighbour is new is looked at again: `a#b` with `a#35;b` is `a#35;35;b`, and a `<` that begins a tag or a
  comment without an end stays while all up to the next `<` or `>`, or the `-->`, is the same.
  In `@{ }` Mermaid reads a pair of `*` as Markdown without backticks too. They show here, as in a text with Markdown.
- **What only Mermaid minds.** A text within an arrow (`-. no .->`) needs quotes for a new `.` or `=`, and a blank if
  it begins or ends with an `o` or `x` that would touch the dashes. A `&` that touches new marks, as in `A&B`, needs a
  blank on both sides. A blank between a bracket or bar and a quote mark, as in `A[ "f(x)" ]`, is an error, so new
  quotes take the place of the one before them. An `&` before a word is `&amp;`, since a browser reads `&copy` without
  a `;`. For Mermaid all before an `@` is the name of an arrow, as in `e1@-->`, if it has no blank and no quote mark:
  `A[one a@b]` with `onea@b` is `A["onea@b"]`, but `A[ one a@b]` is `A[ onea@b]`. For a text within an arrow a blank
  before the arrow is enough: `A --mya@b--> B`. The `@` can also be behind the box, as in `A[a b]e1@-->D`. And a line
  such as `A[style:#quot;a#quot;]` loses its last `;`, so no such line is written, unless it ends in a `;` that ends a
  statement.
- **A `\` that stays** keeps its byte, without quotes too, where each version shows it: before a letter, a digit, a blank,
  a sign that is not ASCII, or at the end. An `n` is none of these, nor is an `N`, a line break in Mermaid 13. Nor is an
  ASCII sign or another `\`: 11.12.2 drops the `\` there, others do in a text with Markdown or a formula, and backticks, an
  address or the mark of a list at the start change that again. Nor is a blank that does not break (U+00A0): with a tag
  or a line break in the text Mermaid makes it `&nbsp;` first. The end is none either if the text keeps a tag such as
  `<b>`, whose `</b>` comes there: `A[<b>a\x]` with `<b>a\` is `A["<b>a#92;#8203;"]`.
  A `#92;` shows in all of these, so it is written there, also with the same sign behind it as before: `A["\\srv\a"]` with
  `\\srv\b` is `A["#92;\srv\b"]`. Then the text is read with all that is behind the `\`, up to the quote mark at the end,
  and the `\` has to show. So one in front of that mark is `#92;` too, and in `@{ }` each one, since YAML reads it. The last
  way has each one as a code: that ends a comment that the engine would find open, as in `A["a;%% #92;b@c"]`.
  A text in backticks without quotes, or with a backtick at its start, cannot have the quotes that `#92;` needs. There a `\`
  stays while the same is behind it, unless a formula comes or goes. In code it shows.
  Run with Mermaid 11.12.2, 11.17.2, 12.2.0 and 13.0.0.
- **A new `\`** always gets the text quotes, and is `#92;`: `A["C:#92;new"]`. If the text has a line break or keeps a
  tag, it is `#92;#8203;`: after a `<br>` or a `<b>` Mermaid makes a `\` of `#92;` too soon, and a line break of the
  `\n`. The field shows a `\` alone, and what is copied has it alone. A `#92;` that stays keeps its bytes, but before an
  `n` in a text with a line break or a tag it is `#92;#8203;` too: `A["C:#92;new"]` with a line break before the `w` is
  `A["C:#92;#8203;ne<br>w"]`.
- **A text with a formula** has `$$` twice. Between them Mermaid 12.2.0 gives everything to TeX, where `#92;` and
  `&lt;` are errors that take the whole chart away. So there a `\` is written as it is, in quotes, and it breaks no line
  (task 8). `Unwritable` is a `"`, a `<`, a code such as `#a;`, with a line break, a tag or a bare `<` in the text an `&` or
  a `>`, and in `@{ }` an odd number of `\`, of which YAML takes one.
- **`Unwritable`** is what no way fits; `%%{`; a `%%` behind a `;`, also that of a code, which the engine takes for a
  comment; `direction LR`, which Mermaid takes for one in a text too; control characters; and a backtick at the start of
  a text that needs quotes, since the two begin a text with Markdown in Mermaid, which then has no end. No way may give a `Loose` shape that was not there. A
  text with Markdown stays one: `Meaning` has that.
- **One arrow of a list** needs task 21. Until then such a text is `Unwritable`.

**Tests:** `texts_of_boxes` and `texts_of_arrows`. All in `graph TD`, the changed line:

| Before | Text | After |
|---|---|---|
| `A[One] --> B` | `Two` | `A[Two] --> B` |
| `A --> B` | `Bee`, of B | `A --> B[Bee]` |
| `A --> B:::hot --> C` | `Bee` | `A --> B[Bee]:::hot --> C` |
| `A[One] --> B⏎B --> A[Two]` | `Three` | `A[One] --> B⏎B --> A[Three]` |
| `A[One]` | `f(x)` | `A["f(x)"]` |
| `A[One]` | nothing | `A[" "]` |
| `A[One]` | `say "hi"` | `A["say #quot;hi#quot;"]` |
| `A[One]` | `#quot;` | `A["#35;quot;"]` |
| `A[One]` | `end`; `a & b`; `a;b`; `a --> b` | Each in quotes |
| `A[One]` | `日本 ok`; `a\`; `C:\new` | `A[日本 ok]`; `A["a#92;"]`; `A["C:#92;new"]` |
| `A["One"]`; `A[C:\dir]` | `Two`; `C:\dirs` | `A["Two"]`; `A[C:\dirs]` |
| `A[One]` | `C:\new⏎(x)\` | `A["C:#92;#8203;new<br>(x)#92;#8203;"]` |
| `A["C:\temp"] --> B` | `C:\temps`, of A; `x`, of B | `A["C:\temps"] --> B`; `A["C:\temp"] --> B[x]` |
| `A[C:\dir]` | `C:\new`; `C:\`; `C:\dir (x)` | `A["C:#92;new"]`; `A[C:\]`; `A["C:\dir (x)"]` |
| `A["C:\dir"]` | `C:\` | `A["C:#92;"]` |
| `A[One]:::hot`; `A[/One/]` | `C:\dir [x]`; `\\server\a` | `A["C:#92;dir [x]"]:::hot`; `A[/"#92;#92;server#92;a"/]` |
| `A@{ shape: docs, label: "One" }` | `C:\temp` | `A@{ shape: docs, label: "C:#92;temp" }` |
| `A[One]` | `#92;`; `%%{x` | `A["#35;92;"]`; `Unwritable` |
| `A[One]` | `a < b`; `&amp;` | `A["a &lt; b"]`; `A["&amp;amp;"]` |
| `A[One<br/>x]` | `One⏎two` | `A[One<br/>two]` |
| `A[One]` | `One⏎two` | `A[One<br>two]` |
| ``A["`**a**`"]`` | `**b**`; `**b**\` | ``A["`**b**`"]``; ``A["`**b**#92;`"]`` |
| `A@{ shape: docs }` | `Papers` | `A@{ shape: docs, label: "Papers" }` |
| `A[One]` | `` `x ``; `` `x` ``; `` `f(x) `` | ``A[`x]``; `Unwritable`; `Unwritable` |
| `A --> B` | `yes`, of the arrow | `A -->\|yes\| B` |
| `A -->\|yes\| B` | `no`; nothing | `A -->\|no\| B`; `A --> B` |
| `A --> B` | `C:\dir (x)`, of the arrow | `A -->\|"C:#92;dir (x)"\| B` |
| `A -- yes --> B` | `no` | `A -- no --> B` |
| `A -. no .-> B` | nothing; `v1.2` | `A -.-> B`; `A -. "v1.2" .-> B` |
| `A&B --> C` | `One`, of A | `A[One] & B --> C` |

`each_letter_after_a_backslash`: a loop over all letters, digits and ASCII signs `X`, with the text `C:\Xab`, for
`A[One]`, `A["One"]`, `A[/One/]`, `A@{ shape: docs, label: "One" }`, `-->|yes|` and `-- yes -->`. Each gives
`"C:#92;Xab"` between its marks, with `#quot;` for `"`, `&lt;` for `<` and `#92;` for `\`, and is read as the text
again. The same loop reads `A["C:\Xab"]` and `A@{ label: "C:\Xab" }` of a document: `C:\Xab`, but for `n` and `"`.

`only_the_text_changes`: `A[One]` with `Two` is one change, 11..14. `over_a_limit`: a text that makes the line 1,001
bytes long, or the code over 32 KB, is `TooLarge`. That there are at most four readings is asserted in `change` itself,
so in all random edits too. Tables of their own have the other places of a text, the signs, and formulas.

**Random tests** (`tests/flowchart_random.rs`, spec test 2). `flowcharts_in_documents` puts generated charts into a
document in quotes, items, both, with both fences, all line endings, tabs and no final break, and makes up to five
random actions with `Fenced::write`. After each: the document has the same blocks, the block is one diagram, the chart
is the wanted one, no byte outside the changes differs, lines that are not understood are the same, the others keep
their prefixes, and turning the replacements around gives the first bytes. No text is refused, but for the
limits, an arrow of a list, broken code, and the texts above that are `Unwritable`. No chart gets a `Loose` shape or a
line that is not understood.
`a_letter_beside_a_backslash` puts a letter anywhere into a text with many `\`: no other byte changes,
but for a `\` before a sign, which can be `#92;` then.
`edited_charts_agree`, in `engine/agree_tests.rs`, has the engine draw what each edit gives.
Tasks 19 to 21 add their actions. 256 cases in the usual run, 100,000 by hand before each stage is merged.

**Commit:** `feat(markdown): change the text of a box or an arrow`

## Task 10: what the engine and the reader see

**Files:** `crates/ui/src/diagrams/engine.rs`, new `diagrams/engine/backslash.rs` with its tests in
`engine/tests/backslash.rs`, new `diagrams/engine/agree_tests.rs`; `flowchart/statement.rs` where they differ.

```rust
// engine.rs
/// What the reader gets. It is private until the page reads a chart.
const LIMITS: Limits;
```

- **First, in a commit of its own, what the engine gets** (`engine/backslash.rs`). It shows `#92;` as it is typed. And
  in quotes between the brackets of a flowchart or a block diagram it drops a `\`: `A["C:\temp"]` is drawn as `C:temp`,
  where Mermaid shows the `\`. An edit of that text would lose it. So `draw_checked` gives it a copy with a pair of
  signs, U+2020 and U+2060, which is about as wide as a `\`, breaks a line where a `\` does and means nothing to the
  engine. A `/` in its place would make a slanted box of `A[/One#92;]`. Before `picture::read` each pair in the svg
  becomes a `\`. Read mode has this too:

| In the code | In the copy |
|---|---|
| In all types: `#92;#8203;`, then `#92;` | The pair |
| In quotes of a flowchart or a block diagram: `\n`, but for a text with a formula, as task 8 reads it | `<br>` |
| There: the last `\` of an odd number before a `"` | As it is: the engine takes the two for a quote mark |
| There: each other `\` | The pair |
| In a flowchart, in a text or a title of a subgraph with a formula and without quotes: `\n` | The pair and `n` |

- Where a text of a flowchart begins and ends, the reader says, since it can have more quotes in it. A chart that it does
  not take and a block diagram are read line by line, from one quote mark to the next.
- In quotes of the other types the engine keeps a `\`. It stays there, since a name can be in quotes in one place and
  without them in another. So it does in quotes without an end.
- The lines keep their numbers. The limits are for the code itself: the copy can be six times as long, and 32 KB of `\`
  took the engine under 0.1 seconds in a debug build, up to three times as long as 32 KB of letters. A code that has the
  pair itself is given as it is.
- The test compares by public means only: `prepare_drawing(..).labels()` with the keys `n:NAME.t0` and `e:FROM>TO`, the
  texts, and the arrows in order. `~~~` without a text is not drawn. An arrow to a subgraph is compared by the box that
  it is drawn to. Of an unseen arrow only the text is drawn; one from a box to itself has a label but no piece with its
  key. The engine draws what is between two backticks as code, without them, so the texts are compared without backticks.

**Tests:** `a_backslash_is_drawn`: the loop of task 9 in each of its forms, `A["C:\\new"]`, `A["say \"hi\""]`, a long
path that wraps, and `#92;` in a sequence, pie, class and state diagram. All of `diagrams.md` is drawn as before.

Spec test 3: `reader_and_engine_agree` on the 43 usual charts, the flowcharts of `diagrams.md`, generated
charts, and those with random characters changed. What the engine draws and the reader finds `Open` counts as agreed,
since it is not edited. What neither draws too. At least 80 % of the charts without random changes have to be compared.

**Commits:** `fix(ui): show each backslash in the texts of diagrams`, then
`fix(ui): keep the words of a formula in a diagram whole`, which is made before task 9, then
`fix(ui): keep a backslash beside quotes within a text`, which the comparison found, then
`test(ui): compare the flowchart reader with the engine`

## Task 11: where the boxes and arrows are

**Files:** new `crates/ui/src/diagrams/places.rs`, `diagrams/places/tests.rs`; `diagrams/engine.rs`,
`diagrams/picture.rs`.

```rust
/// Where the parts of a flowchart are, in the points of the drawing. In the order of the chart. `None` for a part
/// without a place, which the mouse cannot select.
pub(crate) struct Places { pub(crate) boxes: Vec<Option<BoxPlace>>, pub(crate) arrows: Vec<Option<ArrowPlace>> }
pub(crate) struct BoxPlace {
    pub(crate) name: Box<str>,
    pub(crate) rect: [f32; 4],
    /// Its outline, or the corners of `rect`.
    pub(crate) outline: Vec<[f32; 2]>,
    pub(crate) text: Option<TextPlace>,
}
pub(crate) struct ArrowPlace {
    /// The names of its ends in the code. That can be a subgraph.
    pub(crate) from: Box<str>,
    pub(crate) to: Box<str>,
    pub(crate) line: Vec<[f32; 2]>,
    pub(crate) text: Option<TextPlace>,
}
/// A text of the drawing, and which lines of the picture it is.
pub(crate) struct TextPlace { pub(crate) rect: [f32; 4], pub(crate) labels: Range<usize> }

/// `None` if the engine has other boxes and arrows than `chart`.
pub(super) fn places(tree: &El, chart: &Chart, picture: &Picture) -> Option<Places>;
impl Places { pub(super) fn bytes(&self) -> usize; }

// picture.rs
pub(crate) struct Picture { /* … */ /** For a flowchart that can be edited. */ pub(crate) places: Option<Places> }
/// The picture without these lines of text.
pub(crate) fn el_without(&self, scale: f32, hidden: &Range<usize>) -> El;
```

- **First check:** `drawing()` takes the place of `svg()`. It calls `try_prepare_drawing(source, style, Hover::Off,
  style.text)` for all types, and the svg comes from it with `to_svg_bare()`. The elements are only built for a chart
  that `read` takes, after the limit for the svg. A test holds that the svg is the same bytes as that of
  `try_render_svg_bare`, for all of `diagrams.md` and `flowcharts.md`.
- The walk reads `vis.cold`, `rare.shape`, `offset`, `key` and `children`. Nothing else in the app does. Keys: `n:NAME`
  a box, `n:NAME.t0` its text, `e:FROM>TO` an arrow, with `~1` and so on for a repeat, `g:` a subgraph. The place of the
  tree in the svg is the offset of its group.
- Each arrow of the chart has the key of its ends, counted for a repeat. A piece that is left, or a part that only one
  side has, gives `None` for all. An unseen arrow without a text has no place.
- Comment and brace shapes have only lines, and `text` only a label: then the rectangle of what is there counts.
- It runs on the thread, in `draw`, for a chart that `read` takes. `Picture::bytes` counts it.

**Tests:** `all_shapes_have_a_place` (spec test 4): one chart with all 14 kinds of brackets, each name of
`@{ shape: … }`, all lines and heads, a text on each, lists, two arrows with the same ends, one to itself, one to a
subgraph, in a subgraph, with front matter and a title. Each part has a place, each text lies in its box, each line ends
within 12 points of its two boxes, and each place has ink of the svg on it. `a_change_of_the_tree_is_seen`: with a key
renamed in the test's own copy of a tree, the result is `None`. `a_text_that_is_left_out` draws all others.
`places_count_as_memory`. In release, 150 boxes add less than 2 ms to the thread.

**Commit:** `feat(ui): find the boxes and arrows of a drawn flowchart`

## Task 11b: what the bytes of a field are

**Needs** nothing, changes no behaviour, and can be built at once. An open formula needs it as well (task 11 there), so
both branches take this one commit.
**Files:** new `crates/ui/src/page/origin.rs`; `page.rs`; in `page/`: `cells.rs`, `held.rs`, `input.rs`, `keys.rs`,
`mouse.rs`, `reading.rs`, `selected.rs`; the tests that read `start`.

Today `Active::start` is a number, and whoever adds a place in the field to it has one in the document. The text of a
part and the TeX of a formula are no piece of the document, so there each such sum would be wrong, and nothing would
tell. A type tells:

```rust
/// Where the text of a field comes from. Its bytes are `usize` and those of the document `u32`. Only this goes from the
/// one to the other.
pub(super) enum Origin {
    /// It is the document from this byte on.
    Document(u32),
    /// It is no part of the document: an empty row, the text of a part, a formula. The caret of the document stays.
    Own,
}
impl Origin {
    /// Where byte `at` of the field is in the document.
    pub(super) fn place(self, at: usize) -> Option<u32>;
    pub(super) fn range(self, range: Range<usize>) -> Option<ByteRange>;
    /// The byte of the field, which has `len` of them, that is at `place` in the document.
    pub(super) fn byte(self, place: u32, len: usize) -> Option<usize>;
}
```

`Active::start` becomes `Active::origin`, and `field_at` gives `(Origin, Field)`: `Own` for the empty rows, which have
0 today, else `Document`. What each use becomes:

| Use | Then |
|---|---|
| `place_in_field` | Gives an `Option`. Without a place, `caret` and `ends` give `Active::caret`, and `selection` is empty there. They ask `field_piece` no more |
| `activate` | Only with `Document` the caret is moved into the text and set in the field. Else it stays, and that of the field is at its start |
| `caret_at` | `None` for `Own`, so a click there leaves the caret where it is (`Aim::Stay`) |
| `stop`, `select`, `is_beyond`, `selected_in_active`, `on_cell`, `table_of_anchor`, `go_into`, `found` | `place`, `range` or `byte` in place of their own sums |
| `is_beyond` | Besides, a selection that ends at 0 is not beyond a field with `Own`. That is the empty row at the top of the text, from where Shift and an arrow go into the first block |
| `edit_of` and `whole_units` in `reading.rs`, `shown_deletion` | Bytes of the field, as `Range<usize>`. `take_edit` alone goes to the document, in its last step |
| `follow_caret` | With `Own`, the caret was moved if that of the field was. So a run of typing ends there too |

This was built on a copy of the branch, and all 691 tests of the crate pass. Only two helpers follow the new signatures:
`check` in `page/whole_tests.rs` and `edit` in `page/reading.rs`.

**Tests:** `a_place_goes_there_and_back`, for both origins, at the start, at the end and beyond it. For `is_beyond`,
`a_selection_up_to_the_empty_row_at_the_top_goes_back_into_the_first_block`.

**Commit:** `refactor(ui): tell the bytes of a field from those of the document`

## Task 12: select a part

**Needs:** tasks 5, 8, 10, 11 and 11b. **Files:** `crates/ui/src/page/diagram.rs`; new `page/diagram/find.rs`,
`page/diagram/keys.rs`; `page.rs`, `page/mouse.rs`, `page/keys.rs`, `page/held.rs`, `page/cells.rs`, `page/row.rs`,
`page/commands.rs`, `page/commands/table.rs`, `page/diagram/draw.rs`; tests.

```rust
// page.rs
pub(crate) struct PartPlace { pub(super) piece: usize, pub(super) part: ChartPart }
pub(crate) enum Where { /* … */ /** On a part of a diagram. */ Part(PartPlace) }

// page/diagram.rs
/// The diagram with the caret. There is one at most, and it goes with the caret.
pub(super) struct OpenChart {
    pub(super) id: BlockId,
    pub(super) code: Arc<str>,
    pub(super) chart: Result<Chart, Unread>,
}
impl Page {
    /// Selects a part. The caret of the document goes to its text in the code.
    pub(super) fn select_part(&mut self, text: &str, piece: usize, part: ChartPart);
    /// Back to the frame.
    pub(super) fn leave_part(&mut self, text: &str);
}

// page/diagram/find.rs
pub(super) enum Side { Up, Down, Left, Right }
/// What is at a point of the drawing. `scale` is what the drawing is scaled by.
pub(super) fn part_at(places: &Places, at: [f32; 2], scale: f32) -> Option<ChartPart>;
/// The nearest box to `from` on that side, or at all.
pub(super) fn nearest(places: &Places, from: [f32; 2], side: Option<Side>, but: Option<u32>) -> Option<u32>;
```

- Each `_`, `matches!` and `let … else` over `Where` in these files is looked at for `Part`. Most do for it what they do
  for `On`.
- **The mouse:** the answer of the page's layer gives `Under::Diagram(id)`, and `tx.read_layout` of the drawing its
  rectangle. The point in the drawing comes from both.
- `part_at`: boxes by their outline, then texts of arrows, then lines within 6 points on the screen, the nearest first.
  A point in a box within a box of a subgraph takes the box. The title and frame of a subgraph are nothing.
- The hit is a **name:** a box by its name, an arrow by its ends and its place among those with the same ends. It is
  looked up in the chart of today. If the box is gone, or there are more or fewer such arrows, the click does nothing.
  After a small drag (task 4) it is what the press began on.
- **Keys** on a part: Tab and Shift+Tab go through `Chart::parts`, and past the ends to the frame. The arrow keys go to
  `nearest`: of the boxes on that side, the one with the least `along + 2 * across` from middle to middle. With none
  there it stays. From an arrow they start at the middle of its line. Escape goes to the frame. Ctrl+A too, and once
  more selects the document: `take_key` asks for a part before `select_all`, and so does Select all in the menu.
  Backspace and Delete are taken and do nothing before task 24. The other keys are in [decision 11](#decisions).
- **A selection over blocks ends the part:** with Shift and an arrow key, a drag or Select all, the place becomes
  `Where::On`. So what is typed, pasted or cut then is for the selection, and never for the box.
- **The frame of a part** is 2 points in the accent color, 2 points outside its rectangle. It does not scale. A part
  without a place has the frame around the diagram.
- Enter on the frame selects the first box. In a chart that is `Err` or has no box, or whose picture has no `places`,
  Enter and a click on it do nothing.
- All commands of the page are greyed on a part, but for Undo, Redo, Save and the modes.
- A part has no field before task 14. Until then the page has the focus, as on the frame.

**Tests:** `a_click_selects` (spec test 5): in the middle of each box, text and line of three charts, at 50, 100 and
300 %, in a wide one scrolled sideways, in a quote and an item, in a narrow window. `what_a_point_hits`: a table of
points and places, with a line over a box and two lines 4 points apart. `the_nearest_box`, for a cross of five boxes and
each side. `tab_goes_through_all_parts` and to the frame on both ends; without arrows too. `~~~` is left out,
`A ~~~|x| B` is not. `escape_goes_out`. `ctrl_a_twice`, with the menu too. `a_selection_ends_the_part`, for each of
the three ways: `x` pasted then takes the place of what is selected. `selecting_changes_nothing`: no byte, no step,
and each height of the page is the same. `a_part_out_of_view_is_scrolled_to`: Tab in a diagram that is taller than the
window, and in a wide one. `the_mode_ends_it`.

**Commit:** `feat(ui): select boxes and arrows of a flowchart`

## Task 12b: the strip and its notes

**In the first version** the notes are in the panel of `page/float.rs` (S5), and what is said here of `bar.rs` and its
place waits for task 25.

**Needs:** F10. **Files:** new `crates/ui/src/page/bar.rs` (place and notes); `page/diagram.rs`, `page/diagram/draw.rs`,
`diagrams/engine.rs`, `diagrams/picture.rs`, `view.rs`; `crates/i18n/src/lib.rs`, the catalogs; tests.

```rust
// page/diagram.rs
pub(super) struct OpenChart { /* … */ /** What the strip says until the next key. */ pub(super) note: Option<Note> }
pub(super) enum Note { SourceOnly, Refused(Refused) }

// page/bar.rs
/// Where the strip goes in the page area. `None` if the diagram is out of view.
pub(super) fn place(area: [f32; 4], row: [f32; 4], size: [f32; 2]) -> Option<[f32; 2]>;

// diagrams/picture.rs
pub(crate) struct Picture { /* … */ /** The lines of a flowchart that are not understood, counted from 1. */ pub(crate) unknown: Box<[u32]> }

// crates/i18n
/// As `text_with`, with numbers, by which a catalog can choose its words.
pub fn text_with_counts(&self, message: Message, args: &[(&str, &str)], counts: &[(&str, usize)]) -> String;
```

- With the caret on a chart that is `Err`, on one whose picture has no `places`, or on another type, the strip says
  "This diagram can only be changed in Source Edit."
- **Under the diagram,** for a chart with unknown lines: "1 line is not shown." It is a button of the row
  (`Under::Source`, task 3) and goes to the first of them, as "Show in Source Edit" in the menu does then. The lines
  come with the picture, so no row reads a chart.

**Tests:** `the_strip_has_its_place`, for area `[0, 0, 900, 700]` and a strip of 300 × 36:

| Row | Place |
|---|---|
| `[50, 200, 800, 300]` | 50, 156 |
| `[50, 20, 800, 300]` | 50, 328 |
| `[50, -200, 800, 1200]` | 50, 8 |
| `[700, 200, 190, 300]` | 592, 156 |
| `[50, 720, 800, 300]` | None |

`notes`: one row for each case of "not edited, or not whole" in the spec: `A["one⏎two"]`, a pie, a chart that is
`TooLarge`, one and three unknown lines, with the words in all four languages. `a_press_on_the_note`, at its place on
the screen, and the same from the menu.

**Commit:** `feat(ui): say what of a diagram cannot be edited`

## Task 13: the drawing of the selected diagram

**Files:** `crates/ui/src/worker.rs`, `diagrams.rs`, `changes.rs`; new `diagrams/open.rs` and tests;
`page/diagram/draw.rs`.

```rust
// worker.rs
/// `left_behind` takes the place of `MAX_ENGINES`: how many threads there can be, with those left behind.
pub(crate) struct Settings { /* … */ pub(crate) left_behind: usize }
/// Whether the threads stay without a job.
pub(crate) fn hold(&self, on: bool);

// diagrams/open.rs
/// The drawings of the selected diagram: the last good one, and the newest code. Codes typed on the way are not kept.
/// `Diagrams` has it, gives it the drawing that the page has when it begins, and takes the last one back at the end.
pub(crate) struct OpenDrawing { /* … */ }
impl OpenDrawing {
    /// The page is built with this diagram open, or with none. Asks for its drawing if that is not there or asked for.
    pub(crate) fn follow(&self, open: Option<(&Arc<str>, Look)>);
    /// The picture to show, the code it is of, and why the newest code has none.
    pub(crate) fn shown(&self) -> Option<OpenShown>;
    /// A letter was typed at the time `now`, so a very large drawing waits. `None`: another action, and none waits.
    pub(crate) fn typed(&mut self, now: Option<f64>);
    /// What has arrived, and when to look again for a drawing that is held back.
    pub(crate) fn take_arrived(&mut self, now: f64) -> Arrived;
    /// The mode or the document changes.
    pub(crate) fn end(&mut self);
}
/// Its fields are `pub(crate)`.
pub(crate) struct OpenShown { picture: Arc<Picture>, code: Arc<str>, failure: Option<Failure> }
pub(crate) enum Arrived { Nothing, New, Later(f64) }
```

- **Who calls what.** An edit of the page has neither the drawings nor the look or the time. So the page asks when it is
  built, as each row does with `Diagrams::get`, and says there too that no diagram is open. The fields that get text
  call `typed(Some(tx.clock()))`, and each other action `typed(None)`. `show_mode`, `show_loaded` and `Diagrams::clear`
  call `end`: without a page nothing is built that could tell.
- Its worker has `left_behind: 1`, and those of today 3. Before a code is asked for, what waits is dropped. `follow`
  turns `hold` on with the first diagram and off with none. A held thread waits without using time. `ask` has to
  wake it, which no thread needs today.
- **`hold` ends with the worker:** `stop` lets a held thread go. Else the thread, which has the worker's data, would
  stay for ever, and `wait_until_idle` of the tests would never come back.
- **Held back:** a picture with more than 500 labels is shown once 0.3 seconds have passed since the last letter.
  `Later` gives the time for `tx.wake_at`. A smaller one, a failure and what another action gave show at once.
- If the newest code cannot be drawn, the last good picture stays at half strength, and the strip has the reason. If
  there was never one, the row is that of task 3.
- A change of theme or width asks again and keeps the old picture until then.
- **`poll`** takes the newest picture that has come, even if newer code waits, and does all in one go: it swaps code,
  picture and places, calls `tx.scroll_by_f64("doc", None, Some(down))` and `tx.scroll_to_x("diagram-scroll-{id}", x)`
  or sets the shift (task 16), calls `tx.instant()`, and raises the version of the rows. Rune lays out before it scrolls,
  so all of it is in the same frame. Field and picture are both drawn from what was swapped, never from the new code.
- **A scaled drawing,** by zoom or to fit the width, has soft texts for up to 3 frames after each picture. So while a
  diagram is open its texts are laid out at their size on the screen. The trial did so for 0.3 ms a frame.

**Tests:** with a slow engine of the test: `a_slow_diagram_leaves_one_thread`, and the others are still drawn.
`only_the_last_code_waits`: 100 codes at once are at most 2 drawings. `nothing_of_the_way_is_kept`: after 1,000 keys the
bytes are those after 100 (half of spec test 10). `a_very_large_drawing_waits`: 501 lines after 0.3 s, 500 at once, and
an action at once. `a_failure_leaves_the_last_picture`. `the_thread_stays_while_selected`: the same thread for ten
codes, and none is left after `hold(false)`, after a change of the mode, after the file is closed, and when the worker
is dropped while it holds. `leaving_does_not_flash`. `theme_and_width_change_while_a_text_is_open`:
from task 14 on, the text stays open, on its box.

**Commit:** `feat(ui): draw the selected diagram with a thread of its own`

## Task 14: a field over the part

**Files:** `crates/ui/src/page/diagram/draw.rs`, `page/diagram.rs`, `page/draw.rs`, `page.rs`, `page/input.rs`,
`page/selected.rs`, `page/held.rs`, `page/keys.rs`, `page/mouse.rs`; tests.

```rust
// page/diagram.rs
pub(super) struct OpenChart { /* … */
    /// Whether the text of the part is open. Else its field is clear and all of its text is selected.
    pub(super) is_open: bool,
}
impl Page {
    /// Opens the text of the selected part, with the caret there, or at its end.
    pub(super) fn open_text(&mut self, at: Option<usize>);
    pub(super) fn close_text(&mut self, text: &str);
}
// page/diagram/draw.rs
/// Where the field of a part goes in the row, and its font.
pub(super) fn field_place(place: &TextPlace, text: &str, lay: Lay) -> FieldPlace;
/// How the drawing lies in its row.
pub(super) struct Lay { pub(super) scale: f32, pub(super) at: [f32; 2] }
```

- The field is the page's own (`Page::active`), with the text as it shows, so typing, input methods, the clipboard and
  screen readers work as today. Its `Target` has the new `Part::Diagram`, with the key `part-{id}`.
- It lies in the content of the scroll box, over the drawing and not within what is scaled. Its middle is that of the
  text in the picture. Its width is the one that the engine gives the lines: for more than 200 points the least width
  that has as many lines as 200, found by halving with `rune::text::measure`, and 320 for code as it is. Both at 100 %,
  then scaled with the font.
- **`field_at` gives it with `Origin::Own`** (task 11b), and `Active::caret` stays at the text of the part. Only this
  is left that no type shows: `ends` and `selection` say that nothing is selected in it. So the keys of a part are taken
  before `take_key` asks them, and `selected_source` gives what the field has selected.
- **Clear** means a transparent text, caret and selection. The picture keeps its label. No key moves the caret of a
  clear field, not with Ctrl either, so it stays at the end of the text. Once the text is open the field draws it, and
  the picture leaves out `TextPlace::labels`.
- A second click on the selected part opens it with the caret where the click was, and so does a double-click. Enter
  opens it with the caret at the end. A letter opens it and goes to its end (task 15 writes it).
- **In an open text** the arrow keys, Home and End stay in it, and Ctrl+A selects the text. Shift+Enter is a line break.
  Enter and Escape close it, and Tab and Shift+Tab go to the next part. Backspace at the start and Delete at the end do
  nothing. A click elsewhere closes it, and one in it sets the caret. For that `found` in `mouse.rs` asks for the field
  `part-{id}` first while its text is open: the data of the row, `Under::Diagram`, holds for all that lies in the row,
  and `found` looks at it before the text.
- **A drag that begins in an open text** selects its letters while the pointer is on the diagram, and a double-click a
  word, against the rule of task 4. Past the diagram the drag takes it whole (task 5). `Press` has places in the
  document only, so where such a press began is kept beside it, as bytes of the field.
- An arrow without a text has the field in the middle of its line, by length. A part that takes no text does not open.
- **While the picture is behind:** a part that it lacks has its field at the handle it came from, else at the upper left
  of the diagram. There, and over an old picture that is held back, it has a plain ground.

**Tests:** `the_field_is_over_its_box` (spec test 6): a text of 60 letters and three breaks, a key at a time, at 50, 100
and 300 %, in a quote, in a wide diagram: middle within half a point, and as many lines as the picture has.
`each_shape_has_its_field`, for the chart of task 11. `nothing_shows_twice`, for each frame. `a_second_click_opens`,
with the caret at the third letter, and a third one sets it at the fifth. `a_drag_in_an_open_text`: from the third
letter to the fifth, then copy gives two letters; on to the paragraph below, copy gives the block with its fences.
`each_key_in_an_open_text`, one row for each sentence above. `it_fills_nothing_when_clear`: the pixels of the row are
the same with the box selected but for the frame. Emoji, combining letters, right-to-left text and `日本語` each open
with the caret at a place between two of them. `the_caret_of_the_document_stays` at the text of the part, for each
key, a click and Shift with an arrow key in a text that is longer than the rest of the document.

**Commit:** `feat(ui): open the text of a box on its picture`

## Task 15: type in a part

**Files:** new `crates/ui/src/page/diagram/typing.rs`, tests; `diagrams/engine.rs`; `page/input.rs`, `page/composed.rs`,
`composing.rs`, `page/held.rs`; the catalogs.

```rust
/// Whether the engine may get code with this many items, dotted arrows counted. In `diagrams/engine.rs`.
pub(crate) fn allows(code: &str, items: usize) -> bool;
/// Makes `action` in the diagram with the caret. `Err` changes nothing and leaves a note.
pub(super) fn act(&mut self, doc: &mut Document, action: &Action) -> Result<Option<ChartPart>, Refused>;
/// What of the field is written: without the spaces and breaks at its ends.
fn written(text: &str) -> &str;
```

- `take_edit` for `Where::Part` calls `act` with `Action::Text(part, written(..))`. `act` is the only way from the page
  into a chart: `flowchart::change`, `allows`, `Fenced::write`, `Document::replace`, `Page::update`, then the new chart
  and code go into `OpenChart`. `OpenDrawing` sees them when the page is built (task 13).
- `allows` is `check`, then the rule for more than 100 items with more than 100 `dashed_links`. The page asks it for
  each code that an edit gives, before the edit counts.
- `Page::update` finds the place of the caret from the text alone (`place_of`), which gives `Where::On` here. So `act`
  hands it the part, the text of the field with what waits, and the caret in it, before the ids are given out: the field
  keeps its key, and so the keyboard. If the code changes in any other way, `OpenChart` is read again.
- The step has the kind that the page gives the edit (`Typing`, `Deletion`, `Cut`, `Paste`, `LineBreak`). So runs end as
  in a paragraph: the caret is moved, 2 seconds, a save. If only what waits changed, there is no step.
- **What waits** stays in the field: blanks and breaks at the ends. They are dropped when the text closes.
- **Refused:** the field gets its last text back, and the strip says why until the next key: "This text cannot be
  written in a flowchart." or "This would make the diagram too large." It is announced too.
- **A composition that begins on the clear field opens the text,** in `follow_composition` of `composed.rs`. Else what
  is composed is as clear as the field. If it is cancelled, the text is as it was, open and all of it selected.
- Composed text waits. `when_written` writes it before Save, Undo, a click elsewhere and a change of mode, as today.
  Saving leaves the field open.
- After a failure of the drawing only typing, Undo and leaving work: other actions give the reason again. The page does
  not know of the failure, so the handlers of the other actions ask `OpenDrawing::shown` before `on_page`.

**Tests:** key by key, with the document after each:

| Document, B selected or open | Keys | Document |
|---|---|---|
| `A --> B` | `H`, `i` | `A --> B[H]`, `A --> B[Hi]` |
| `A --> B[Hi]`, open at its end | space, `x` | as before, `A --> B[Hi x]` |
| the same | Shift+Enter, `x` | as before, `A --> B[Hi<br>x]` |
| `A --> B[C:]`, open at its end | `\`, `n` | `A --> B["C:#92;"]`, `A --> B["C:#92;n"]` |
| `A --> B["a#92;"]`, open at its end | Shift+Enter, `x` | as before, `A --> B["a#92;<br>x"]` |
| `A -->\|"(x)"\| B`, the arrow open at its end | `\`, `t` | `A -->\|"(x)#92;"\| B`, `A -->\|"(x)#92;t"\| B` |
| `A --> B[Hi]`, open | Backspace twice | `A --> B[H]`, `A --> B[" "]` |
| `A[x]`, open | `` ` `` before, `` ` `` behind | ``A[`x]``, as before with the note |

`typing_is_one_step`, and one more after 2 seconds, after Left and after a save. Deleting letters is one of its own.
`a_composed_text_waits`: `にほ` changes nothing, `日本` is one step, and one Undo takes it back. The same on a box that is
only selected, where it shows from the first letter, and a cancelled one changes nothing.
`save_in_the_middle_of_a_word`. `a_refused_letter`. `at_the_limit`: a line of 1,000 bytes takes no more.
`in_all_surroundings`: the table in quotes, items, `~~~` and CRLF. `the_same_code_twice`: only one of the two changes.

**Commit:** `feat(ui): type in the boxes and arrows of a flowchart`

## Task 16: nothing jumps

**Files:** new `crates/ui/src/page/diagram/hold.rs` and tests; `changes.rs`, `page/diagram/draw.rs`.

```rust
/// Where the selected box was on the screen before an edit. `row` is the left upper corner of the drawing.
pub(super) struct Hold { name_at: [f32; 2], row: [f32; 2] }
/// How to bring a box back: what the page scrolls, what the diagram scrolls, and what is left as a shift.
pub(super) struct Moves { pub(super) down: f32, pub(super) across: f32, pub(super) shift: f32 }
pub(super) fn moves(was: [f32; 2], is: [f32; 2], free: Free) -> Moves;
/// How far the diagram can scroll to each side, or how much room is beside it.
pub(super) enum Free { Scrolls { left: f32, right: f32 }, Room { left: f32, right: f32 } }
```

- Held is the upper left corner of the selected box, from the last frame with the old picture to the first with the new
  one. For an arrow it is the left end of its text, or the middle of its line. After a delete it is the nearest box
  left.
- In height the page scrolls. In width a diagram that scrolls does so, and another is shifted within its free room. The
  rest stays as movement.
- The shift is a margin. It is kept for the open diagram, and goes back to nothing when the caret leaves it. No offset
  for single frames is needed.
- Undo gives the field the keyboard again (`TextEdit::focused`), which it lost in the trial.
- A change on disk holds nothing.

**Tests:** `what_moves`: a table for `moves` with room on both sides, on none, and a scroll at its end. `the_box_stays`
(spec test 7): in the middle of a document, for 30 keys in each box of five charts and, from stage 4 on, for each
action: less than 1 point in height in each frame. At the top of the document the page is at 0 and the box moves, as the
spec says. `the_shift_goes_back`. In width, over the usual charts, half of the edits leave 0 points.

**Commit:** `feat(ui): hold the selected box in its place`

## Task 17: clipboard, undo, disk and screen readers

**Files:** `crates/ui/src/page/diagram/typing.rs`, `page/held.rs`, `undo.rs`, `files.rs`, `page/menu.rs`; new
`page/diagram/names.rs`; the catalogs; tests.

```rust
// page/diagram/names.rs
/// "Flowchart, 4 boxes, 4 arrows".
pub(super) fn chart_name(chart: &Chart, localizer: &Localizer) -> String;
/// The name and the description of a part.
pub(super) fn part_name(chart: &Chart, part: ChartPart, localizer: &Localizer) -> [String; 2];
```

- **Copy and cut** on a part act on its whole text, and **paste** goes to the end of it. **Paste and the
  Cut of the menu** come through `replace_selected` and `delete_selected`, not through `take_edit`. For a part these
  change the text of the field and call `act`, and `edited` gives `None`, so that no other way is left. The menu asks
  the field, not `ends`, whether there is something to cut. Cut and paste open the text with the caret at its end. Line
  breaks are copied as such, and those of a pasted text become `\n`: Windows has CRLF on the clipboard.
  A text of only blanks counts as none: nothing goes to the clipboard. `on_input_copy` cannot say that, since Rune then
  copies the blanks by itself, so `take_key` takes the key. Where no text is taken, or without plain text on the
  clipboard, paste does nothing.
- **A long paste:** `on_input_paste` asks first. If the text, with the blanks at its ends, and the code are over 32 KB
  together, or a line is over 1,000 bytes, it is refused before the field has it.
- **Undo and Redo:** `Held` has the part, whether its text is open, and the text of the field.

| The step was | After Undo or Redo |
|---|---|
| In the text that is open | It stays open. The caret is where it was, or at the end if the edit had replaced all of it |
| Another one in this diagram | Its part is selected if it is there, else the nearest box, else the diagram |
| Elsewhere | The caret goes there: onto a diagram, not into it |

- **A change on disk** keeps the selection and the open text if the box is there by its name, or the arrow by its number
  and its ends. Else the caret is on the diagram. What waits in the field stays. `reload_shown` makes a new `Page` with
  new ids today, and gives it the caret only: now it gives it the part and the text of the field too. The part is looked
  for in the diagram at the caret.
- **Names:** the group is "Flowchart, 4 boxes, 4 arrows", and with the caret on it "Enter edits it." A box is the text
  field "Box Ready?" with "2 of 4. Arrows to Go, Wait." An arrow is "Arrow Ready? to Wait". A box without a text has its
  name in the code. Each refusal is announced.
- The right-click menu has Cut and Copy for a part with a text, and Paste for one that takes a text.

**Tests:** `copy_cut_and_paste_on_a_part`: `One<br>two` copies two lines; cut leaves `A[" "]`, open, and Backspace then
does nothing; a second cut, and a copy of `A[" "]`, leave the clipboard; `One`, CRLF, `two` pasted gives
`A[One<br>two]`; paste on `A --> B`, on the arrow, gives its text; a picture on the clipboard changes nothing. Each by
the keys and by the menu, with the bytes outside the block the same. `a_paste_of_megabytes` is refused in less than 16
ms, also when it is all spaces. `undo_and_redo_in_a_diagram`, one row for each case above, each both ways.
`cut_and_typing_are_two_steps`. `a_change_on_disk`, with the box there, gone, and with another arrow before the selected
one. `what_a_screen_reader_gets`, as the tree of Rune, in all four languages, with 1 box and with 0 arrows.

**Commit:** `feat(ui): copy, undo and name the parts of a flowchart`

## Task 18: random keys in texts

**Files:** `crates/ui/src/page/diagram/random_tests.rs`, `measure/diagrams.rs`, `crates/ui/examples/measure.rs`; docs.

- The random test of task 6 also goes into diagrams: Enter, Tab, Escape, arrow keys, letters, `"`, `|`, `` ` ``, `\`,
  `]`, Shift+Enter, Backspace held down, cut, paste, Undo, clicks on parts, a change of theme, a change on disk. After
  each: no panic, the chart of the page is that of its text, the focus is in the field of the part, no code shows, and
  the bytes outside the diagram are the same. Undoing all gives the first bytes.
- `selecting_all_parts_changes_nothing`: each part of each chart of the fixtures is selected, opened and left (the rest
  of spec test 1).
- **Measures** (spec tests 9 and 10): `--edit-diagram`: 60 letters into a box in charts of 5, 50 and 150 boxes, alone
  and in the middle of `stress-20k.md`: the time of a key with its frame, and the frames until the picture is there.
  Memory after 100 and 1,000 keys. Frames that a selected diagram asks for when nobody types.

**Commit:** `test(ui): press random keys in the texts of flowcharts`, then the docs of the stage.

# Stage 4: boxes and arrows

## Task 19: new boxes and arrows in the code

**Files:** new `crates/markdown/src/flowchart/edit/insert.rs`, `flowchart/edit/numbers.rs`; `flowchart/edit.rs`,
`flowchart/edit/wanted.rs`, tests.

```rust
/// `NewFrom` is a box "New" with an arrow to it, `NewAlone` one without.
pub enum Action { /* … */ Connect { from: u32, to: u32 }, NewFrom(u32), NewAlone }
/// A name that no word of the code is.
pub(super) fn free_name(code: &str, chart: &Chart) -> String;
/// The changes to each `linkStyle` when arrow `order[i]` is number `i` now. `None` is a new one.
pub(super) fn count_again(chart: &Chart, order: &[Option<u32>]) -> Vec<CodeChange>;
```

- **Where:** `NewFrom` after the last statement of the subgraph that its box is in. `NewAlone` and `Connect` after the
  last statement outside all subgraphs, of any kind, or behind the header, but never behind a `subgraph` line. A
  statement that is not understood counts as one too.
- On a line of its own with the indent of the statement before it. Behind the header it has that of the first
  statement, or four spaces if there is none. If more code follows on that line, it goes there after a `; `.
- **A `direction` line** outside all subgraphs counts for the engine only before the first arrow. An arrow in a subgraph
  above it would take it away. Then `NewFrom` writes the box alone in the subgraph, and the arrow after the last
  statement outside: `subgraph s⏎A⏎end⏎direction LR` with one from A is `subgraph s⏎A⏎B[New]⏎end⏎direction LR⏎A --> B`.
- What is wanted is compared without the order of boxes and arrows, and ends of arrows by the names of the boxes. A box
  that stands for an empty subgraph is not compared, since it goes when that gets a box.
- **Names:** the next free capital if all names are capitals, also with no name at all. Then `n1`, `n2` and so on. Never
  a word of the code, nor a word of Mermaid such as `end`.
- `Counted` if a line is not understood and there is a `linkStyle` with a number, for `Connect` and `NewFrom`.
- **What only Mermaid refuses** is counted in `edit/faults.rs`, and no edit may bring more of it:
  - a box whose name ends in the word `call`, `click` or `href` with a blank or nothing behind it
  - an arrow from a subgraph to itself. Mermaid 11 draws no chart with one if the subgraph is empty, and when it is empty
    has too many cases: names in quotes, names with a blank behind them, boxes in several subgraphs. So a chart that has
    one is not edited at all ([known issue 230](../known-issues.md)).
  - the first arrow, if a box or a subgraph has a name such as `constructor` or `toString`. Mermaid 11 draws nearly no
    chart with both.
- **Tags:** in one, Mermaid makes each `="a"` a `='a'`, and one can be open over many lines. So Mermaid also has to do that
  with the same quote marks as before, and with no new one but in a tag that is new too. Those in comments do not count.
- **A `linkStyle` number that no arrow has** stays, unless the new arrow would get it and so its style. Then it goes one
  up. `Meaning` compares the style of each arrow, so a test sees it.

**Tests:** `new_statements`, all in `graph TD` but where it says otherwise:

| Before | Action | After |
|---|---|---|
| `A --> B⏎A --> C` | B to C | `A --> B⏎A --> C⏎B --> C` |
| `A --> B` | A to A | `A --> B⏎A --> A` |
| `    A --> B` | From B | `    A --> B⏎    B --> C[New]` |
| `subgraph s⏎A --> B⏎end⏎A --> C⏎linkStyle 1 x` | From B | `subgraph s⏎A --> B⏎B --> D[New]⏎end⏎A --> C⏎linkStyle 2 x` |
| `A --> B⏎linkStyle 1 x`; the same with 5 | A to A | `A --> B⏎linkStyle 2 x⏎A --> A`; 5 stays |
| `subgraph s⏎A --> B⏎end` | A to B | `subgraph s⏎A --> B⏎end⏎A --> B` |
| `A --> B⏎classDef hot fill:red` | B to A | `A --> B⏎classDef hot fill:red⏎B --> A` |
| `graph TD; A-->B; subgraph s; C-->D; end` | From D | `graph TD; A-->B; subgraph s; C-->D; D --> E[New]; end` |
| `subgraph s⏎A`, without `end` | Alone | `B[New]⏎subgraph s⏎A` |
| `flowchart TD` | Alone | `flowchart TD⏎    A[New]` |
| `start1 --> n1` | From `n1` | `start1 --> n1⏎n1 --> n2[New]` |
| `A[see B]` | From A | `A[see B]⏎A --> C[New]` |
| `a.b --> c⏎A --> B⏎linkStyle 0 x` | B to A | `Counted` |
| 400 items | Alone | `TooLarge` |

The random tests get the three actions, in `tests/flowchart_parts_random.rs` and in those that compare with the engine.

**Commit:** `feat(markdown): add boxes and arrows to a flowchart`

## Task 20: delete in the code

**Files:** new `crates/markdown/src/flowchart/edit/cut.rs` (what stays of a chain), `edit/cut/needed.rs` (which boxes need a
line of their own) and `edit/delete.rs` (all else that goes); `flowchart/edit.rs`, `flowchart/edit/wanted.rs`, tests.

```rust
pub enum Action { /* … */ Delete(ChartPart) }
/// A part of a statement: its groups of boxes with what stays of each, and the links between them.
pub(super) struct Part { /* … */ }
/// What stays of some statements, by their numbers.
pub(super) type Stays<'a> = Vec<(u32, Vec<Part<'a>>)>;
/// The ways to take a box or an arrow out, the best first.
pub(super) fn without_box<'a>(code: &str, chart: &'a Chart, own: &ChartBox) -> Vec<Stays<'a>>;
pub(super) fn without_arrow<'a>(code: &str, chart: &'a Chart, own: &Arrow) -> Vec<Stays<'a>>;
/// The changes that leave these parts of a statement. All that stays keeps its bytes.
pub(super) fn left_of(…) -> Vec<CodeChange>;
```

- A box that would be lost gets a line of its own. Lost is one whose only mention is in what goes, or whose text, shape
  or subgraph is in no other: that is told from the mentions in the chart, without reading again. A subgraph needs none,
  but for a class, as in `s:::hot`, and where it is named within another subgraph: Mermaid puts it into that one. It
  needs one too if a `class` or `click` line above its `end` would be the first to name it: Mermaid leaves that out. So
  it does with one behind the `end` if a chain names the subgraph for the first time later.
- **Order:** the drawing goes by the order of the boxes and arrows. A way that keeps it goes before one that does not, so
  a box can get a line of its own for that too. It gets no second one that says no more: B out of `A --> B --> C` and
  `A -->|x| B` leaves `A⏎C`. Each line that is left is needed by the others, but rarely another choice would be a line
  shorter.
- **A `class` or `click` line** counts for Mermaid only if its box is named before it. So a box that would be named only
  behind it gets a line of its own too. A `style` makes the box itself, so it needs no name before it.
- **`@{ }`** changes only what is in it for Mermaid, so the marks that a box has before it stay too. In
  `A@{ } & B & A[One]`, B cannot be deleted: with the two side by side, Mermaid reads the `@{ }` last.
- **What is said of a subgraph** stays, also if the arrow or the box that goes has the same name. Mermaid makes a box for a
  subgraph too if a chain or a `style` names it, and shows only the classes that come behind it then. `ignored` in
  `faults.rs` counts the classes that do nothing. No edit may add one: a line with the name of the subgraph stays, or the
  edit is refused.
- **A name that is not clear:** if a box and an arrow have the same name, or the last box before a named arrow is in its list
  twice (`B & A & B e1@--> C`), nothing can be deleted in this chart. Mermaid takes some places of such a box for the arrow,
  and each rule for it had a case that it got wrong.
- **The name of an arrow in a list** is that of the last box before it and the first one behind it for Mermaid. It goes
  with that arrow, and with it what `e1@{ }`, `class` and `style` say of it. If two arrows have the same name, that is all
  said of the first one, and goes with it.
- **A `direction` line outside all subgraphs** counts only before the first arrow. If it would begin to count because the
  arrows before it are gone, it goes too.
- **Blanks** behind what goes at the end of a statement go too: Mermaid refuses `A@{ shape: docs } ;`.
- **Cuts that touch:** if whole lines above and below a blank line go, the upper ones go with the break before them, so that
  the blank line keeps its own quote marks and indent in the document.
- **An `&` between boxes that were not side by side** gets a blank on both sides: Mermaid needs it.
- `Unwritable` for the box that stands for an empty subgraph without arrows, which is nowhere in the code, and where
  the check of task 19 finds something that only Mermaid refuses.
- Whole statements go with their lines if nothing else is on them. Comments stay. `style`, `class` and `click` lose the
  name, or go when it was the only one. The `e1@{ }` of an arrow goes with it. `count_again` does the numbers.
- **The last box of a subgraph:** an arrow to the subgraph ends at a box with its name then (task 8). So what is wanted
  has this box in place of `End::Subgraph`. Else the check refuses each such edit.
- `Counted` as in task 19, for an arrow and for a box with one.

**Tests:** `what_goes`:

| Before | Deleted | After |
|---|---|---|
| `A --> B --> C⏎style B fill:#eee` | B | `A⏎C` |
| `A[One]` | A | nothing but the header |
| `A & B & C --> D⏎linkStyle 2 x` | B | `A & C --> D⏎linkStyle 1 x` |
| `A & B & C --> D⏎linkStyle 2 x` | B–D | `A & B & C⏎A --> D⏎C --> D⏎linkStyle 1 x` |
| `A --> B⏎class A,B hot⏎click B "u"` | B | `A⏎class A hot` |
| `A --> B⏎%% note⏎B --> C` | B | `A⏎%% note⏎C` |
| `graph TD; A --> B; B --> C` | B | `graph TD; A; C` |
| `A --> B --> C` | A–B | `A⏎B --> C` |
| `A --> B⏎B --> C` | A–B | `A⏎B --> C` |
| `A & B & C --> D` | B–D | `A & B & C⏎A --> D⏎C --> D` |
| `A e1@--> B⏎e1@{ animate: true }` | A–B | `A⏎B` |
| `A[One] --> B⏎linkStyle 0 x` | A–B | `A[One]⏎B` |
| `A --> s⏎subgraph s⏎B⏎end` | A–s | `A⏎subgraph s⏎B⏎end` |
| `A --> s⏎subgraph s⏎B⏎end` | B | `A --> s⏎subgraph s⏎end` |
| `a.b --> c⏎A --> B⏎linkStyle 0 x` | A–B | `Counted` |

`a_long_list_is_quick`: one arrow of a list of 180 is deleted with at most four readings, in less than 5 ms in release.
The random tests get the action, and delete a chart down to its last box.

**Commit:** `feat(markdown): delete boxes and arrows of a flowchart`

## Task 21: shape, kind, direction and one arrow of a list

**Files:** `crates/markdown/src/flowchart/edit.rs`, `flowchart/edit/cut.rs`, `flowchart/edit/wanted.rs`; new
`flowchart/edit/marks.rs` (shapes) and `flowchart/edit/arrow.rs` (texts and kinds of arrows); tests.

```rust
pub enum Action { /* … */ Shape(u32, Offered), Kind(u32, ArrowKind), Direction(Direction) }
/// The shapes that the editor offers.
pub enum Offered { Rectangle, Rounded, Pill, Diamond, Circle, Hexagon, Cylinder, Slanted }
impl Offered { pub const ALL: [Self; 8]; pub fn of(shape: &Shape) -> Option<Self>; }
/// The statement as several, in which this arrow has the link that `changes` make of the one it shares.
pub(super) fn with_own_link<'a>(code: &str, chart: &'a Chart, own: &Arrow, changes: &[CodeChange]) -> Option<Stays<'a>>;
```

- Text and kind of an arrow whose link has several go through `with_own_link`. Task 9 left that out. The arrows keep their
  order. As a delete it is `Counted` beside a line that is not understood, and `Unwritable` where the name of an arrow is
  not clear.
- Only the marks change where the text reads the same between the new ones. `fits` in both files says which texts do: each
  sign and each two were tried at both ends and in the middle, in Mermaid 10.9.8, 11.12.2 and 12.2.0. One within an arrow
  that has a `.` or a `=` is written anew for another line, by the rules of task 9, and so is a text with brackets.
- **A long dotted arrow with a text** has it behind, as in `A -..->|yes| B`: the engine takes the first dots of
  `-. yes ..->` for a part of the text.
- **Heads:** Mermaid knows one at the start only with the same one at the end, so others are `Unwritable`. A letter that is a
  head gets a blank where it would touch a name.
- `@{ }` keeps its form and gets the name that Mermaid has for the shape: `rect`, `rounded`, `stadium`, `diam`, `circle`,
  `hex`, `cyl`, `lean-r`.
- **A `direction` line outside all subgraphs** counts for the engine, but Mermaid goes by the header. So `Direction`
  changes the header and each such line. `Down` is `TD` in the header and `TB` in a line, where older Mermaid does not
  know `TD`. Nothing is written where either stands already. A sign such as `>` in the header is a direction for Mermaid and
  goes, any other word there is a part of the chart.

**Tests:** `shapes`, `kinds`, `directions` and `one_arrow_of_a_list`, all in `graph TD`:

| Before | Action | After |
|---|---|---|
| `A[One]` | Diamond | `A{One}` |
| `A --> B` | Circle, of B | `A --> B((B))` |
| `A[(db)]` | Pill | `A([db])` |
| `A[/One/]` | Rectangle | `A[One]` |
| `A[a/b/]` | Slanted | `A[/"a/b/"/]` |
| `A[/"C:\P (x)"/]`; `A[a\]` | Rectangle; slanted | `A["C:\P (x)"]`; `A[/a\/]` |
| `A@{ shape: docs, label: "x" }` | Diamond | `A@{ shape: diam, label: "x" }` |
| `A@{ icon: "fa:x" }` | Any | `takes_shape` is no |
| `A --> B` | Dotted; thick | `A -.-> B`; `A ==> B` |
| `A --> B` | Both ends; none | `A <--> B`; `A --- B` |
| `A -- yes --> B` | Dotted | `A -. yes .-> B` |
| `A -- v1.2 --> B`; `A -- a=b --> B` | Dotted; thick | `A -. "v1.2" .-> B`; `A == "a=b" ==> B` |
| `A --o B` | Thick, its end as it is | `A ==o B` |
| `A ---> B` | Dotted | `A -..-> B` |
| `A -- yes ---> B` | Dotted | `A -..->\|yes\| B` |
| `A & B --> C` | Dotted, of A–C | `A & B⏎A -.-> C⏎B --> C` |
| `A & B --> C` | Text `yes`, of B–C | `A & B⏎A --> C⏎B -->\|yes\| C` |
| `A & B --> C⏎linkStyle 1 x` | Text `yes`, of A–C | `A & B⏎A -->\|yes\| C⏎B --> C⏎linkStyle 1 x` |
| `graph TD`; `graph TD;`; `graph` | Right | `graph LR`; `graph LR;`; `graph LR` |
| `graph TD⏎direction RL⏎A` | Right; down | `graph LR⏎direction LR⏎A`; `graph TD⏎direction TB⏎A` |

With all actions in, the random test runs once by hand over 100,000 charts. Refused may be only texts in backticks or
with `%%{`, broken code, and `Counted`. Then 10,000 of the results go through Mermaid itself, in a browser and by hand,
each with its code before. None may be an error where that was none.

**Commit:** `feat(markdown): change shape, kind and direction in a flowchart`

## Task 22: the handle, and pulling an arrow

**Files:** new `crates/ui/src/page/diagram/connect.rs`, tests; `page/diagram/find.rs`, `page/diagram/draw.rs`,
`page/mouse.rs`; `crates/core/src/history.rs` (`StepKind::Connect`), `undo/buttons.rs`; the catalogs.

```rust
// page/diagram/find.rs
/// The side to which the chart runs as it is drawn.
pub(super) fn runs(places: &Places, chart: &Chart) -> Side;
/// The handle of a box, in points of the screen.
pub(super) fn handle(rect: [f32; 4], side: Side) -> [f32; 4];
// page/diagram/connect.rs
/// An arrow that is not dropped yet.
pub(super) struct Pull { from: Box<str>, by: By, /** The name of the box it would go to. */ over: Option<Box<str>> }
pub(super) enum By { /** The pointer, at this point of the drawing. */ Pointer([f32; 2]), Keys }
pub(super) enum Dropped { On(u32), Empty, Outside }
```

- `runs`: each arrow between two boxes counts one for where its end is in height, and one for where it is in width. Two
  in opposite directions cancel each other out, since the boxes behind one spread to both sides. The larger sum wins. If
  they are equal it is the direction of the code.
- The handle is a circle with a plus sign in the accent color, on the middle of that side. It is on the selected box
  only, and not while a text is open.
- **A press** on it begins a `Pull`, and the arrow is made on the release. Less than 3 points is a click (task 23). The
  second press of a double-click goes to the box. The handle goes before boxes, texts and lines.
- **While pulling,** a line goes from the box to the pointer in each frame, and the box under the pointer has a thicker
  frame with a second line, so it is told by its form too. At the edge it scrolls, as a drag of text does. Escape, a
  change on disk, a change of mode and a lost window end it, and make nothing.
- **Dropped** on a box: `Action::Connect`, as the step `Connect`, and the new arrow is selected. "Connected Ready? with
  Go." is announced. Outside the frame of the diagram: nothing. On an empty place: task 23. `Counted` has the note
  "Arrows cannot be added or deleted while a line of this diagram is not understood."

**Tests:** `where_the_chart_runs`: `TD`, `LR`, `BT`, `RL`, a wide `LR` chart that the engine turns, one with an arrow
back, one without arrows. `the_handle_covers_a_quarter_at_most`, for boxes from 10 × 10 to 300 × 100 points at 50 %.
`a_pull_connects`: in each frame the line ends at the pointer within half a point, over a zoom of 300 %, in a wide
diagram that scrolls while it is pulled, onto its own box, twice onto the same. `what_ends_a_pull`, one row each, with
no byte changed. `a_double_click_on_a_box_opens_it`, on the spot where the handle comes. A drag that begins on the box
and not on the handle selects text over blocks as in task 5.

**Commit:** `feat(ui): pull an arrow from one box to another`

## Task 23: new boxes, and connecting with the keys

**Files:** new `crates/ui/src/page/diagram/actions.rs`, tests; `page/diagram/keys.rs`, `page/diagram/connect.rs`,
`page/keys.rs`; `crates/core/src/history.rs` (`StepKind::NewBox`), `undo/buttons.rs`; the catalogs.

```rust
// page/diagram/actions.rs
impl Page {
    /// Makes a box "New", with an arrow from `from` if there is one, and selects its text.
    pub(super) fn new_box(&mut self, doc: &mut Document, from: Option<u32>);
    pub(super) fn connect(&mut self, doc: &mut Document, from: u32, to: u32);
}
```

- A new connected box: a click on the handle, a pull dropped on an empty place, Ctrl+Enter with a box selected or its
  text open. Ctrl+Enter on the frame or on an arrow makes one alone.
- The box is not in the picture yet, so its field is at the handle until the picture comes. The box that it was made
  from is held in its place for that edit, and the new box from then on.
- It is one step, `NewBox`, and what is typed into it next is another. Ctrl+Enter held down makes one box. `take_key`
  swallows Enter with Ctrl today, before any place is asked, so a drawn block comes before that line.
- **With the keys:** the button Connect (task 25) starts a `Pull` with `By::Keys`. The arrow keys choose the box as in
  task 12, Enter connects, Escape ends it. With the mouse a click on a box connects, and one beside all boxes ends it.

**Tests:** `ways_to_a_new_box`, one row each, with the document after: from B in `A --> B` it is `B --> C[New]`, and
`Go` typed then gives `C[Go]`. `new_is_typed_over`, also with Japanese input. `undo_of_a_new_box`: the first Undo takes
the letters, the second the box, and B is selected. `connect_with_the_keys`: three boxes, all with keys alone.
`a_new_box_is_where_the_picture_has_it`: the field is at the handle, and on the box in the frame that has it.
`in_a_subgraph` it is in that one. `at_the_limit` the note shows and nothing is made.

**Commit:** `feat(ui): make new boxes in a flowchart`

## Task 24: delete a part

**Files:** `crates/ui/src/page/diagram/actions.rs`, `page/diagram/keys.rs`; `crates/core/src/history.rs`
(`StepKind::{DeleteBox, DeleteArrow}`), `undo/buttons.rs`; the catalogs; tests.

```rust
/// Deletes the selected part, and selects the nearest box that is left, or goes to the frame.
pub(super) fn delete_part(&mut self, doc: &mut Document);
```

- Backspace and Delete on a part whose text is not open. `nearest` is asked in the old picture, from the middle of the
  part, among the boxes that the new chart still has.
- A repeat does nothing: the rule of task 4 holds for `Where::Part` too while the text is closed. A press that deletes
  the last box leaves the caret on the frame, and only the next press deletes the block.
- "Deleted box Go." and "Deleted arrow Ready? to Go." are announced.

**Tests:** `a_press_deletes_one_part` (the rest of spec test 8): with `A --> B --> C`, Backspace on B and ten repeats
leave `A⏎C`, and the text of the next box is whole. `down_to_nothing`: each press takes one part, then the frame, then a
new press the block. `delete_in_an_open_text` takes letters, held down too. `an_arrow_goes_alone`, one of two with the
same ends too. `undo_selects_it_again`. The box that is left is held in its place.

**Commit:** `feat(ui): delete boxes and arrows of a flowchart`

## Task 25: the bar

**Files:** `crates/ui/src/page/bar.rs`, new `page/bar/buttons.rs`, tests; `page/diagram/actions.rs`, `page/menu.rs`,
`view.rs`, `icons.rs`; `crates/core/src/history.rs` (`StepKind::{BoxShape, ArrowKind, Direction}`), `undo/buttons.rs`;
the catalogs.

```rust
/// What the bar offers, in its order, for what is selected.
pub(super) enum BarCommand {
    Shape(Offered), Line(Line), Heads(Head, Head), Text, NewBox, Connect, Delete, Direction(Direction),
}
pub(super) fn commands_of(selected: Option<ChartPart>) -> &'static [Group];
pub(super) fn run(command: BarCommand, s: &mut State, tx: &mut Tx);
```

- **For a box:** Shape, Box, Connect, Delete. **For an arrow:** Kind, Text, Delete. **Else:** Box. Direction is always
  the last. It is there with the frame, with a part and with an open text. In a chart that is not edited there is only
  the note.
- Shape, Kind and Direction are lists, with a mark at what is so now. Kind has two groups: line, dotted, thick, and
  arrow at the end, at both ends, none. A round or crossed end has no mark, and stays when the line is changed. What a
  part does not take is greyed.
- Direction is "Top to bottom", "Left to right", "Bottom to top", "Right to left".
- **Place:** `bar::place` of task 12b. The strip follows a scroll in the same frame. A note has the line below the
  buttons. If the strip is wider than the page area, its buttons become one menu, as the toolbar does.
- **Focus:** a press leaves the keyboard in the field. F6 goes from the diagram to the first button, the arrow keys from
  one to the next, and Escape, F6 and each command go back. A command from the keyboard that opens a text goes into it.
- For screen readers it is a toolbar, "Flowchart". Each button has a name and a tooltip.
- The right-click menu has the same commands for the part under the pointer, which it selects first.

**Tests:** `what_the_bar_has`, for a box, a small box, an icon box, an arrow, `~~~|x|`, the frame, a chart that is not
edited. `each_command_runs`, by mouse and by keys alone, with the document after and one step each, and Undo with its
name in the list. `a_press_leaves_the_keyboard`: letters typed after it go to the same box. `f6_and_back`.
`the_bar_stays_in_the_page` at 1100 × 760, 480 × 640 and 360 × 420, for a diagram at the top, taller than the window,
and scrolled away. `no_click_goes_through` to a box under it. `the_menu_of_a_part`. The kind of one arrow of a list.

**Commit:** `feat(ui): add the bar of a flowchart`

## Task 26: the empty flowchart

**Files:** `crates/ui/src/diagrams/engine.rs`, `page/diagram/draw.rs`, `page/diagram/actions.rs`, `view/diagrams.rs`;
`crates/markdown/src/flowchart/edit.rs`; the catalogs; tests.

```rust
/// `NoBoxes`: a flowchart that has no box and no line that is not understood. `NoCode`: `Unread::Empty`.
pub(crate) enum Failure { /* … */ NoBoxes, NoCode }
/// What makes the first box of a block without a header, behind its comments.
pub fn first_box(code: &str) -> CodeChange;
```

- The thread tells them with the reader. Read mode shows what it shows today. In Edit mode they are a frame of 48 points
  with "Empty flowchart" or "Empty diagram" and a ⊕ in the middle. The caret can be on it. A click on ⊕, Ctrl+Enter and
  Box make the first box. In a block without code that is `flowchart TD⏎    A[New]`. The ⊕ is under the mouse layer, so
  it is found by its place, as the handle is. Enter does nothing, since there is no box to select.
- After the last box is deleted the caret is on this frame. With a line that is not understood, the frame has the
  reason. In both cases the last picture goes at once, against the rule of task 13: it has a box that is no more.
- A chart with only `classDef` lines or subgraphs without boxes is empty too.

**Tests:** `the_first_box`, one row each: a `mermaid` block without a line, with a blank line, with `%% note` alone and
with `flowchart LR` alone (which both stay above it), in a quote, in an item with CRLF, with `~~~`.
`delete_all_and_begin_again`. `read_mode_is_as_before`. `an_empty_one_with_a_line_that_is_not_understood`.

**Commit:** `feat(ui): begin an empty flowchart on the page`

## Task 27: random keys with all actions

**Files:** `crates/ui/src/page/diagram/random_tests.rs`, `measure/diagrams.rs`.

- The random test gets Ctrl+Enter, Backspace and Delete with repeats, F6 with the bar, pulls between random points, all
  commands of the bar, and the right-click menu. The checks are those of task 18, and: no repeat ever changed the
  document while no text was open.
- `the_keys_alone` (spec test 8): from an empty document with a `mermaid` block, the keys make the chart of the spec's
  picture (Start, Ready?, Go, Wait, with Yes and No), change each text, shape, kind and the direction, and delete all of
  it. The code after each step is in the test.
- `the_box_stays` of task 16 runs for all actions.
- **Measures:** a move while an arrow is pulled in a chart of 150 boxes and in 20,000 lines, and each action there.

**Commit:** `test(ui): press random keys with all actions of flowcharts`

## Task 28: look, measure and document

1. **Look at it without a window,** as pictures of the page from Rune's headless host, both themes, at 50, 100 and
   300 %: a box, an arrow and an open text selected, a pull, the bar above, below and at the upper edge, each note, an
   empty flowchart, a wide one, one in a quote in an item, one that cannot be drawn. Frame, handle and target have a
   contrast of 3:1 or more, which a test computes from the colors of the themes.
2. **By hand on Windows** (spec test 11), written down as done or not: Japanese input on a selected box, in an open text
   and in a new box; a dead key; Narrator through a chart of 4 boxes with the keys alone; both themes; a trackpad that
   scrolls over a wide diagram and over the bar; a held Backspace on a real keyboard; screens at 100 and 150 %. macOS
   and Linux if there is one at hand, else say so.
3. **On GitHub by hand:** a file with the results of all tables of tasks 9 and 19 to 21, since its version of Mermaid
   can be another than those tried. What it draws otherwise goes to known issues. There go already: a chart with
   `htmlLabels: false` shows signs such as `#quot;` and `#92;` as code in Mermaid 11 and 12; Mermaid styles texts such
   as `*a*` and `fa:fa-car`, which the engine shows as they are; and only the engine goes by a `direction` line outside
   all subgraphs.
4. **Measure in release,** three runs each, with `measure`, before and after:

| What | To hold |
|---|---|
| The two last [values from the spec](#rules-for-every-task) | The first at p95 |
| Reading, writing and checking an edit, 150 boxes | About 1 ms |
| Memory after 1,000 keys | That after 100 |
| Processor time with a diagram open and nothing typed | Only the blinking caret |
| A paste of 10 MB on a box | Refused in 16 ms |
| `stress-20k.md` in both modes: start, first frame, scroll, memory | Within the spread of the runs before |
| The release binary | Under 300 KB more. Else find out why |

5. **Documents:** `performance.md` with this table, `architecture.md` (the reader, the places, the second worker, the
   strip), `README.md`, the roadmap, the status of the specs. Known issues: 57 is softened, 55 is gone with F2, and new
   ones for a box that moves at the top of the document, a wide chart that turns while one types, and what step 3 found.

**Commit:** `docs: flowcharts can be edited in edit mode, with the measures`

## What could go wrong

- **Rune's tree changes** with an update. Then the update waits, or the places come from `labels()` alone, without
  outlines and lines.
- **The language field with very long code:** `mermaid` typed over 20,000 lines makes one field of them for a moment. If
  task 6 measures over 100 ms, the code below the language stays cut in pieces until the caret leaves.

## Not included

Insert flowchart (stage 5), subgraphs (stage 6), all other types, phones, and what the spec lists under "Not a goal".

## Each part of the spec and its task

| Section or test of the spec | Task |
|---|---|
| On the page: arrow keys, frame, Tab, Down at the end, typing on it | 4 |
| Enter, click, click beside | 12 |
| Backspace and Delete on it, from below, above and a row, held down | 2, 4, 5 |
| Copy, cut, a selection over blocks, commands, right-click menu | 2, 5, 12, 25 |
| Until the picture is there | 3 |
| The bar, its place and content, F6 | 12b, 25 |
| The handle, its side and size, room around the drawing | 3, 22 |
| Actions: select, leave, Ctrl+A | 12, 14 |
| Actions: change and end a text, line break | 14, 15 |
| Actions: connect, new connected box, new box alone | 22, 23 |
| Actions: shape, kind, direction | 21, 25 |
| Actions: delete, held down, nearest box | 20, 24 |
| Copy, cut and paste on a part | 17 |
| `A & B --> C`, `~~~`, shapes and kinds offered, small shapes | 8, 12, 21 |
| Nothing jumps | 7, 16 |
| Not understood, open lines, reader and engine differ, type not built yet | 8, 10, 11, 12b |
| Cannot be drawn | 3, 12b |
| Empty flowchart, empty diagram, last box deleted | 24, 26 |
| Fence without an end, language `mermaid` typed or taken out | 2, 3 |
| Subgraphs that are kept, arrows to them | 8, 19, 20 |
| How the source changes: texts; new; deleted; shape, kind, direction, one of a list | 9; 19; 20; 21 |
| Each edit is checked, limits, notes, the last picture at half strength | 9, 10, 13, 15 |
| Quotes, items, line endings, the two faults | F2, 1, 9 |
| Longer fences | F3. No edit of a flowchart needs them |
| Deleting the block | 2, 5 |
| Each key, what waits, composed text, saving | 15 |
| A very large diagram, only the last code waits | 13 |
| The picture is behind the code | 12, 14, 23 |
| Undo steps, after Undo and Redo, change on disk, change of mode | 5, 12, 15, 17, 23 |
| Errors | 11, 12, 12b, 13, 15 |
| Design: reading within 1 ms, four ways, long paste | 8, 9, 17, 20 |
| Limits, memory, nothing while idle | 8, 13, 18, 28 |
| Accessibility | 17, 22, 23, 24, 25, 28 |
| Texts in all four catalogs | Each task that has one; counts in 12b |
| Stage 2 corrects the other specs | 6 |
| Test 1, nothing changes by looking | 6, 18 |
| Test 2, random edits in documents | 9, 19, 20, 21 |
| Test 3, reader and engine agree. Test 4, places of all shapes | 10. 11 |
| Test 5, clicks at three zooms. Test 6, field over its box | 12. 14 |
| Test 7, the box stays | 16, 27 |
| Test 8, keys alone, no code, held keys | 4, 24, 27 |
| Test 9, times. Test 10, memory and idle | 18, 27, 28. 13, 18, 28 |
| Test 11, by hand | 7, 28 |
