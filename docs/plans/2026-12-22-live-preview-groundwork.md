# Plan: groundwork for live-preview editing (stage 1)

Date: 2026-12-22. Spec: [live-preview editing](../specs/2026-12-22-live-preview-editing.md), stage 1. Status: done.

**Goal:** the parts Edit mode stands on, with nothing changed on screen: line endings set by each edit, the
document cut into pieces, the byte ranges of inline Markdown, and what a field shows for a piece.

**How:** `nagira-markdown` cuts the text into pieces, each with its context, and gives the inline ranges of one
piece. `nagira-render` turns a piece into a `Field`: a copy of its text with the same length, what is hidden in
it, and its styles. Neither knows Rune. Stage 2 puts a `Field` into a `TextEdit`.

## Rules for every task

- Read mode and Source Edit look and work as before. `parse` and `items` do not change.
- Test first: write the tests, see them fail, then write the code.
- Each task ends with a reviewed diff, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings` and `cargo nextest run --workspace` clean, and one commit. Work on the branch
  `live-preview-groundwork`.
- Ranges are `ByteRange`s of the document's text without its BOM. No crate is new to the workspace;
  `nagira-render` gets `proptest`, already used elsewhere, for its tests.

## Checked before planning

With throwaway prototypes, and again in two reviews of this plan.

- **Setting the whole text through accessibility** (screen readers, dictation) makes Rune drop the `\r` of every
  CRLF in the document, in one edit. Today the repair on save puts them back, so it has to move to the edit. It
  cannot just go.
- **The repair of today cannot move as it is.** It compares all lines of the document, and changed bytes outside the
  edit in 2,171 of 200,000 random edits. Comparing only the replaced text with the new text, by the rule in task 1,
  changed none, and no two line breaks became one.
- **A piece formats alone as it does in the document.** With the rules in tasks 2 and 3, the inline ranges of every
  paragraph and heading in 45 fixture files and 200,000 generated documents, half of them nested more than one
  level, were the same as those from the whole document. Random pieces of Markdown put in a row do not find these
  bugs: they passed a rule that failed in 3,495 of the nested documents. The prototype had no front matter.
- **A field shows what Read mode shows.** A prototype of tasks 2 to 4 gave the same text and styles in generated nested
  documents and the fixtures, but for the exceptions in task 4. It had no front matter, and no cuts at 64 lines.
- **`last_edit` can be an older edit.** Putting in text equal to the selection changes nothing in Rune, and `last_edit`
  still names the edit before it, with a revision that looks current.
- **Speed:** cutting the 20k-line document into 9,308 pieces took 10 ms, parsing included.

## Decisions that change the spec

Task 2 writes them into it.

1. **A piece holds one leaf block**: a paragraph, heading, code block and so on, inside quotes too. The spec cuts
   lists at items and says nothing about quotes, so two paragraphs in an item would share a field with a blank
   line in it. This also keeps a long quote from being one large field.
2. **Tables are not cut in M3.** They show as in Read mode and have no field, so there is nothing to keep small.
3. **Sizes:** code, raw HTML and source are cut after 64 lines or 16 KiB, whichever comes first, at a line break.
   Fence lines do not count. A paragraph over 16 KiB shows as source.

## Task 1: line endings are set by the edit

Fixes known issue 21, a line ending changed by an undo after a save.

**Files:** `crates/ui/src/document.rs`, `crates/ui/src/source.rs`, `crates/ui/src/edit_tests.rs`,
`crates/core/src/newline.rs` (names and comments), `docs/known-issues.md`, `docs/stack-decision.md`.

**Adds:** in `newline.rs`, in place of `restore_breaks`:

```rust
/// The text for `inserted`, a range of `text` that took the place of `replaced`.
pub fn restyle(text: &str, inserted: ByteRange, replaced: &str, ending: LineEnding) -> String;
```

The rule of `restyle`, for each line break in the inserted text:

1. What the two texts share at their start and end, taking a CRLF and a `\n` as the same, stays as in `replaced`.
   Between those, a line that `replaced` also had keeps the ending it had there.
2. Any other line break takes `ending`.
3. No two breaks become one: a `\n` that would follow a `\r`, in the
   inserted text or just before it, is written as `\r\n`. A `\r` at the end that would meet a `\n` after the range
   is written as `\r\n` too.

It returns only the inserted text, so nothing outside the range can change.

- [x] Tests in `edit_tests.rs`:
  - `undo_after_a_save_gives_back_the_files_own_line_ending`: with `a\r\nb\nc\r\n`, delete the line `b`, save, undo,
    save. The file holds `a\r\nb\nc\r\n`.
  - `text_set_by_an_assistive_tool_keeps_the_line_endings`: with `a\r\nb\r\nc\nd\r\n`, `accessibility_action` with
    `Action::SetValue` and `a\nX\nc\nd\n` gives `a\r\nX\r\nc\nd\r\n` before any save. One undo gives the original.
  - `text_put_in_by_an_assistive_tool_takes_the_documents_line_breaks`: `ReplaceSelectedText` with `p\nq` at offset
    1 gives `ap\r\nq\r\nb\r\nc\nd\r\n`.
  - `text_set_after_the_document_was_emptied_takes_its_style`: in a CRLF file, `SetValue` with nothing and then with
    `x\ny\n` gives `x\r\ny\r\n`.
  - `a_line_break_after_a_lone_cr_stays_its_own`: Enter after the `\r` of `a\rb\nc\n` adds a line, in an LF file.
  - `the_caret_is_never_left_inside_a_new_line_break`: Enter after `c` in `a\rb\rc\nd\r`, then `x`, gives
    `a\rb\rc\r\nx\nd\r`.
  - `putting_in_the_same_text_leaves_the_edit_before_it_alone`: in `word\r\nb\nc\r\n`, delete the line `b`, undo, select
    `word` and paste `word`. The text is as at the start, and redo still deletes the line.
  - `text_dropped_after_a_lone_cr_starts_its_own_line`: `\nq` dropped after the `\r` of `a\rb\nc\n` adds a line.
  - `a_save_writes_the_text_as_it_is`: after an edit, the text, the caret and the undo steps are the same before and
    after `start_save`, and `Write::text` equals the text.
  - Remove `a_bare_line_feed_from_any_edit_is_put_right_on_save`: it tests the step that goes.
- [x] In `newline.rs`: a test per rule, and `\n` put at the start of `\n\n\r\n` with `replaced` empty changes nothing
  after it. A property over random texts of `a`, `b`, `\n`, `\r\n` and `\r`, with a random range replaced: the number of
  line breaks is that of the three parts together. The range does not start or end inside a CRLF, and the new text
  is not empty.
- [x] `Document` has one function that applies `restyle` with `amend_text`, so it stays one undo step. The range comes
  from `TextEdit::last_edit`, and the style is always `Document::ending`. A caret at the end
  of the inserted text goes to the end of the restyled text, since `amend_text` can leave it inside a CRLF.
  Anywhere else it keeps its place in the text.
  - `restyle_inserted`, for text Rune put in, passes nothing as `replaced`.
  - `insert_text` and `insert_line_break` give the text to `restyle` first and insert the result, so that undo and
    redo know where the caret goes.
  - `restyle_replaced` (new) reads the replaced text with `undo` and `redo`, as `repair_drop` does.
  - `repair_drop` does the same with the dropped text. Rune does not report a drop that left the text as it was.
  - Without a `last_edit`, which means an edit in several places, nothing is changed. Several carets are off.
- [x] `repair_breaks` in `source.rs` names every cause: `Drop` calls `repair_drop`; `Typed`, `LineBreak`,
  `ImeCommit` and `Paste` call `restyle_inserted`; `Undo`, `Redo`, `Delete` and `Cut` do nothing; `Replace`, `Other`
  and no cause call `restyle_replaced`.
- [x] `start_save` no longer changes the text. `restore_breaks` and its tests go; the cases that still apply become
  cases of `restyle`.
- [x] Extend the property test in `document.rs` with a save between edits, a replaced range as accessibility does it,
  and lone CR in the texts. Bytes outside the range stay, and undoing everything gives the original.
- [x] Remove known issue 21 from the list. In `stack-decision.md` the row for `similar` says that it tells which lines
  a replaced
  text kept.
- [x] Commit: `fix(ui): set line endings when an edit is made, not on save`

## Task 2: the document as pieces

**Files:** create `crates/markdown/src/pieces.rs` and `crates/markdown/src/pieces/tests.rs`; change
`crates/markdown/src/lib.rs`, `crates/markdown/tests/`, `crates/markdown/benches/parse.rs`, the spec and
`docs/architecture.md`.

**Adds**, public in `nagira-markdown`:

```rust
pub fn split(text: &str) -> Split;

pub struct Split { pub pieces: Vec<Piece>, pub definitions: Definitions }
pub struct Definitions(/* the link definitions, owned, so they outlive an edit of the text */);

pub struct Piece {
    pub range: ByteRange,    // whole lines, with the blank lines after them
    pub content: ByteRange,  // what a field holds, see below
    pub kind: PieceKind,
    pub levels: Vec<Level>,  // the quotes and items around it, outermost first
    pub place: Place,
}
pub enum PieceKind { Paragraph, Heading(u8), Code(Option<Fence>), Html, Table, Rule, Source, Empty }
pub struct Fence { pub indent: u8, pub closed: bool }
pub enum Level { Quote, Item(Item) }
pub struct Item {
    pub number: Option<u64>,  // the number shown, for a numbered list
    pub task: Option<bool>,
    pub width: usize,         // columns from the text of the level around it to the item's own text
    pub starts: bool,         // whether the item's marker is in this piece
}
pub enum Place { Only, First, Middle, Last }  // in a block that was cut
```

What `content` is, always without the line break that ends it:

| Kind | `content` |
|---|---|
| Paragraph, heading | From its first character to its last, without markers, closing `#`s or underline. Spaces and tabs after it are in it, up to the line break, or up to the last one before closing `#`s |
| Heading without text | Nothing, after the `#`s and at most one space |
| Code | Its lines, without the fence lines. Blank lines that the parser counts as code are in it |
| HTML, source, table, rule | Its lines |
| Empty | Nothing, after the marker or box and one space after it if there is one, before the line break |

The spaces at the end matter: otherwise a space typed at the end of a paragraph would leave its field, and the next
letter would go before it. When the first line of code, HTML or source also has a marker, as in `- <div>`, `content`
starts after the marker, and the later lines keep their prefixes.

The opening fence is in the range of the first piece and the closing one in that of the last, so no piece holds only
a fence. The pieces of a cut block, with a line break between them, are the content of the block.

- [x] Tests, each comparing the source of the pieces and their kind and levels:
  - `a_list_is_cut_at_its_items_at_any_depth`: `- a\n  - b\n    1. c\n- d\n` gives four pieces with 1, 2, 3 and 1
    levels. `starts` is true for the innermost item of each.
  - `each_block_in_an_item_or_a_quote_is_a_piece`: `- a\n\n  b\n` and `> a\n>\n> b\n` give two pieces each. The second
    one in the item has `starts: false`.
  - `blank_lines_belong_to_the_piece_before_or_to_the_first`: `\n\na\n\n\nb\n` gives `\n\na\n\n\n` and `b\n`.
  - `empty_items_and_quotes_are_pieces`: `- a\n-\n- b\n` gives three, the second `Empty`; `>\n` gives one.
  - `text_without_a_block_is_source`: `[a]: x\n[b]: y\n\ntext\n` gives a `Source` piece with both definitions and a
    paragraph. A definition inside a quote has the quote as its level, and `- [a]: x\n` is a source piece in an item.
  - `a_marker_alone_on_its_line_belongs_to_the_item`: `-\n  a\n` and `1.\n   ```\n   x\n   ```\n` give one piece
    each, and `- [ ]\n` one `Empty` piece.
  - `content_keeps_the_spaces_at_the_end`: `hello \n` has `hello `, `## a  ##\n` has `a `, and `a \nb \n` has `a \nb `.
  - `content_without_text_is_where_typing_starts`: offset 2 in `# \n`, `# #\n`, `- \n` and `-   \n`, 1 in `#\n` and
    `-\n`, and 6 in `- [x] \n`.
  - `content_starts_after_a_marker_on_its_line`: `- <div>\n`, `- [a]: x\n` and `-      code\n`. The last one starts at
    offset 2, with the four columns of the code in it.
  - `an_item_knows_its_width`: `   - > a\n      > b\n` has width 5, `123. > a\n     > b\n` has 5, `-\ta\n` has 4,
    `-\n  a\n` has 2, and `-      code\n` has 2, since the text of that item is indented code.
  - `numbers_and_boxes_are_as_shown`: `7. a\n7. b\n` has 7 and 8; `- [x] a\n` has `Some(true)`.
  - `front_matter_is_code`: a YAML block at the top is one `Code` piece with a closed fence.
  - `long_code_is_cut_at_lines`: 200 lines in a fence give 4 pieces: `First`, `Middle`, `Middle`, `Last`. An unclosed
    fence has `closed: false`. A single line of 1 MB is one piece.
  - `a_paragraph_over_the_limit_is_source`, and one exactly at the limit is not.
  - `a_text_of_blank_lines_has_no_pieces`, and neither has an empty text. Stage 2 draws the empty row there.
- [x] A generator of nested documents in `crates/markdown/tests/common/mod.rs`: paragraphs, headings, code, definitions
  and rules inside quotes and items up to three deep, with indented markers, wide and tab gaps after a marker, a
  marker alone on its line, lazy lines, and LF, CRLF or lone CR. The paragraphs have marks, links, code spans, inline
  HTML, escapes, entities, images and hard breaks, also over two lines. There are setext headings, closing `#`s, HTML
  blocks, indented code, fences with an indent, and tabs in code.
- [x] Properties in `properties.rs`, over that generator, over the random Markdown there today, and over the round-trip
  and stress files: the ranges are in order and cover the text exactly, unless it has only blank lines; none is empty;
  each starts at the start of a line and never between `\r` and `\n`; `content` is inside `range`.
  A `Source` piece holds a definition or part of a paragraph over the limit, and nothing else.
- [x] `split` in one pass over the parser's events:
  - A piece starts at the line of the first container opened since the last leaf, or of the leaf itself.
  - A tight item has no paragraph event: its first inline event opens a paragraph, the next block event closes it.
  - Before each block event, lines passed over that hold more than spaces, tabs and `>` become `Source`. The markers
    and task boxes of containers opened since the last leaf do not count.
  - `width` is counted from the column where the text of the level around the item starts, so the indent before the
    marker is in it.
  - An item or quote that ends without a leaf gives an `Empty` piece.
  - `content` runs over the inline events. When the byte before the first one is the backslash of an escape, it
    starts there: without it, `\*a*` would become emphasis.
  - The definitions come from the same parse. Front matter is left out of it, as in `parse`.
  - The limits are the constants `PIECE_LINES = 64` and `PIECE_BYTES = 16 * 1024`.
- [x] Benchmark `split stress-20k` beside `parse`. Expect about 10 ms on the dev PC; record it in the commit.
- [x] Update the spec with the three decisions above, and the crate table in `architecture.md`.
- [x] Commit: `feat(markdown): cut a document into pieces with their context`

## Task 3: inline ranges of a piece

**Files:** create `crates/markdown/src/inline.rs` and `crates/markdown/src/inline/tests.rs`; change
`crates/markdown/src/lib.rs` and `crates/markdown/tests/properties.rs`.

**Uses:** `Piece`, `Level` and `Definitions` from task 2. **Adds**, public in `nagira-markdown`:

```rust
pub fn inlines(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<InlineRange>;
impl Piece { pub fn line_prefix(&self, text: &str, at: usize) -> usize; }  // bytes of the content line at `at`

pub struct InlineRange { pub range: ByteRange, pub kind: InlineKind }  // the whole construct, outer before inner
pub enum InlineKind {
    Text,
    Character(String),            // an escape or entity, and the text it stands for
    SoftBreak,                    // shows as a space
    HardBreak,                    // shows as a line break
    Html,
    Code { content: ByteRange },
    Emphasis, Strong, Strikethrough,
    Link { dest: String },
    Image { alt: String },
}
```

The range of a break runs from the spaces or backslash of a hard break to the end of the next line's prefix. A line
break inside inline code is a `SoftBreak` after its `Code`, and one inside inline HTML a `HardBreak`, since HTML shows
as written. Only breaks inside the `content` of code count: Markdown drops one at its edge. What is inside an image
is not in the list: `alt` has its text.

The builder in `build.rs` has a private `InlineKind`; it becomes `OpenInline`.

- [x] Tests:
  - `constructs_have_their_whole_range`: `a **b *c* d** ~~e~~ [f](g "h")` slices to `**b *c* d**`, `*c*`, `~~e~~` and
    `[f](g "h")`.
  - `code_content_leaves_out_the_ticks_and_one_space`: ``` `` a`b `` ``` gives ``a`b``; two spaces between single
    ticks stay.
  - `escapes_and_entities_are_characters`: `\*` has the range of both bytes and stands for `*`; `&amp;` for `&`.
  - `reference_links_need_the_definitions`: `[a]` is a link with the definitions of `[a]: x`, and text without them.
  - `markers_on_the_next_line_belong_to_the_break`: `> a\n> b`, `- a\n  b`, `> - a\n>   b`, `123. > a\n     > b` and
    `   - > a\n      > b`, each in LF, CRLF and lone CR.
  - `code_and_html_over_two_lines_have_a_break_inside`: `` > `a\n> b` `` and `> <b\n> c>`, and in an item with CRLF.
  - `a_lazy_line_is_part_of_the_paragraph`: `> a\nb`, and `> a\n===`, where `===` is text.
- [x] Property, over the same random texts and files as task 2: for every `Paragraph` and `Heading`, `inlines` gives
  what the events of the whole document give inside its range. Breaks are compared by their start, and those
  inside code and HTML are left out. At least 2,000 cases of the nested generator run in CI.
- [x] `inlines` joins the lines of `content` without the prefix of each line after the first, parses them with
  `Parser::new_inline_with_refs`, and moves the ranges back. Other kinds give an empty list.
- [x] `line_prefix` takes up to three spaces, a `>` and one space for a quote, and `width` columns for an item, with
  tab stops of four. It stops at the first level the line does not have. Code also loses the indent of its fence,
  or four columns. A first line that starts after its marker loses only that indent. A paragraph also loses the
  spaces after the prefix.
- [x] Commit: `feat(markdown): give the byte ranges of a piece's inline content`

## Task 4: what a field shows

**Files:** create `crates/render/src/field.rs`, `crates/render/src/field/tests.rs` and `crates/render/tests/field.rs`;
change `crates/render/src/lib.rs`, `crates/render/Cargo.toml`, `crates/render/benches/layout.rs` and
`docs/architecture.md`.

**Uses:** tasks 2 and 3, and `Style` and `Span` from `nagira-render`. **Adds**, public in `nagira-render`:

```rust
pub fn field(text: &str, piece: &Piece, definitions: &Definitions) -> Field;

pub struct Field {
    pub text: String,            // as long as the piece's `content`, which it stands for byte for byte
    pub hidden: Vec<ByteRange>,  // in `text`: in order, apart, never empty
    pub units: Vec<Unit>,        // in `text`: edited and passed as a whole
    pub spans: Vec<Span>,        // in `text`
}
pub struct Unit { pub range: ByteRange, pub kind: UnitKind }
pub enum UnitKind { Break, Character, Image { alt: String } }
```

`Table` and `Rule` give a field with everything hidden: stage 2 draws them as Read mode does. The role, depth and
marker come from the piece, so they are not repeated.

- [x] A test helper `shown(&Field) -> String`: the text without what is hidden.
- [x] Tests:
  - `the_syntax_is_hidden`: `## a **b** ##\n` shows `a b`, `Title\n===\n` shows `Title`, `- [x] a\n` shows `a`,
    `[a](b)` shows `a`, and `` `a` `` shows `a`; in a quote, `` `a\n> b` `` shows `a b`. The
    spans cover `b`, `a` and `a`.
  - `a_wrapped_paragraph_shows_spaces`: `> a\r\n> b\r\n` shows `a b`, and one `Break` covers `\r\n> `.
  - `a_hard_break_shows_a_line_break`: two spaces, or a backslash, then CRLF: shows `a\nb`, in one `Break`.
  - `escapes_and_entities_show_their_character`: `\*` shows `*`, `&eacute;` shows `é`; each is one `Character`.
  - `an_entity_longer_than_its_source_shows_as_written`: `&nGt;` is 5 bytes and stands for 6.
  - `code_shows_its_lines_without_the_fences`: with LF and CRLF, in an item and in a quote, with an indented fence,
    without a closing fence, and as indented code. Blank lines at a cut and at the end of the code stay. The
    pieces of a cut block, with a line break between them, show what the whole block does.
  - `raw_html_and_source_show_as_written`, without the markers of a quote around them. Inline HTML shows too.
  - `an_image_is_one_unit`: hidden, with its alt text in the unit.
  - `an_empty_code_block_heading_or_item_shows_nothing`, and does not panic.
- [x] Tests over the round-trip and stress files in `tests/field.rs`, and as a property over the
  nested generator of task 2, included by path:
  - `text` has the length of `content`. Outside units it is the document's text, but for `\r`, so its character
    boundaries are the same there.
  - Every range is inside `text`, and starts and ends on a character boundary of both.
  - Code and raw HTML show the text of their row in Read mode, with `\n` for every line break. The exceptions are a
    tab that is only partly indent, and a line of only spaces in an item, where Read mode keeps the indent.
  - A paragraph or heading without an image shows the same text, with the same styles on it, as its row in
    `items(&parse(text))` without the marker. The exceptions are a NUL and an entity longer than its source: Read
    mode shows a character that does not fit in their bytes, and the field shows them as written.
    Spaces at the end are left out of the comparison, and line breaks inside inline HTML count as `\n`.
- [x] `field` hides what is in `content` and in no leaf (text, character, break, code content, HTML). This one rule
  covers marks, link tails and backslashes. Each break is one unit that shows one character. Code, HTML and source
  go line by line with `line_prefix`, but not the first line of a block, which `content` starts after its marker. Code
  also loses the indent of its fence, or four columns. A tab that is only partly indent stays shown.
- [x] Benchmark `field` over the first 100 pieces of the stress document. It runs for the mounted pieces, about 20,
  after each edit: it must stay under 1 ms for them.
- [x] Commit: `feat(render): derive what an editor's field shows from a piece`

## Finish

- [x] Review the whole branch against the spec's stage 1.
- [x] Run `cargo deny check` and `cargo machete`.
- [x] Time the start and the scroll of the viewer on the 20k-line document before and after, in a release build.
  Nothing should change.
- [x] Mark stage 1 done in the spec.

## Inputs to look at in review

1. A paragraph with a lone CR: one flowing paragraph, and the `\r` is still in the file after an edit elsewhere.
2. Tabs as list indents: the text starts where Read mode starts it.
3. A document of only link definitions, or only blank lines: no panic, and nothing is lost.
4. A very long line, 1 MB without a break: one piece, and no time that grows with its square.
5. Characters of zero width: shown as Read mode shows them.

Tasks 2 to 4 test 1 to 4. The corpus file `zero-width-chars.md` covers 5.

## Left for stage 2

- Splitting again after an edit, the worker and `BlockId`: they need edits to be tested against. Cuts are counted
  from the start of a block, so a line added at the top of a long code block moves every later cut. Stage 2
  decides whether to keep the old cuts.
- Drawing a table from its piece: its lines without their prefixes go through `parse` and `items`, as in Read mode.
- Replacements of byte ranges in `nagira-core`, and everything on screen.
- Small differences from Read mode, found in review: an unclosed HTML block in a quote that ends in a bare `>` line
  shows one more line break, an item with only a form feed or vertical tab shows as source, and a lone CR in HTML
  inside an image stays in its `alt`.
