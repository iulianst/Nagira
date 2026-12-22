# Plan: groundwork for live-preview editing (stage 1)

Date: 2026-12-22. Spec: [live-preview editing](../specs/2026-12-22-live-preview-editing.md), stage 1.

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
- Ranges are `ByteRange`s of the document's text without its BOM. No new dependencies.

## Checked before planning

- **Setting the whole text through accessibility** (screen readers, dictation) makes Rune drop every `\r` in the
  document, in one edit. Today the repair on save puts them back, so it has to move to the edit. It cannot just go.
- **A piece formats alone as it does in the document.** A throwaway prototype cut 45 fixture files and 800,000
  random texts into pieces. The inline ranges of every paragraph and heading were the same as those from the
  whole document. Breaking it on purpose was noticed, except for list indents, so those get a test of their own.
- **Speed:** the prototype cut the 20k-line document into 9,308 pieces in 10 ms, parsing included.

## Decisions that change the spec

Task 2 writes them into it.

1. **A piece holds one leaf block**: a paragraph, heading, code block and so on, inside quotes too. The spec cuts
   lists at items and says nothing about quotes, so two paragraphs in an item would share a field with a blank
   line in it. This also keeps a long quote from being one large field.
2. **Tables are not cut in M3.** They show as in Read mode and have no field, so there is nothing to keep small.
3. **Sizes:** code, raw HTML and source are cut after 64 lines or 16 KiB, whichever comes first, at a line break.
   A paragraph over 16 KiB shows as source.

## Task 1: line endings are set by the edit

Fixes [known issue 21](../known-issues.md).

**Files:** `crates/ui/src/document.rs`, `crates/ui/src/source.rs`, `crates/ui/src/edit_tests.rs`,
`crates/core/src/newline.rs` (names and comments), `docs/known-issues.md`, `docs/stack-decision.md`.

**Adds:** `Document::restyle_replaced(&mut self)`.

- [ ] Tests in `edit_tests.rs`:
  - `undo_after_a_save_gives_back_the_files_own_line_ending`: with `a\r\nb\nc\r\n`, delete the line `b`, save, undo,
    save. The file holds `a\r\nb\nc\r\n`.
  - `text_set_by_an_assistive_tool_keeps_the_line_endings`: with `a\r\nb\r\nc\nd\r\n`, `accessibility_action` with
    `Action::SetValue` and `a\nX\nc\nd\n` gives `a\r\nX\r\nc\nd\r\n` before any save. One undo gives the original.
  - `text_put_in_by_an_assistive_tool_takes_the_documents_line_breaks`: `ReplaceSelectedText` with `p\nq` at offset
    1 gives `ap\r\nq\r\nb\r\nc\nd\r\n`.
  - `a_save_writes_the_text_as_it_is`: after an edit, the text, the caret and the undo steps are the same before and
    after `start_save`, and `Write::text` equals the text.
  - Remove `a_bare_line_feed_from_any_edit_is_put_right_on_save`: it tests the step that goes.
- [ ] `restyle_replaced`: reads the text before the edit with `undo` and `redo`, as `repair_drop` does, and gives
  `newline::restore_breaks(before, after)` to `amend_text`, so it stays one undo step. The caret stays where the
  edit left it, moved by the `\r`s added before it.
- [ ] `repair_breaks` in `source.rs` names every cause: `Drop` as today; `Typed`, `LineBreak`, `ImeCommit` and `Paste`
  call `restyle_inserted`; `Undo`, `Redo`, `Delete` and `Cut` do nothing; `Replace`, `Other` and no cause call
  `restyle_replaced`.
- [ ] `start_save` no longer changes the text. `restore_breaks` takes `before` and `after` instead of `saved` and
  `text`, and its tests are renamed: they no longer speak of saving.
- [ ] Extend the property test in `document.rs` with a save between edits and with a replacement of the whole text
  by its LF form. Undoing everything still gives the original.
- [ ] Remove known issue 21. In `stack-decision.md` the row for `similar` says that it tells which lines a replaced
  text kept.
- [ ] Commit: `fix(ui): set line endings when an edit is made, not on save`

## Task 2: the document as pieces

**Files:** create `crates/markdown/src/pieces.rs` and `crates/markdown/src/pieces/tests.rs`; change
`crates/markdown/src/lib.rs`, `crates/markdown/tests/properties.rs`, `crates/markdown/benches/parse.rs`, the spec and
`docs/architecture.md`.

**Adds**, public in `nagira-markdown`:

```rust
pub fn split(text: &str) -> Vec<Piece>;

pub struct Piece {
    pub range: ByteRange,    // whole lines, with the blank lines after them
    pub content: ByteRange,  // the text without the markers before it; empty for an empty item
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
    pub width: u16,           // columns from the marker to the item's text
    pub starts: bool,         // whether the item's marker is in this piece
}
pub enum Place { Only, First, Middle, Last }  // in a block that was cut
```

- [ ] Tests, each comparing the source of the pieces and their kind and levels:
  - `a_list_is_cut_at_its_items_at_any_depth`: `- a\n  - b\n    1. c\n- d\n` gives four pieces with 1, 2, 3 and 1
    levels. `starts` is true for the innermost item of each.
  - `each_block_in_an_item_or_a_quote_is_a_piece`: `- a\n\n  b\n` and `> a\n>\n> b\n` give two pieces each. The second
    one in the item has `starts: false`.
  - `blank_lines_belong_to_the_piece_before_or_to_the_first`: `\n\na\n\n\nb\n` gives `\n\na\n\n\n` and `b\n`.
  - `empty_items_and_quotes_are_pieces`: `- a\n-\n- b\n` gives three, the second `Empty`; `>\n` gives one.
  - `text_without_a_block_is_source`: `[a]: x\n[b]: y\n\ntext\n` gives a `Source` piece with both definitions and a
    paragraph. A definition inside a quote has the quote as its level.
  - `an_item_knows_its_width`: `123. > a\n     > b\n` has width 5, `-\ta\n` has 4, `-\n  a\n` has 2, and
    `-      code\n` has 2, since the text of that item is indented code.
  - `numbers_and_boxes_are_as_shown`: `7. a\n7. b\n` has 7 and 8; `- [x] a\n` has `Some(true)`.
  - `front_matter_is_code`: a YAML block at the top is one `Code` piece with a closed fence.
  - `long_code_is_cut_at_lines`: 200 lines in a fence give 4 pieces: `First`, `Middle`, `Middle`, `Last`. An unclosed
    fence has `closed: false`. A single line of 1 MB is one piece.
  - `a_paragraph_over_the_limit_is_source`, and one exactly at the limit is not.
  - `a_text_of_blank_lines_has_no_pieces`, and neither has an empty text. Stage 2 draws the empty row there.
- [ ] Properties in `properties.rs`, over random Markdown with lone CR added to its pieces, and over the round-trip and
  stress files: the ranges are in order and cover the text exactly, unless it has only blank lines; none is empty;
  each starts at the start of a line and never between `\r` and `\n`; `content` is inside `range`.
- [ ] `split` in one pass over the parser's events:
  - A piece starts at the line of the first container opened since the last leaf, or of the leaf itself.
  - A tight item has no paragraph event: its first inline event opens a paragraph, the next block event closes it.
  - Before each block event, lines passed over that hold more than spaces, tabs and `>` become `Source`.
  - An item or quote that ends without a leaf gives an `Empty` piece.
  - `content` runs over the inline events. When the byte before the first one is the backslash of an escape, it
    starts there: without it, `\*a*` would become emphasis.
  - The limits are the constants `PIECE_LINES = 64` and `PIECE_BYTES = 16 * 1024`.
- [ ] Benchmark `split stress-20k` beside `parse`. Expect about 10 ms on the dev PC; record it in the commit.
- [ ] Update the spec with the three decisions above, and the crate table in `architecture.md`.
- [ ] Commit: `feat(markdown): cut a document into pieces with their context`

## Task 3: inline ranges of a piece

**Files:** create `crates/markdown/src/inline.rs` and `crates/markdown/src/inline/tests.rs`; change
`crates/markdown/src/lib.rs` and `crates/markdown/tests/properties.rs`.

**Uses:** `Piece`, `Level` from task 2. **Adds**, public in `nagira-markdown`:

```rust
pub struct Definitions(/* owned, so it outlives an edit of the text */);
impl Definitions { pub fn of(text: &str) -> Self; }

pub fn inlines(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<InlineRange>;
pub fn line_prefix(line: &str, levels: &[Level]) -> usize;

pub struct InlineRange { pub range: ByteRange, pub kind: InlineKind }  // the whole construct, outer before inner
pub enum InlineKind {
    Text,
    Character(String),            // an escape or entity, and the text it stands for
    SoftBreak,
    HardBreak,
    Html,
    Code { content: ByteRange },
    Emphasis, Strong, Strikethrough,
    Link { dest: String },
    Image { alt: String },
}
```

The builder in `build.rs` has a private `InlineKind`; it becomes `OpenInline`.

- [ ] Tests:
  - `constructs_have_their_whole_range`: `a **b *c* d** ~~e~~ [f](g "h")` slices to `**b *c* d**`, `*c*`, `~~e~~` and
    `[f](g "h")`.
  - `code_content_leaves_out_the_ticks_and_one_space`: ``` `` a`b `` ``` gives ``a`b``; two spaces between single
    ticks stay.
  - `escapes_and_entities_are_characters`: `\*` has the range of both bytes and stands for `*`; `&amp;` for `&`.
  - `reference_links_need_the_definitions`: `[a]` is a link with the definitions of `[a]: x`, and text without them.
  - `markers_on_the_next_line_are_in_no_range`: `> a\n> b`, `- a\n  b`, `> - a\n>   b` and `123. > a\n     > b`, each in
    LF, CRLF and lone CR.
  - `a_lazy_line_is_part_of_the_paragraph`: `> a\nb`, and `> a\n===`, where `===` is text.
- [ ] Property, over the same random texts and files as task 2: for every `Paragraph` and `Heading`, `inlines` gives
  what the events of the whole document give inside its range. It must run at least 2,000 cases in CI.
- [ ] `inlines` joins the lines of `content` without the prefix of each line after the first, parses them with
  `Parser::new_inline_with_refs`, and moves the ranges back. Other kinds give an empty list.
- [ ] `line_prefix` takes up to three spaces, a `>` and one space for a quote, and `width` columns for an item, with
  tab stops of four. It stops at the first level the line does not have. A paragraph also loses the spaces after it.
- [ ] Commit: `feat(markdown): give the byte ranges of a piece's inline content`

## Task 4: what a field shows

**Files:** create `crates/render/src/field.rs`, `crates/render/src/field/tests.rs` and `crates/render/tests/field.rs`;
change `crates/render/src/lib.rs`, `crates/render/benches/layout.rs` and `docs/architecture.md`.

**Uses:** tasks 2 and 3, and `Style` and `Span` from `nagira-render`. **Adds**, public in `nagira-render`:

```rust
pub fn field(text: &str, piece: &Piece, definitions: &Definitions) -> Field;

pub struct Field {
    pub body: ByteRange,         // in the document: the piece without the blank lines around it
    pub text: String,            // as long as `body`, with the same character boundaries
    pub hidden: Vec<ByteRange>,  // in `text`: in order, apart, never empty
    pub units: Vec<Unit>,        // in `text`: edited and passed as a whole
    pub spans: Vec<Span>,        // in `text`
}
pub struct Unit { pub range: ByteRange, pub kind: UnitKind }
pub enum UnitKind { Break, Character, Image { alt: String } }
```

`Table` and `Rule` give a field with everything hidden: stage 2 draws them as Read mode does. The role, depth and
marker come from the piece, so they are not repeated.

- [ ] A test helper `shown(&Field) -> String`: the text without what is hidden.
- [ ] Tests:
  - `the_syntax_is_hidden`: `## a **b** ##\n` shows `a b`, `Title\n===\n` shows `Title`, `- [x] a\n` shows `a`,
    `[a](b)` shows `a`, and `` `a` `` shows `a`. The spans cover `b`, `a` and `a`.
  - `a_wrapped_paragraph_shows_spaces`: `> a\r\n> b\r\n` shows `a b`, and one `Break` covers `\r\n> `.
  - `a_hard_break_shows_a_line_break`: two spaces, or a backslash, then CRLF: shows `a\nb`, in one `Break`.
  - `escapes_and_entities_show_their_character`: `\*` shows `*`, `&eacute;` shows `é`; each is one `Character`.
  - `an_entity_longer_than_its_source_shows_as_written`: `&nGt;` is 5 bytes and stands for 6.
  - `code_shows_its_lines_without_the_fences`: with LF and CRLF, in an item and in a quote, with an indented fence,
    without a closing fence, and as indented code. A cut block shows the same as its pieces one after another.
  - `raw_html_and_source_show_as_written`, without the markers of a quote around them. Inline HTML shows too.
  - `an_image_is_one_unit`: hidden, with its alt text in the unit.
  - `an_empty_code_block_heading_or_item_shows_nothing`, and does not panic.
- [ ] Tests over the round-trip and stress files in `tests/field.rs`, and as a property over random Markdown:
  - `text` has the length and character boundaries of `body`, and `text` is the document's but for bytes in units
    and `\r`.
  - Every range is inside `text` and on a character boundary.
  - A paragraph or heading without an image shows the same text, with the same styles on it, as its row in
    `items(&parse(text))` without the marker. The entities longer than their source are the one exception.
- [ ] `field` hides what is in `body` and in no leaf (text, character, break, code content, HTML). This one rule
  covers marks, link tails, heading markers, backslashes and prefixes. Code and source go line by line with
  `line_prefix`; the lines of a fence are hidden with their break. A tab that is only partly indent stays shown.
- [ ] Benchmark `field` over the first 100 pieces of the stress document. It runs for the mounted pieces, about 20,
  after each edit: it must stay under 1 ms for them.
- [ ] Commit: `feat(render): derive what an editor's field shows from a piece`

## Finish

- [ ] Review the whole branch against the spec's stage 1.
- [ ] Run `cargo deny check` and `cargo machete`.
- [ ] Time the start and the scroll of the viewer on the 20k-line document before and after, in a release build.
  Nothing should change.
- [ ] Mark stage 1 done in the spec.

## Inputs to look at in review

1. A paragraph with a lone CR: one flowing paragraph, and the `\r` is still in the file after an edit elsewhere.
2. Tabs as list indents: the text starts where Read mode starts it.
3. A document of only link definitions, or only blank lines: no panic, and nothing is lost.
4. A very long line, 1 MB without a break: one piece, and no time that grows with its square.
5. A NUL byte, or characters of zero width: shown as Read mode shows them, or as written.

Tasks 2 to 4 test 1 to 4. The corpus files `nul-byte.md` and `zero-width-chars.md` cover 5.

## Left for stage 2

- Splitting again after an edit, the worker and `BlockId`: they need edits to be tested against. Cuts are counted
  from the start of a block, so a line added at the top of a long code block moves every later cut. Stage 2
  decides whether to keep the old cuts.
- Replacements of byte ranges in `nagira-core`, and everything on screen.
