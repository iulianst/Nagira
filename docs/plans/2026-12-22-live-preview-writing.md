# Plan: writing in live preview (stage 2)

Date: 2026-12-22. Spec: [live-preview editing](../specs/2026-12-22-live-preview-editing.md), stage 2.
Status: **proposed**.

**Goal:** the formatted page can be written in: click, type, compose, Enter, Backspace, Delete, Tab, arrows from block
to block, and save. Undo, a selection across blocks and the toolbar are later stages.

**How:** the rules live in `nagira-markdown`: each takes the text and a place, and returns one `Change` of a byte
range. `nagira-ui` draws a field per piece, turns what a field reports into a call of a rule, and applies the
`Change` to the document. Then the pieces around it are split again.

## Rules for every task

- Read mode and Source Edit look and work as before. Edit (WYSIWYG) stays greyed out in the app.
- Test first: write the tests, see them fail, then write the code.
- Each task ends with a reviewed diff, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings` and `cargo nextest run --workspace` clean, and one commit. Work on the branch `live-preview-writing`.
- Ranges are `ByteRange`s of the document's text without its BOM. No new dependencies.
- In the tests below `|` is the caret. Each example of a rule also runs with CRLF and lone CR in place of LF.
- Files stay under about 500 lines. `document.rs` is already over: task 1 moves its tests to their own file.

## Checked before planning

With throwaway prototypes, on random documents. The task that builds each part tests it again.

- **Edits at hidden marks.** 52,395 paragraphs of ordinary text dense with formatting, with a letter, a space and a full
  stop typed at every place, and characters deleted and replaced. Every one of 1,078,059 typed characters had
  a place among the marks that kept all formatting. For deleting one character, 83 % needed nothing more. The
  others need the steps of task 3, and about 3 % lose some format (see the next section). The prototype wrote marks
  again for a whole paragraph and left out paragraphs with links. The plan does it only at the edit, links included:
  **that is not tried yet**.
- **Splitting again after an edit.** The spec's rule (go back one whole top-level block, stop where a block started
  before) gave wrong pieces in 0.05 % of random edits. What a block is can depend on the lines just before it. With
  the rule of task 2 there was no wrong result in 2.9 million edits.
- **Stopping early.** The parser reads all blocks of the text it is given at once, so it has to be given less text.
  In growing windows, a letter typed in the 20k-line document costs 0.3 ms, 0.9 ms at most.
- **The worst case** is splitting everything: 9 ms for the 20k-line document, 26 ms for a list of 20,000 items.
- **Rune has what arrows and clicks need:** `Tx::input_at_visual_edge`, `Tx::input_caret`,
  `Tx::text_offset_on_edge_line` and `Tx::text_at_in`. Read in its source, not tried.

## Edits without a form that keeps the format

The spec asks for this list. In each, the characters are right and some format is lost, never more than needed:

| Edit | Example | Result |
|---|---|---|
| Punctuation at the end of formatted text meets a letter or digit | `**x.** b`, the space deleted | `**x**.b`: the full stop is no longer bold |
| The same at the start | `b *"x"*`, the space deleted | `b"*x*"`: the quotes are no longer italic |
| Formatted inline code meets a letter | `` **`x`** b ``, the space deleted | `` `x`b ``: the code is no longer bold |
| Two formatted texts meet and their marks run together | `**a *b*** *"x"*`, the space deleted | The format goes from one of the two, the second if that is enough |
| Two pieces of inline code meet | `` `x` `y` ``, the space deleted | One piece of code: `` `xy` `` |

Markdown reads `**x.**b` as plain text with four stars, so showing it as bold would not match the file.

## Decisions that change the spec

Task 1 writes them into it.

1. **Everything is split on the UI thread in stage 2.** The worker, and splitting only the mounted pieces of a long
   block, move to stage 6 with the other budgets. An ordinary keystroke does not need them. Until then a letter in
   a list of 20,000 items takes at least 26 ms, over the budget of 16 ms.
2. **The rule for splitting again** is the one in task 2.
3. **Old cuts are not kept.** A line added at the top of long code moves the later cuts. The focus follows the
   caret when that puts it in another piece.
4. **Marks an edit cannot keep:** the table above.
5. **Typing never adds a backslash.** Typed `*` is Markdown, as the spec says, so a letter typed between two stars
   that showed can format the text. Deleting does add one, where a star that showed would become a mark.
6. **Tab on an empty item adds a blank line above it.** Without it, `- a` over `  -` is a heading. A numbered item
   that is nested starts at 1, since another number cannot start a list under text.
7. **Backspace after a block without text:** a rule is deleted. After a table or code block nothing is deleted. The
   caret goes to the end of the code, or stays when it is a table. Delete before one does the same the other way.
8. **Deep lists indent at every level.** The limit of three came from Rune's block styles, which pieces do not need.
9. **A way to try it:** the feature `edit-mode` of `nagira-ui` and `nagira-desktop`, off by default, makes the mode
   available. It goes in stage 4.

Not in stage 2, and safe meanwhile: Ctrl+Z and Ctrl+Y do nothing in Edit mode until stage 3, because Rune's own
history would not reach the document. Dragging text does nothing until stage 4.

## Task 1: one change of the document

**Files:** create `crates/core/src/change.rs`, `crates/ui/src/document/tests.rs`; modify `crates/core/src/lib.rs`,
`crates/ui/src/document.rs`, the spec.

**Adds:**

```rust
// nagira-core
pub struct Change { pub range: ByteRange, pub text: String }
impl Change {
    /// The text with the change made, or `None` if the range is not in it or cuts a character.
    pub fn apply(&self, text: &str) -> Option<String>;
    /// Where `at` is after the change. A place inside the range goes to the end of the new text.
    pub fn moved(&self, at: u32) -> u32;
}
// nagira-ui
impl Document {
    /// Makes one change. New line breaks take the document's style. Returns the change as made.
    pub fn change(&mut self, change: Change) -> Option<Change>;
}
```

- [ ] Move the tests of `document.rs` to `document/tests.rs`, as a commit of its own:
  `refactor(ui): move the document's tests to their own file`.
- [ ] Tests in `change.rs`: `a_change_replaces_only_its_range`, `a_range_outside_the_text_is_refused`,
  `a_range_that_cuts_a_character_is_refused`, `places_move_with_the_text`: for `2..4` replaced by `xyz`, 1 stays 1,
  3 becomes 5 and 6 becomes 7.
- [ ] Tests in `document/tests.rs`: `a_change_takes_the_documents_line_breaks` (`\n` into a CRLF file gives `\r\n`),
  `a_change_never_cuts_a_crlf` (a range that starts or ends between `\r` and `\n` is refused),
  `a_change_marks_the_document_unsaved`, `a_change_is_one_undo_step_in_source_edit`.
- [ ] `Document::change` goes through `newline::restyle`, then `TextEdit::set_selection` and `insert`, so that Source
  Edit can undo it. Measure it at 20k lines: over 1 ms, find out why before going on.
- [ ] Write the decisions above into the spec.
- [ ] Commit: `feat(core): add a change of a byte range`

## Task 2: split again after a change

**Files:** create `crates/markdown/src/pieces/again.rs`, `crates/markdown/tests/again.rs`; modify `pieces.rs`,
`pieces/splitter.rs`, `crates/markdown/benches`.

**Adds:**

```rust
pub struct Split {
    pub pieces: Vec<Piece>,
    pub definitions: Definitions,
    /// Where splitting can start again: see the rule.
    restarts: Vec<u32>,
}
/// The pieces before the change that went, and how many came in their place.
pub struct Resplit { pub removed: Range<usize>, pub added: usize, pub definitions_changed: bool }
impl Split {
    /// Brings the pieces up to date with `text`, which `change` has just been made in.
    pub fn update(&mut self, text: &str, change: &Change) -> Resplit;
}
```

**The rule.** A top-level block is a restart when the line before it is blank and its own first line is indented by less
than four columns, tabs counted. The start of the text is one too.

1. Begin at the restart before the last one at or before the change.
2. Split from there to the second restart after the change. Stop at a restart that was one before, moved by the
   change, if it is not the last one in the window. If there is none, use a window four times as long, up to the
   end of the text.
3. Front matter is only looked for when beginning at 0.
4. If a piece that went or came is `Source`, link definitions may have changed: split the whole text.

`removed` and `added` leave out pieces at both ends that are the same but for being moved, so their fields stay.

- [ ] Tests in `pieces/tests.rs`:
  - `typing_in_a_paragraph_changes_one_piece`: of 100 paragraphs, `removed` has length 1 and `added` is 1.
  - `a_fence_typed_above_changes_everything_below`, and deleting it again gives the first split.
  - `a_line_after_a_list_is_read_with_the_list`: an edit in `123. a\n\n     b\n`.
  - `text_right_after_a_definition_is_read_with_it`: an edit in `[a]: x\n<b>\ntext\n`.
  - `dashes_in_the_middle_are_not_front_matter`, `front_matter_can_be_typed_at_the_top` and taken away again.
  - `a_changed_definition_is_reported`.
  - `a_text_can_become_empty_and_be_typed_in_again`.
- [ ] A property in `tests/again.rs` over the generator in `tests/common`: one to five `nested()` documents in a row,
  then six edits in a row, each replacing up to 30 bytes with one of the snippets `x`, a space, line breaks, `#`, `- `,
  `> `, a fence, `---`, `===`, four spaces, a tab, `<div>`, `<!--`, `-->`, `|`, `[a]: x`, `1. `, `*`, a backtick or
  nothing. After each, `update` equals a fresh `split`, definitions included. The fixture files too.
- [ ] Benchmarks: a letter in the middle of the 20k-line document stays under 1 ms.
- [ ] Commit: `feat(markdown): split only around a change`

## Task 3: text in and out beside hidden marks

**Files:** create `crates/markdown/src/edit.rs`, `edit/marks.rs`, `edit/tests.rs`, `crates/markdown/tests/edit.rs`.

**Adds:**

```rust
/// The place of an edit: the document, its pieces, and the piece edited.
pub struct Place<'a> { pub text: &'a str, pub split: &'a Split, pub piece: usize }
pub struct Edited { pub change: Change, pub caret: u32, pub formats: Formats }
/// Bold, italic and struck.
pub struct Formats { pub strong: bool, pub emphasis: bool, pub strikethrough: bool }

/// Puts `new` in place of `range`. `formats` is what the last edit left; without it the new text takes the
/// format of the character before it.
pub fn insert(at: Place<'_>, range: ByteRange, new: &str, formats: Option<Formats>) -> Edited;
/// Deletes the characters shown in `range`, and whole units it touches.
pub fn delete(at: Place<'_>, range: ByteRange) -> Edited;
```

`Place` in `pieces.rs` is renamed to `Part`, so that the name is free.

**The rule.** Try these in order and take the first in which the paragraph, parsed again, shows the wanted characters,
and each kept character has the format it had:

1. The plain edit, at each stop between the marks at the caret, the stop the spec names first. Marks left with nothing
   between them go.
2. With `_` marks at the edit written as `*`, which can open and close inside a word.
3. With the marks that touch the edit written again: spaces at the edge of formatted text go outside its marks, and
   marks close in the reverse of the order they open.
4. When deleting only: with a backslash before a shown mark that would become syntax.
5. With punctuation at the edge of formatted text left out of its marks.
6. With the format taken off the formatted text on one side of the edit, the second first, then on both.
7. Two pieces of code that meet become one.
8. The plain edit.

Two exceptions. Typed text may turn characters that showed into marks: that is typing Markdown. An edit that changes
what kind of block it is stands as it is. The change covers no more than the first to the last mark written again.

- [ ] Tests in `edit/tests.rs`, one per line:
  - `**ab|** c` + `x` → `**abx|** c`; `[a|](u)` + `x` → `[a](u)x|`; `` `a|` `` + `x` → `` `a`x| ``.
  - At the start of a line, `|**a**` + `x` → `**x|a**`.
  - `**a|**` + space → `**a** |`, and `x` with the formats it returned → `**a x|**`. Without them → `**a** x|`.
  - `**a|b**`, delete `b` → `**a|**`; delete `a` too → an empty text. `**a** |b` with the space deleted → `**a**b`.
  - `_a_ |b` with the space deleted → `*a*b`.
  - `**a b|**`, delete `b` → `**a** |`: the space stays and shows.
  - `*word|` + `*` → `*word*`. `2 * 3 |* 4` with the space before the second star deleted shows the same but for the
    space.
  - `a\*|b`, delete back → `ab`; `a&amp;|b` → `ab`; an image goes whole.
  - A soft break beside the caret: a letter goes before or after `\r\n> ` as a whole, and deleting takes all of it.
  - Each row of the table of edits without a form gives the result named there.
- [ ] A property in `tests/edit.rs`: the mix of formatted words, spaces, commas and brackets of the prototype, links
  included. Typing `x`, a space and `.` at each place, and deleting and replacing one to five characters. The shown
  characters are always the wanted ones, bytes outside the change are the same, and format is lost only in steps 5 to 8.
  Count each step: if any typed character needs steps 5 to 8, stop and look.
- [ ] Commit: `feat(markdown): edit beside hidden marks`

## Task 4: Enter, Backspace, Delete and Tab

**Files:** create `crates/markdown/src/edit/lines.rs`, `edit/lists.rs`, `edit/join.rs` and their tests.

**Adds,** all `pub fn name(at: Place<'_>, caret: u32) -> Option<Edited>`, where `None` means that nothing happens:
`enter`, `hard_break`, `backspace_at_start`, `delete_at_end`, `indent`, `outdent`. A caret in blank lines has no piece:
`enter_on_row` and `backspace_on_row` take the text, the `Split` and the caret.

- [ ] Tests, one per line. The new lines copy the prefix of the containers around them.

| Key | Before | After |
|---|---|---|
| Enter | `a\|b` | `a\n\n\|b` |
| Enter | `# a\|b` | `# a\n\n\|b` |
| Enter | `**a\|b**` | `**a**\n\n**\|b**` |
| Enter | `- a\|` | `- a\n- \|` |
| Enter | `9. a\|\n10. b` | `9. a\n10. \|\n10. b` |
| Enter | `- [x] a\|` | `- [x] a\n- [ ] \|` |
| Enter | `- a\|\n\n- b` | `- a\n\n- \|\n\n- b` |
| Enter | `> a\|` | `> a\n>\n> \|` |
| Enter | `- a\n- \|` | `- a\n\n\|` |
| Enter | `- a\n  - \|` | `- a\n- \|` |
| Enter | `> a\n>\n> \|` | `> a\n\n\|` |
| Enter | a line of code in a quote | the next line starts with the quote's prefix |
| Shift+Enter | `a\|b` | `a\\\n\|b`, or two spaces where the nearest hard break has them |
| Backspace | `# \|a` and `\|a\n===` | `\|a` |
| Backspace | `- a\n- \|b\n- c` | `- a\n\n\|b\n\n- c`, then `- a\|b\n- c` or the same with a blank line |
| Backspace | `- a\n  - \|b` | `- a\n\n  \|b` |
| Backspace | `> \|a\n> b` | `\|a\nb` |
| Backspace | `a\n\n\|b` | `a\|b` |
| Backspace | `a\n\n---\n\n\|b` | `a\n\n\|b` |
| Delete | `a\|\n\n- b` | `a\|b` |
| Tab | `- a\n- b\|` | `- a\n  - b\|` |
| Tab | `1. a\n2. b\|` | `1. a\n   1. b\|` |
| Tab | `- a\n- \|` | `- a\n\n  - \|` |
| Tab | `- a\|` and a paragraph | nothing |
| Shift+Tab | `- a\n  - b\|\n    - c` | `- a\n- b\|\n  - c` |
| Tab | code | four spaces at the start of the line, or a tab where the code has tabs |

- [ ] A property over `nested()`: each key at each place it applies to. The characters shown before are shown after, in
  the same order (Tab and Shift+Tab: exactly the same). Bytes outside the change are the same. The caret is on a
  character boundary and never inside a CRLF. A second document put before and after does not change what
  happens.
- [ ] A change can touch several lines (Tab with nested items). It is then one range from the first to the last,
  and only prefixes differ inside it.
- [ ] Commit: `feat(markdown): add the rules for Enter, Backspace, Delete and Tab`

## Task 5: the page

**Files:** create `crates/ui/src/page.rs` (state), `page/draw.rs`, `page/tests.rs`; modify `lib.rs`, `mode.rs`,
`view.rs`, `view/items.rs`, the `Cargo.toml` of both crates.

**Adds:**

```rust
/// Keys the field of a piece for as long as the piece is only moved or edited.
pub(crate) struct BlockId(u64);
pub(crate) struct Page {
    split: Split,
    ids: Vec<BlockId>,
    /// The piece or empty row with the caret, and its field.
    active: Option<Active>,
    revision: u64,
}
impl Page {
    pub fn new(text: &str) -> Self;
    /// After a change of the document: splits again and puts the caret at `caret`.
    pub fn update(&mut self, text: &str, change: &Change, caret: u32);
    pub fn set_caret(&mut self, text: &str, caret: u32);
    pub fn caret(&self) -> Option<u32>;
}
```

- [ ] **Try first,** in a test that stays: a page of read-only fields built while drawing, with only the active one in
  the state. A click has to reach the page's own handler and place the caret through `Tx::text_at_in`, and the
  focus has to go to the field that becomes writable. If Rune needs the `TextEdit` of each field, keep those of the
  mounted pieces in the state, as the trial did.
- [ ] Tests in `page/tests.rs`, headless, with the mode set from the test:
  - `edit_mode_is_still_greyed_out`, without the feature.
  - `the_page_shows_no_syntax`: for each kind of block, the texts drawn are those of Read mode.
  - `a_click_puts_the_caret_under_the_pointer`: in a heading, a nested item, after a hidden mark and in the second line
    of a wrapped paragraph. A click between two blocks goes to the nearest.
  - `moving_the_caret_moves_nothing`: all element rectangles are the same with the caret in each block.
  - `an_id_stays_with_its_piece`: when typing in a block above, and when a block above goes.
  - `only_blocks_near_the_view_are_built`, in the 20k-line document, and no blank space at the bottom after a scroll.
  - `an_empty_document_has_a_row_to_write_in`, also with only blank lines.
  - `a_click_on_a_task_box_checks_it`: `[ ]` becomes `[x]` and back, one byte changes, the caret stays.
- [ ] Draw a piece as Read mode draws its row, with the same fonts, gaps, indents and cards, sharing the code in
  `view/items.rs`. The marker of an item is a text of its own before the field. A cut code block is one card over its
  pieces. A table goes through `parse` and `items`. An image shows its `alt`, as in Read mode.
- [ ] Going to Edit mode builds the page, with the caret where Source Edit had it. Going from it gives the caret back.
- [ ] Commit: `feat(ui): draw the page of Edit mode`

## Task 6: typing, input methods and save

**Files:** create `crates/ui/src/page/input.rs`, `page/reading.rs`, and their tests; modify `edits.rs`, `lib.rs`.

**Adds:** `reading.rs` turns what a field holds after an edit into a range of the document and new text:
`fn edit_of(shown: &Field, new: &str, caret: usize) -> Option<(Range<usize>, String)>`. It starts from `edit_between`
and `whole_breaks` in `spikes/edit-trial/src/wrapped.rs`. The spike stays as it is.

- [ ] Tests:
  - `edit_of`: a space typed before and after a shown line break; one of two equal letters deleted; a letter of several
    bytes; a selection that starts inside a unit.
  - `typing_changes_only_its_bytes`, in a heading, item, quote, code and wrapped paragraph, with CRLF and a BOM.
  - `typing_markdown_formats_it`: `**a**`, `# ` and `- ` typed key by key. The caret and the focus stay.
  - `a_space_after_bold_then_a_letter_stays_bold`, and moving the caret between them forgets it.
  - `a_composition_is_one_change`: nothing is written or split until it is committed, also at the start of a block and
    in an empty row.
  - `saving_commits_a_composition_first`, and a mode change, a click elsewhere, opening another file and closing the
    window too. The text is written once.
  - `copy_gives_the_source` of a selection in one block: `**a**` for a selected bold `a`. `cut_takes_what_it_copies`,
    `paste_takes_the_documents_line_breaks`.
  - `undo_keys_do_nothing`, `text_dragged_in_a_field_stays`, `text_set_by_an_assistive_tool_is_one_change`.
  - `a_reload_from_disk_keeps_the_caret_near`.
- [ ] After each change the active field is given its new `Field`. During a composition nothing touches it.
- [ ] A commit from code follows the spec: `Tx::blur`, go on when the field reports the loss of focus, then give it
  back.
- [ ] Commit: `feat(ui): write in Edit mode`

## Task 7: keys between and at the edges of blocks

**Files:** create `crates/ui/src/page/keys.rs` and its tests; modify `lib.rs`.

- [ ] Tests:
  - `right_goes_through_the_whole_document`: from the start, pressing Right until nothing changes visits each shown
    character once and changes no byte. Left the same way back. Over every round-trip file.
  - `down_keeps_the_column` across paragraphs, a heading, code, and past a table, a rule and an image; Up too. A short
    line between two long ones does not lose the column.
  - `arrows_do_nothing_at_the_ends`, and at the end of a quote or code block they add no line.
  - `the_caret_scrolls_into_view` when it goes to a block out of view, and when typing after scrolling away.
  - `tab_never_moves_the_focus`, in each kind of block.
  - Enter, Shift+Enter, Backspace, Delete, Tab and Shift+Tab each reach the rule of task 4: one test per key.
  - `an_empty_row_goes_when_the_caret_leaves`, and the text stays.
  - During a composition every key goes to the field.
- [ ] A table, rule or image alone in its piece has no field. The arrows go past it.
- [ ] Commit: `feat(ui): move and edit across blocks`

## Task 8: check it as a whole

**Files:** `crates/ui/src/page/tests.rs`, `crates/ui/src/measure.rs`, the spec, `docs/performance.md`.

- [ ] `every_file_opened_and_written_is_the_same`: each round-trip file, opened in Edit mode, the caret moved through
  it, and the write forced.
- [ ] A property: 30 random keys and clicks in a `nested()` document, headless. After each, the page's pieces are those
  of a fresh split, the caret is in the active field, and bytes far from the edit are the same. No panic.
- [ ] `measure` gets Edit mode at 20k lines: first frame, scroll, idle frame, a letter typed in the middle, a fence
  typed at the top, and a letter in the list of 20,000 items. Write the numbers down. Only what is over a budget and not
  named in decision 1 has to be fixed here.
- [ ] Measure Read mode before and after: no change.
- [ ] Build with `edit-mode` and try it by hand: write a page with each kind of block. Give the person the program to
  try.
- [ ] `cargo deny check`, `cargo machete`, a fresh review of the whole branch, and stage 2 marked done in the spec.
- [ ] Commit: `test(ui): check Edit mode as a whole`

## Inputs to look at in review

1. A link inside bold, bold inside a link, and code in both, with an edit at each edge: task 3.
2. A wrapped paragraph in a quote in an item, with CRLF: typing, Enter and Backspace in its second line: tasks 3 and 4.
3. Typing fast while the block changes kind, such as `1. ` and then text: no key is lost: task 6.
4. Emoji of several code points and right-to-left text at an edge of bold: tasks 3 and 7.
5. A file reloaded from disk, or a zoom, during a composition: task 6.

Each gets a test in the task named.

## Left for later stages

- Stage 3: undo and redo. Each `Change` as made is what its history will hold.
- Stage 4: a selection across blocks, dragging text, a check with a real input method, and the mode made available.
- Stage 5: the toolbar, the context menu, and the format commands. `Formats` is what they will set.
- Stage 6: the worker and long blocks, if the measurements of task 8 ask for them.
