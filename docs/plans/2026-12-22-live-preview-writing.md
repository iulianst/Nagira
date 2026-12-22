# Plan: writing in live preview (stage 2)

Date: 2026-12-22. Spec: [live-preview editing](../specs/2026-12-22-live-preview-editing.md), stage 2.
Status: **proposed**.

**Goal:** the formatted page can be written in: click, type, compose, Enter, Backspace, Delete, Tab, arrows from block
to block, and save. Undo, a selection across blocks and the toolbar are later stages.

**How:** the rules live in `nagira-markdown`: each takes the text and a place, and returns one `Replacement` of a byte
range. `nagira-ui` draws a field per piece, turns what a field reports into a call of a rule, and applies the
`Replacement` to the document. Then the pieces around it are split again.

## Rules for every task

- Read mode and Source Edit look and work as before. Edit (WYSIWYG) stays greyed out in the app.
- Test first: write the tests, see them fail, then write the code.
- Each task ends with a reviewed diff, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings` and `cargo nextest run --workspace` clean, and one commit. Work on the branch `live-preview-writing`.
- Ranges are `ByteRange`s of the document's text without its BOM. No new dependencies.
- In the tests below `|` is the caret. Each example of a rule also runs with CRLF, lone CR and mixed
  endings in place of LF. In mixed endings, every line break the example does not add keeps its bytes.
- Files stay under about 500 lines. `document.rs` is already over: task 1 moves its tests to their own file.

## Checked before planning

With throwaway prototypes, on random documents. The task that builds each part tests it again.

- **Edits at hidden marks.** The rule of task 3, on 31,941 paragraphs of ordinary text dense with formatting, links
  included: a letter, a space and a full stop at every place, and characters deleted and replaced.
  - Typing never took format off text that was there. 3 % of letters had to take the format of the text after them.
  - Of single deletions, 77 % needed nothing more, 18 % needed marks written again, and 4 % lost some format (next
    section). The prototype could not judge the last 1 %, such as a space at the edge of a link. Those seen were
    right, but for a line emptied between two breaks, which the rule now names. The property of task 3 has to cover
    them all.
  - A space at the start of a block, and one after a shown line break, were left out: Markdown cannot hold them.
  - A letter typed after bold and a space, 67,048 times: with step 2 as it is now, new marks
    beside the old ones came in 69. Those seen were beside links, where the prototype moved marks into or out of the
    link. The plan does not allow that.
  - Only plain paragraphs were tried, with LF.
  - The formats kept after a deletion were not tried. Text put in place of other text took the format of the first
    character replaced, as the rule now says.
- **Splitting again after an edit.** The spec's rule (go back one whole top-level block, stop where a block started
  before) gave wrong pieces in 0.05 % of random edits. What a block is can depend on the lines just before it. With
  the rule of task 2 there was no wrong result in 3.2 million edits, three quarters of them in text that starts like
  front matter.
  Only pieces were compared: point 4 of the rule, about link definitions, is not tried yet.
- **Stopping early.** The parser reads all blocks of the text it is given at once, so it has to be given less text.
  In growing windows, a letter typed in the 20k-line document costs 0.3 ms, 0.9 ms at most.
- **The worst case** is splitting everything: 9 ms for the 20k-line document, 26 ms for a list of 20,000 items.
- **Rune has what arrows and clicks need:** `Tx::input_at_visual_edge`, `Tx::input_caret`,
  `Tx::text_offset_on_edge_line` and `Tx::text_at_in`. Read in its source, not tried.

## Edits without a form that keeps the format

The spec asks for this list. The characters are right in all but the last, and as little format as possible is lost:

| Edit | Example | Result |
|---|---|---|
| Punctuation at the end of formatted text meets a letter or digit | `**x.** b`, the space deleted | `**x**.b`: the full stop is no longer bold |
| The same at the start | `b *"x"*`, the space deleted | `b"*x*"`: the quotes are no longer italic |
| Formatted inline code meets a letter | `` **`x`** b ``, the space deleted | `` `x`b ``: the code is no longer bold |
| Two formatted texts meet and their marks run together | `**a *b*** *"x"*`, the space deleted | The format goes from one of the two, the second if that is enough |
| Text in `_` meets a letter | `_a_ b`, the space deleted | `ab`: `_` cannot close inside a word, and is not changed to `*` |
| A letter before formatted punctuation | `x` typed before `*"a"*` after a space | `*x"a"*`: the letter is italic too |
| Punctuation at the end of bold that a letter follows | `.` typed in `**a\|**b` | `**a**.b`: the full stop is not bold |
| Two pieces of inline code meet | `` `x` `y` ``, the space deleted | One piece of code: `` `xy` `` |
| A star that showed becomes a mark | `2 * 3*4`, the space after the first star deleted | `2 *3*4`: the 3 is italic and the stars are hidden |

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
5. **An edit never swaps `_` and `*` and never adds a backslash.** The [fidelity rule](../round-trip-fidelity.md)
   forbids both. The last row of the table and the one about `_` are the price.
6. **Tab on an empty item adds a blank line above it.** Without it, `- a` over `  -` is a heading. A numbered item
   that is nested starts at 1, since another number cannot start a list under text.
7. **Backspace after a block without text:** a rule is deleted. After a table or code block nothing is deleted. The
   caret goes to the end of the code, or stays when it is a table. Delete before one does the same the other way. At the
   start of code or HTML, Backspace moves the caret to the end of the block above and deletes nothing. Between two
   pieces of one long block, both keys delete the line break, as inside a piece. Backspace
   in a code block without text deletes the block, fences included. A table can be deleted in stage 4, by selecting it.
8. **Deep lists indent at every level.** The limit of three came from Rune's block styles, which pieces do not need.
9. **Spaces Markdown cannot hold are not written:** at the start of a block, after a shown line break, and a second
   one before a shown line break, which would make it a hard break. The space that completes a marker, as in `# `, `- `
   and `- [ ] `, is written. A space that a deletion leaves at such a place goes too, and comes back with the
   text typed next. Left in an item, it would move what is nested in the item out of it.
10. **Enter in a link or inline code** ends it before the break and starts it again after, as for bold. In a heading,
    what follows the caret becomes a paragraph. An underline and closing `#`s stay with the heading.
11. **Shift+Enter** does nothing in a heading or inline code. At the end of a paragraph it always writes two spaces: a
    `\` there would show until something is typed after it.
12. **What is nested in an item goes out with it** when Backspace removes its marker, or Enter on the empty item.
13. **An item with only its marker on its first line** and a list or quote below it gets an `Empty` piece, so that the
    caret can be there. Read mode does not change.
14. **An item that changes level takes the kind of the list it comes to:** its bullet, or the next number. A task box
    stays.
15. **Typed text goes to the caret's place in the document,** also when that place is not shown: after a rule, an image,
    a table, a closing fence or an underline just typed. So `***` can go on as `***bold***`, `![x](u)` as text, and a
    line of a table can be finished. The caret is then in an empty row below the block, and Enter begins a paragraph
    there. A table's later rows are written in Source Edit.
16. **The language of a code block can be typed.** While the caret is on the line of an opening fence, the field shows
    what follows the fence, such as `rust`, and never the fence. Enter goes to the code.
17. **A row after the last block.** When the document ends in a table, rule, image, HTML or closed code, Down at its
    end, or a click below it, puts the caret in an empty row there. Nothing is written until text is typed. After open
    code there is no such row, since text there is code: typing the closing fence ends it.
18. **A way to try it:** the feature `edit-mode` of `nagira-ui` and `nagira-desktop`, off by default, makes the mode
    available. It goes in stage 4.

Not in stage 2, and safe meanwhile: Ctrl+Z and Ctrl+Y do nothing in Edit mode until stage 3, because Rune's own
history would not reach the document. Dragging text does nothing until stage 4.

## Task 1: one replacement in the document

**Files:** create `crates/core/src/replacement.rs`, `crates/ui/src/document/tests.rs`; modify
`crates/core/src/lib.rs`, `crates/ui/src/document.rs`, the spec.

**Adds:**

```rust
// nagira-core
pub struct Replacement { pub range: ByteRange, pub text: String }
impl Replacement {
    /// The text with the replacement made, or `None` if the range is not in it or cuts a character or a CRLF.
    pub fn apply(&self, text: &str) -> Option<String>;
    /// Where `at` is after it. A place at the start of the range stays there. One inside it, or where text is only
    /// put in, goes to the end of the new text.
    pub fn moved(&self, at: u32) -> u32;
    /// The same, but with no line break of `text` joined to another: a `\r` and a `\n` that would meet stay two.
    pub fn apart(self, text: &str) -> Self;
}
```

**Line endings.** Whoever makes a `Replacement` writes its line breaks: a new one takes the document's ending, and one
that was in the range is copied. `newline::restyle` is not used here. It would change the ending of a line whose prefix
changes, as with Tab over several lines.

- [ ] Move the tests of `document.rs` to `document/tests.rs`, as a commit of its own:
  `refactor(ui): move the document's tests to their own file`.
- [ ] Tests in `replacement.rs`: `only_the_range_is_replaced`, `a_range_outside_the_text_is_refused`,
  `a_range_that_cuts_a_character_or_a_crlf_is_refused`, `places_move_with_the_text`: for `2..4` replaced by `xyz`, 1
  stays 1, 2 stays 2, 3 becomes 5 and 6 becomes 7. For `2..2` replaced by `x`, 2 becomes 3. `line_breaks_stay_apart`:
  `b` deleted from `a\rb\nc` gives `a\r\n\nc`.
- [ ] Write the decisions above into the spec.
- [ ] Commit: `feat(core): add a replacement of a byte range`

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
    /// Brings the pieces up to date with `text`, which `made` has just been made in.
    pub fn update(&mut self, text: &str, made: &Replacement) -> Resplit;
}
```

**The rule.** A top-level block is a restart when the line before it is blank and its own first line is indented by less
than four columns, tabs counted. The start of the text is one too.

1. Begin at the restart before the last one at or before the change.
2. Split from there to the second restart after the change. Stop at a restart after the change that was one before,
   moved by it, if it is not the last one in the window. If there is none, use a window four times as long, up to the
   end of the text.
3. Front matter is only looked for when beginning at 0. If the text starts with `---` or `+++`, before or after the
   change, split the whole text, unless there is front matter and the change is after its end.
4. If a piece that the change touches, or that went or came, is `Source`, link definitions may have changed: split the
   whole text.

`removed` and `added` leave out pieces at both ends that are the same but for being moved, so their fields stay.

`Definitions` loses the `span` of each definition, which would be wrong after any edit above it, and gets `PartialEq`.

- [ ] Tests in `pieces/tests.rs`:
  - `an_item_with_only_a_nested_list_has_a_piece`: `- \n  - b` gives `Empty` and `b`; so does `- a\n-\n  - b` after `a`.
    `- - b` stays one piece. It is a commit of its own: `fix(markdown): give an item without text a piece`.
  - `open_code_ends_in_an_empty_line`: the content of "```\nx\n" is `x\n`, and with the prefix of a quote or item too.
    The same for HTML at the end of the text. A commit of its own: `fix(markdown): keep the last line of open code`.
  - `typing_in_a_paragraph_changes_one_piece`: of 100 paragraphs, `removed` has length 1 and `added` is 1.
  - `a_fence_typed_above_changes_everything_below`, and deleting it again gives the first split.
  - `a_line_after_a_list_is_read_with_the_list`: an edit in `123. a\n\n     b\n`.
  - `text_right_after_a_definition_is_read_with_it`: an edit in `[a]: x\n<b>\ntext\n`.
  - `dashes_in_the_middle_are_not_front_matter`, `front_matter_can_be_typed_at_the_top` and taken away again.
  - `front_matter_can_be_closed_far_from_its_start`: `---` typed as the last line of
    `---\nt: x\n\na\n\nb\n\nc\n\nd\n\n`; the same with `+++`, and in front matter of more than 64 lines.
  - `a_changed_definition_is_reported`, and one that only moved is not. One case changes only the address, `x` to `y`,
    so that the piece itself is equal.
  - `a_text_can_become_empty_and_be_typed_in_again`.
- [ ] A property in `tests/again.rs` over the generator in `tests/common`: one to five `nested()` documents in a row,
  in a quarter each after closed front matter, unclosed `---`, unclosed `+++` or nothing. Then six edits in a row, each
  replacing up to 30 bytes with one of the snippets `x`, a space, line breaks, `#`, `- `, `> `, a fence, `---`, `+++`,
  `===`, four spaces, a tab, `<div>`, `<!--`, `-->`, `|`, `[a]: x`, `1. `, `*`, a backtick or nothing. After each,
  `update` equals a fresh `split`, definitions included. The fixture files too.
- [ ] Benchmarks: a letter in the middle of the 20k-line document stays under 1 ms.
- [ ] Commit: `feat(markdown): split only around a change`

## Task 3: text in and out beside hidden marks

**Files:** create `crates/markdown/src/edit.rs`, `edit/marks.rs`, `edit/tests.rs`, `crates/markdown/tests/edit.rs`.

**Adds:**

```rust
/// The place of an edit: the document, its line ending, its pieces, and the piece edited.
pub struct Spot<'a> { pub text: &'a str, pub ending: LineEnding, pub split: &'a Split, pub piece: usize }
pub struct Edited { pub made: Replacement, pub caret: u32, pub kept: Kept }
/// What an edit leaves for the text typed next, until the caret moves.
pub struct Kept {
    pub formats: Option<Formats>,
    /// A space or line break that a deletion took with it, as it was. It goes back around the text typed next.
    pub before: String,
    pub after: String,
}
/// The marks of bold, italic and struck text, such as `**` or `__`.
pub struct Formats {
    pub strong: Option<&'static str>,
    pub emphasis: Option<&'static str>,
    pub strikethrough: Option<&'static str>,
}

/// Puts `new` in place of `range`. `None` for a space that Markdown cannot hold: the field gets its old text back.
pub fn insert(at: Spot<'_>, range: ByteRange, new: &str, kept: Kept) -> Option<Edited>;
/// Deletes the characters shown in `range`, and whole units it touches. `kept` is what the edit before left.
pub fn delete(at: Spot<'_>, range: ByteRange, kept: Kept) -> Edited;
/// Puts `new` in blank lines, where there is no piece. Adds a blank line on a side where text would join it,
/// but not under a hard break. `None` for a space.
pub fn insert_on_row(text: &str, ending: LineEnding, caret: u32, new: &str, kept: Kept) -> Option<Edited>;
```

What a paragraph shows is read from `inlines`, since `nagira-render` stands on this crate and not the other way round.
The private function for it returns each shown character with its source range and format. A test in `nagira-render`
compares it with `field` over the generator and the fixtures, so the two cannot drift apart. That needs it to be public,
with `#[doc(hidden)]`.

**The wanted format.** Kept characters keep theirs. New text takes `kept.formats`, or else that of the character before
it, or at the start of a line that of the one after it. After a link or inline code it takes only what is around the
whole link or code. A space at the edge of formatted text may have any format.

**The rule.** Try these in order and take the first in which the paragraph, parsed again, shows the wanted characters in
the wanted format:

1. The plain edit, at each stop between the marks at the caret. Marks left with nothing between them go.
2. With the marks at the edit written again, with the same characters as before. Spaces at the edge of formatted text go
   outside its marks, and marks close in the reverse of the order they open. "At the edit" means the bold, italic and
   struck text that touches the edit, and what touches or holds that. A link or a piece of code moves whole, and the
   marks inside a link are only written again when the edit is in it. When the new text has a kept format, formatted
   text with only spaces between it and the edit is at the edit too, and those spaces take the format.
3. The first plain edit in which only the new text has another format than wanted.
4. With punctuation at the edge of formatted text left out of its marks.
5. With the format taken off the formatted text on one side of the edit, the second first, then on both, then on all
   that step 2 writes again.
6. Two pieces of code that meet become one.
7. The plain edit.

Spaces and breaks an edit leaves without a neighbour: of two spaces before a shown line break one goes, of two breaks
with nothing between them one goes, and a break at the start or end of the paragraph goes. A space left at the start of
a line of the paragraph goes. A space or break that goes this way is in `kept`, and the next text brings it back.

Two exceptions. Typed text may turn characters that showed into marks: that is typing Markdown. An edit that changes
what kind of block it is stands as it is. The replacement covers no more than the first to the last mark written again.

`kept.formats` is the wanted format after typing, also when step 3 could not give it. After a deletion it is that of the
first character deleted, so a word typed again looks as it did. Deleting only spaces leaves it as it was. Text put in
place of other text is a deletion and then an insertion. The page keeps `kept` until the caret moves.

**Other pieces.** The steps are for paragraphs and headings. In every other piece an edit is always the plain one, and
so is one at a place outside the content of its piece. A line break deleted there takes the `line_prefix` of the next
line with it.

**Text with line breaks,** as in a paste, is Markdown and is written as it is, with the plain edit. Each line break
takes the document's ending, and the prefix of the containers and of the code follows it. In bold, italic, struck text,
inline code or a link, text with a blank line closes the marks before it and opens them again after it, as Enter does.

- [ ] Tests in `edit/tests.rs`, one per line:
  - `**ab|** c` + `x` → `**abx|** c`; `[a|](u)` + `x` → `[a](u)x|`; `` `a|` `` + `x` → `` `a`x| ``.
  - `[*a*|](u)` + `x` → `[*a*](u)x|`, and in `**[a|](u)**` the `x` is bold.
  - At the start of a line, `|**a**` + `x` → `**x|a**`.
  - `**a|**` + space → `**a** |`, and `x` with what it kept → `**a x|**`. Without them → `**a** x|`.
  - `**a|b**`, delete `b` → `**a|**`; delete `a` too → an empty text. `**a** |b` with the space deleted → `**a**b`.
  - `**a b|**`, delete `b` → `**a** |`: the space stays and shows.
  - `Hello| world`, delete `Hello` → `|world`, then type `Hi` → `Hi| world`. Without what was kept → `Hi|world`. In
    `- Hello| world\n  - b` and with a second paragraph in the item, what is below stays in it.
  - `#|`, `-|`, `1.|` and `- [ ]|` + space, then `a`: a heading and items.
  - `[a|](u)` + space → `[a](u) |`. `**a|**`, delete `a`, type `x` → `**x|**`.
  - `> ```\n> a\n> |b\n> ```` with the break deleted shows `ab`, and in an item too. `x\ny` pasted there stays code.
  - `a|b` with `x\n\ny` pasted → `ax\n\ny|b`; in a quote, item and bold text the parts stay in it.
  - `insert_on_row`: `a\n|\nb` + `x` → `a\n\nx|\n\nb`. `a  \n|` + `b` → `a  \nb|`, and in an item. With a
    bold `a` deleted between two paragraphs, `x` is bold.
  - `**one two|**`, delete `two`, type `six` → `**one six|**`; the same for `one` in `x **|one two**`. Letter by letter
    too.
  - `b` replaced by `x` in `a **b** c` → `a **x|** c`. `**a**,|`, delete the comma, type `.` → `**a**.|`. `_a|_`, delete
    `a`, type `x` → `_x|_`.
  - `foo\nbar|`, delete `bar`, type `baz` → `foo\nbaz|`. `b` in `a\nb\nc` and in `> a\n> b\n> c`, and `a` in `a\nb`,
    too.
  - `Foo| - bar`, delete `Foo`, type `Hi` → `Hi| - bar`. In between it is an item.
  - At the end of `***`, `![x](u)`, `a  \n-` and a closing fence, text goes right after it.
  - `foo|\nbar` + space, then `x` → `foo x|\nbar`. A second space is `None`, and so is one in `|a` and `foo\n|bar`.
  - `*word|` + `*` → `*word*`.
  - `a\*|b`, delete back → `ab`; `a&amp;|b` → `ab`; an image goes whole.
  - A soft break beside the caret: a letter goes before or after `\r\n> ` as a whole, and deleting takes all of it.
  - `a\nb\nc` without `b` → `a\nc`.
  - Each row of the table of edits without a form gives the result named there.
- [ ] A property in `tests/edit.rs`: the mix of formatted words, spaces, commas, brackets and links of the prototype.
  Typing `x`, a space and `.` at each place, and deleting and replacing one to five characters. The shown characters are
  the wanted ones, bytes outside the replacement are the same, no `_` became `*`, no backslash is new, and typing takes
  no format off text that was there. A letter typed after formatted text and a space, with what was kept, starts no new
  marks. The same paragraphs as a heading, in a quote and in an item, with each line ending. Spaces left without a
  neighbour are left out of the comparison.
- [ ] Commit: `feat(markdown): edit beside hidden marks`

## Task 4: Enter, Backspace, Delete and Tab

**Files:** create `crates/markdown/src/edit/lines.rs`, `edit/lists.rs`, `edit/join.rs` and their tests.

**Adds,** all `pub fn name(at: Spot<'_>, caret: u32) -> Option<Edited>`, where `None` means that nothing happens:
`enter`, `hard_break`, `backspace_at_start`, `delete_at_end`, `indent`, `outdent`. A caret in blank lines has no piece:
`enter_on_row`, `backspace_on_row` and `delete_on_row` take the text, its ending, the `Split` and the caret.

**Joining and splitting go through task 3.** What meets when two blocks are joined is written by its rule, as if the
characters between had been deleted. Blank lines are added where a line after the edit would otherwise be read with the
one before it: under a new row, before a list that does not start at 1, and around a paragraph that leaves a list.

- [ ] Tests, one per line. The new lines copy the prefix of the containers around them.

| Key | Before | After |
|---|---|---|
| Enter | `a\|b` | `a\n\n\|b` |
| Enter | `# a\|b` | `# a\n\n\|b` |
| Enter | `a\|b\n===` | `a\n===\n\n\|b` |
| Enter | `# a\|b ##` | `# a ##\n\n\|b` |
| Enter | `# a\|\nb` | `# a\n\n\|\n\nb` |
| Enter | `\|# a`, at the start of its text | `\n\n# \|a` |
| Enter | `a\| b` | `a\n\n\|b`: the space goes |
| Enter | `**a\|b**` | `**a**\n\n**\|b**` |
| Enter | `[a\|b](u)` | `[a](u)\n\n[\|b](u)`, and inline code the same way |
| Enter | `- a\|` | `- a\n- \|` |
| Enter | `9. a\|\n10. b` | `9. a\n10. \|\n10. b` |
| Enter | `- [x] a\|` | `- [x] a\n- [ ] \|` |
| Enter | `- a\|\n\n- b` | `- a\n\n- \|\n\n- b` |
| Enter | `> a\|` | `> a\n>\n> \|` |
| Enter | `- a\n- \|` | `- a\n\n\|` |
| Enter | `- a\|\n  - b` | `- a\n- \|\n  - b`: `b` goes with the new item |
| Enter | `1. a\n   - b\n   - \|` | `1. a\n   - b\n2. \|` |
| Enter | `- a\n  - b\n  - \|` | `- a\n  - b\n- \|` |
| Enter | `9. a\n10. \|\n11. b` | `9. a\n\n\|\n\n11. b` |
| Enter | `> a\n>\n> \|` | `> a\n\n\|` |
| Enter | `- a\n- \|\n  - b` | `- a\n\n\|\n\n- b` |
| Enter | `- a\|\n\n  - b` | `- a\n\n- \|\n\n  - b`: `b` is in the new item once that has text |
| Enter | after a rule, image, table or closing fence just typed | a paragraph below it |
| Enter | `` ```rust\| `` | `` ```rust\n\| `` |
| Enter | `` ```\nx\| `` | `` ```\nx\n\| ``, and in HTML and source the same way |
| Enter | any other empty row | nothing |
| Enter | a line of code in a quote | the next line starts with the quote's prefix |
| Shift+Enter | `a\|b` | `a\\\n\|b`, or two spaces where the nearest hard break has them |
| Shift+Enter | `a\|` | `a  \n\|` |
| Shift+Enter | a heading or inline code | nothing |
| Backspace | `# \|a` and `\|a\n===` | `\|a` |
| Backspace | `- a\n- \|b\n- c` | `- a\n\n\|b\n\n- c`, then `- a\|b\n\n- c` |
| Backspace | `10. \|a\n\n    b` | `\|a\n\nb` |
| Backspace | `- \|a\n  - b` | `\|a\n\n- b` |
| Backspace | the first line of the second piece of long code | the line break goes |
| Backspace | `a\n\n```\n\|b\n```` | `a\|\n\n```\nb\n```` |
| Backspace | `` a\n\n```rust\n\|\n``` ``, and `` ``` `` just typed | `a\n\n\|`, and an empty text |
| Backspace | `- a\n  - \|b` | `- a\n\n  \|b` |
| Backspace | `> \|a\n> b` | `\|a\nb` |
| Backspace | `a\n\n\|b` | `a\|b` |
| Backspace | `# a\n\n\|b\nc` | `# a\|b c`: a heading is one line, so each break becomes a space |
| Backspace | `a\n===\n\n\|b\nc` | `a\|b\nc\n===` |
| Backspace | `# a #\n\n\|b` | `# a\|b #` |
| Backspace | `> a\n>\n> \|` | `> a\|` |
| Backspace | `**a**\n\n**\|b**` | `**a\|b**` |
| Backspace | `a\n\n\|` and `a\n\n\|\n\nb`, on the row | `a\|` and `a\|\n\nb` |
| Backspace | `a\n\n---\n\n\|b` | `a\n\n\|b` |
| Delete | `a\|\n\n- b` | `a\|b` |
| Delete | `a\|\n\n1. b\n2. c` | `a\|b\n\n2. c` |
| Delete | `a\n\n\|\n\nb`, on the row | `a\n\n\|b` |
| Tab | `- a\n- b\|` | `- a\n  - b\|` |
| Tab | `1. a\n2. b\|` | `1. a\n   1. b\|` |
| Tab | `- a\n- \|` | `- a\n\n  - \|` |
| Tab | `1. a\n   1. b\n2. c\|` | `1. a\n   1. b\n   2. c\|` |
| Tab | an item after one that ends in an open fence | nothing |
| Tab | `- a\|`, a paragraph and an empty row | nothing |
| Shift+Tab | `- a\n  - b\|\n    - c` | `- a\n- b\|\n  - c` |
| Shift+Tab | `1. a\n   - b\|` | `1. a\n2. b\|` |
| Tab | code | four spaces at the start of the line, or a tab where the code has tabs |

- [ ] A property over `nested()`: each key at each place it applies to.
  - The characters shown before are shown after, in the same order. Left out of the comparison are spaces beside the
    caret and text that the new line turns into Markdown, such as `[x] a` or `1. a` at the start of a line.
  - Tab and Shift+Tab show exactly the same characters and formats.
  - Bytes outside the replacement are the same, and so is every line break inside it that is not deleted.
  - The caret is on a character boundary and never inside a CRLF.
- [ ] Tests of whole sequences, each from an empty text. Backspace from the end of each result leads back
  to an empty text.
  - `a **b** c` typed key by key, then `x` → `a **b** cx`.
  - `- a`, Enter, Tab, `b`, Enter, Shift+Tab, `c`, Enter, Enter, `d` → `- a\n\n  - b\n- c\n\nd`.
  - "```rust", Enter, `x`, Enter, `y`, Enter, "```", Enter, `z` → "```rust\nx\ny\n```\n\nz". In a quote and an item too.
  - `a`, Shift+Enter, `b` → `a  \nb`. `---`, Enter, `a` → `---\n\na`.
- [ ] A replacement can touch several lines (Tab with nested items). It is then one range from the first to the last,
  and only prefixes differ inside it.
- [ ] Commit: `feat(markdown): add the rules for Enter, Backspace, Delete and Tab`

## Task 5: the page

**Files:** `BlockId` in `crates/core/src/lib.rs`; create `crates/ui/src/page.rs` (state), `page/draw.rs`,
`page/tests.rs`; modify `document.rs`, `lib.rs`, `mode.rs`, `view.rs`, `view/items.rs`, the `Cargo.toml` of both crates.

**Adds:**

```rust
/// In `nagira-core`, as architecture.md has it. Keys the field of a piece while it is only moved or edited.
pub struct BlockId(u64);

pub(crate) struct Page {
    split: Split,
    ids: Vec<BlockId>,
    /// Where the caret is, and its field.
    active: Option<Active>,
    revision: u64,
}
/// `After` is the end of a piece, at a place its field does not show. Its row is drawn below the piece.
/// `End` is the row after the last block, where nothing is written yet.
enum Where { Piece(usize), After(usize), Row, End }
impl Page {
    pub fn new(text: &str) -> Self;
    /// After an edit of the document: splits again and puts the caret at `caret`.
    pub fn update(&mut self, text: &str, made: &Replacement, caret: u32);
    pub fn set_caret(&mut self, text: &str, caret: u32);
    pub fn caret(&self) -> Option<u32>;
}
impl Document {
    /// Makes one replacement, kept `apart`, and returns it as made. Nothing else is changed in its text.
    pub fn replace(&mut self, replacement: Replacement) -> Option<Replacement>;
}
```

**Ids after an edit.** The id of the field with the caret goes to the piece or row that has the caret after the edit, so
the field and the focus stay. The other pieces that came take the ids of those that went, in order, and the rest get new
ones. A move of the caret changes no id. The caret kept is the place in the document: a field cannot say on which side
of hidden text it is. `Active` holds its `Where`. In `Row` and `End` text goes through `insert_on_row`, and in the
others through `insert`, at the caret kept and not at the one of the field. A caret that would be inside a CRLF goes
after it.

- [ ] **Try first,** in a test that stays: a page of read-only fields built while drawing, with only the active one in
  the state. A click has to reach the page's own handler and place the caret through `Tx::text_at_in`, and the
  focus has to go to the field that becomes writable. If Rune needs the `TextEdit` of each field, keep those of the
  mounted pieces in the state, as the trial did. Try `on_input_press` too, which gives the place in the field directly.
- [ ] Tests in `document/tests.rs`: `a_replacement_is_written_as_it_is` in a file of mixed endings,
  `a_replacement_marks_the_document_unsaved`, `a_replacement_is_one_undo_step_in_source_edit`.
- [ ] `Document::replace` uses `TextEdit::set_selection` and `insert`, so that Source Edit can undo it. Measure it at
  20k lines: over 1 ms, find out why before going on.
- [ ] Tests in `page/tests.rs`, headless, with the mode set from the test:
  - `edit_mode_is_still_greyed_out`, without the feature.
  - `the_page_shows_no_syntax`: for each kind of block, the texts drawn are those of Read mode.
  - `a_click_puts_the_caret_under_the_pointer`: in a heading, a nested item, after a hidden mark and in the second line
    of a wrapped paragraph. A click between two blocks goes to the nearest.
  - `moving_the_caret_moves_nothing`: all element rectangles are the same with the caret in each block.
  - `an_id_stays_with_its_piece`: when typing in a block above, and when a block above goes.
  - `the_field_with_the_caret_stays`: when its block is split, when it is joined to the one above, and when typing in an
    empty row makes a piece.
  - `only_blocks_near_the_view_are_built`, in the 20k-line document, and no blank space at the bottom after a scroll.
  - `an_empty_document_has_a_row_to_write_in`, also with only blank lines.
  - `a_row_follows_the_last_block`: after a table, rule, image, HTML and closed code, by a click below. No byte changes.
    After open code there is none.
  - `the_language_shows_only_with_the_caret_there`: `rust` at the opening fence, never the fence itself.
  - `a_click_on_a_task_box_checks_it`: `[ ]` becomes `[x]` and back, one byte changes, the caret stays.
- [ ] Draw a piece as Read mode draws its row, with the same fonts, gaps, indents and cards, sharing the code in
  `view/items.rs`. The marker of an item is a text of its own before the field. A cut code block is one card over its
  pieces. A table goes through `parse` and `items`. An image shows its `alt`, as in Read mode.
- [ ] Going to Edit mode builds the page, with the caret where Source Edit had it. Going from it gives the caret back.
- [ ] From this task on, clippy and the tests also run with `--features nagira-ui/edit-mode`.
- [ ] Commit: `feat(ui): draw the page of Edit mode`

## Task 6: typing, input methods and save

**Files:** create `crates/ui/src/page/input.rs`, `page/reading.rs`, and their tests; modify `edits.rs`, `lib.rs`.

**Adds:** `reading.rs` turns what a field holds after an edit into a range of the document and new text:
`fn edit_of(shown: &Field, start: u32, new: &str, caret: usize) -> Option<Replacement>`, `start` being where
the piece's content starts. It starts from `edit_between`
and `whole_breaks` in `spikes/edit-trial/src/wrapped.rs`. The spike stays as it is. `Document::ending` gives the rules
the document's `LineEnding`, and `Page` gets a `kept: Kept`, which a move of the caret clears.

- [ ] Tests:
  - `edit_of`: a space typed before and after a shown line break; one of two equal letters deleted; a letter of several
    bytes; a selection that starts inside a unit; a piece that does not start at 0.
  - `typing_changes_only_its_bytes`, in a heading, item, quote, code and wrapped paragraph, with CRLF and a BOM.
  - `typing_markdown_formats_it`: `**a**`, `# ` and `- ` typed key by key. The caret and the focus stay. Also `***b***`,
    `---`, `![x](u) y`, "```rust" and a closing fence: after each key there is a field with the focus.
  - `a_space_after_bold_then_a_letter_stays_bold`, and moving the caret between them forgets it.
  - `a_composition_is_one_change`: nothing is written or split until it is committed, also at the start of a block and
    in an empty row.
  - `saving_commits_a_composition_first`, and a mode change, a click elsewhere, opening another file and closing the
    window too. The text is written once. The click lands where it was aimed, though the commit moved the text.
  - `copy_gives_the_source` of a selection in one block: `**a**` for a selected bold `a`. `cut_takes_what_it_copies`,
    `paste_takes_the_documents_line_breaks`.
  - `undo_does_nothing`, by key and by the system's own command, `text_dragged_in_a_field_stays`,
    `text_set_by_an_assistive_tool_is_one_change`.
  - `a_reload_from_disk_keeps_the_caret_near`.
  - `a_change_on_disk_during_a_composition_loses_nothing`: the text is committed first, and the person is then asked, as
    for any unsaved edit. Today it would be lost, since text being composed does not count as unsaved.
- [ ] After each change the active field is given its new `Field`, and its old one when a rule returns `None`. During a
  composition nothing touches it.
- [ ] A commit from code follows the spec: `Tx::blur`, go on when the field reports the loss of focus, then give it
  back.
- [ ] Closing the window during a composition: `quit_request` answers `Defer`, takes the focus off the field, and asks
  again once the text is written. Today it would answer `Quit`, since text being composed does not count as unsaved.
- [ ] A place found before a commit from code goes through `Replacement::moved` before it is used.
- [ ] The field's own history is cleared after each edit (`TextEdit::clear_history`), and dragging is off
  (`drag_selection(false)`, `accepts_text_drop(false)`). Pasted text goes through `newline::normalize` first.
- [ ] Commit: `feat(ui): write in Edit mode`

## Task 7: keys between and at the edges of blocks

**Files:** create `crates/ui/src/page/keys.rs` and its tests; modify `lib.rs`.

- [ ] Tests:
  - `right_goes_through_the_whole_document`: from the start, pressing Right until nothing changes visits each shown
    character once and changes no byte. Left the same way back. Over every round-trip file.
  - `down_keeps_the_column` across paragraphs, a heading, code, and past a table, a rule and an image; Up too. A short
    line between two long ones does not lose the column.
  - `down_at_the_end_goes_to_the_row_after`, where there is one, and Up comes back.
  - `arrows_do_nothing_at_the_ends` otherwise, and at the end of a quote or code block they add no line.
  - `the_caret_scrolls_into_view` when it goes to a block out of view, and when typing after scrolling away.
  - `down_works_after_scrolling_away`: the next block is not built then, so `text_offset_on_edge_line` has no answer.
    The page scrolls to it first and places the caret in the next frame.
  - `tab_never_moves_the_focus`, in each kind of block.
  - Enter, Shift+Enter, Backspace, Delete, Tab and Shift+Tab each reach the rule of task 4: one test per key.
  - `an_empty_row_goes_when_the_caret_leaves`, and the text stays.
  - During a composition every key goes to the field.
- [ ] A table, rule or image alone in its piece has no field. The arrows go past it, or to the row after the last one.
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

- Stage 3: undo and redo. Each `Replacement` as made is what its history will hold.
- Stage 4: a selection across blocks, dragging text, a check with a real input method, and the mode made available.
- Stage 5: the toolbar, the context menu, and the format commands. `Formats` is what they will set.
- Stage 6: the worker and long blocks, if the measurements of task 8 ask for them.
