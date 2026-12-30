# Plan: formulas and chemistry in Edit mode

Date: 2026-12-25. Spec: [formulas in Edit mode](../specs/2026-12-25-formula-editing.md). Status: **in work**, tasks 1 to 12, 20 to
23 and 32 are built.

**Goal:** Edit mode shows formulas as Read mode does, and one changes them there: at first in a line with the TeX, then
in the drawing itself. "Insert formula" and "Insert chemistry" make new ones. Read mode and Source Edit do not change.

**How:** `nagira-markdown` says where the formulas of a paragraph are, writes a changed one back, and chooses the signs
around it by reading the paragraph again. `nagira-render` makes each formula one unit of a field. On the page a picture
stands for the unit. An open formula keeps the caret of the page inside it, and has a real Rune text field with the TeX: first in a panel under the picture, later clear and over it. For the drawing a small reader of our own cuts the
TeX into parts, the engine draws it a second time with a color for each part, and from these colors come the places.

## Rules for every task

- Test first: write the tests, see them fail, then write the code.
- Each task ends with its diff read through, one commit, and these clean: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`,
  `cargo clippy -p nagira-ui --all-targets -- -D warnings` (without `math`) and
  `cargo nextest run -p nagira-ui --features mhchem math`.
- **The first version** has the tasks 1 to 14, 20 to 28, 32 and a short 34. The tasks 15 to 18, 29 to 31 and 33 come
  later. Until then a formula that the drawing cannot take, such as a matrix or chemistry, opens its TeX line.
- Work on the branch `math-edit`. **Stages 1 to 3 are merged together,** once formulas can be edited in the drawing, and
  stages 4 and 5 each by itself. Every stage ends in an app that works. Within a stage a commit only has to build and
  pass.
- An edit is one `Replacement`, as small as it can be. Nothing else writes to the document. The tests compare whole
  texts, byte for byte.
- Files stay under about 500 lines and functions under about 50. `edit.rs` (675), `page.rs` (660), `page/draw.rs` (532)
  and `page/keys.rs` (521) are over that already: what is new goes into files of its own, and these get calls only.
- No `unsafe`, no panic on any text, no new dependency. `nagira-markdown` knows nothing of the engine.
- What only a later task calls (4, 10, 23, 24) has `#[cfg_attr(not(test), expect(dead_code, reason = "…"))]` until then,
  as the worker had, or clippy stops the commit. Nothing of it is left at the end of a stage.
- All texts for the user are in the four catalogs, and `Message::ALL` is counted again.
- A bug found on the way that is not of the task goes to [known issues](../known-issues.md), with the next free number.

**At the end of each stage:** the measures of [task 34](#task-34-look-measure-and-document) that the stage touches, the
status of this plan and the spec, and a commit `docs: …` for them. Stage 1 also corrects the specs of math and Edit
mode.

## Checked before planning

With small programs outside the repository, against the pinned Rune, RaTeX 0.1.16, the drawing code and the dollar rules
of this branch, in debug builds and without a window.

**Pictures in a field** (`El::inline_image` does nothing on a field; `Mark::Pill` with `El::pill_inline_image` does):

| Tried | Came out |
|---|---|
| A pill over all of `$x$` | Drawn, one stop for the arrows on each side, typed text goes behind it |
| A pill over a formula with a line break in it | **Rune drops the pill** and shows the source |
| A pill over the **first byte**, all other bytes of the formula concealed | Works for one line, for `$$` over three lines, with `> ` before each, and within `**`. The caret goes from before the formula to behind its last byte. A screen reader gets the label (`ab TEX cd`), and the input method opens beside the picture |
| `$$x$$` among text on a line of its own | Works: a drawn line break in place of its first and of its last byte, the pill on the second one. It makes two more stops for the arrows, both **inside** the formula |
| A lone `$$…$$`, centred | Works with `Align::Center`: the caret is right on both sides |
| A lone one of 900 points in a page of 400 | Works in a `scroll_x` box with the field as wide as the picture: it scrolls to the caret |
| A picture in a box wider than itself | Rune keeps its shape and centres it in the box |
| Right-to-left text | The picture is right. **The caret before it is one picture's width too far to the left**, a fault in Rune |

**The paragraph as a text with a box** (`El::inline`) in place of the field, in 21 cases: at the start, middle and end
of wrapped text, glued to brackets, beside line breaks, with bold, right-to-left and mixed text, at three widths. The
height is the same in all. The box is where the picture was, to 0.01 points, and in mixed text to 1.8 points.

**The places in the drawing,** with a reader of about 150 lines, for the 54 readable or drawable formulas of
`corpus.txt` and 26 more, each in the large style and in that of text:

| Tried | Came out |
|---|---|
| The corpus | 49 formulas are read. All 49 have the same shapes at the same places with marks, in both styles |
| Where the mark goes | It has to go around a sign **and its scripts**. Around the sign alone, `\sum_{i}^{n}`, `\max_{i}`, `\overbrace{a}^{n}` and even `f_i` move |
| `a_1 + \dots + a_n`, `x_1, \cdots, x_n`, `f \colon A \to B`, `\sum\limits_{i}^{n} i`, `\textcolor{#000002}{a} + b` | All right, with the care that the spec asks for |
| Letters that the KaTeX fonts lack: `ж^2 + ș`, `\frac{я}{日本}`, `\text{если } x`, `\hat{ж}`, `\text{ab €}` | **All right with marks** |
| `x²` | Not the same with marks, as the spec says |
| Empty boxes, `\frac{}{}`, `x^{}`, `\sqrt[]{}`, `\left(\right)`, with `\square` | Each has its place |
| Places | 794 signs, 1,484 places. Only `\colon`, which gets no mark, and spaces have no rectangle of their own |
| A click in the middle of each sign and each empty box | Right in all, with the rule of task 24 |

**The field over the drawing:** for 10 formulas and each of their 89 places, Rune's caret and the area of the input
method were where the drawing has them, also with `にほ` being composed there. A screen reader gets "Formula" and the TeX.
Rune takes the first line that has the byte of the caret. So the line has to be cut at that byte: then `x^2` has both
its places at byte 3.

**The signs:** the order of the spec under "What waits", run over the real reader for the texts in the tables of tasks 4
and 6. Their bytes were first worked out by hand.

**By reading:** `math.rs` keeps the ranges of formulas to itself. `Page::has_field` takes a paragraph without letters
for one without a caret. Rune leaves Tab to the page in a field with a pill, as in plain text. `TextEdit::from_parts`
turns on Rune's own Ctrl+B, `set_marks` does not.

Not checked: macOS, Linux, times in release beyond those in the spec, and the page itself. A real input method and
Narrator were tried since, on Windows ([task 19](#task-19-try-the-field-over-the-drawing-in-the-app)).

## Decisions

1. **A picture is a pill on one byte.** The unit keeps its whole range, and the page writes nothing by the pill. A
   formula that waits, failed or is over the 200 has a replacement with its TeX instead, which is one stop as well. So
   the stops of the caret do not change when a drawing arrives.
2. **The field in the state and the drawn one always have the same marks.** Rune moves the caret in the one by the
   layout of the other. So the pictures are put in when the page changes and when a drawing arrives, never while the
   view is built.
3. **The page never leaves a caret inside a unit.** It moves on in the direction of the key. This takes care of the two
   stops inside a `$$` among text.
4. **`FormulaPlace` has the number of the formula in its paragraph,** not its bytes. After each edit the formula is
   looked up again, as a cell is.
5. **Signs are chosen by reading, never by a list of cases.** `works` is one function, for a formula and for text beside
   one.
6. **Scripts are a part of their own,** after their base. The mark of the base goes around both.
7. **One panel and one row of buttons** for the TeX line, the reaction and the drawing.
8. **A second worker for the open formula,** made when the first one opens and kept until the app ends. It may leave one
   slow thread behind, not three. Made anew each time, it would forget that thread and could leave one at each opening.
9. **The Rune field gets its lines anew in each frame,** cut at every place of the caret and around every sign, not only
   where the caret is. A screen reader keeps the number of a line, so a line must not get another one because the caret
   moves. They are a few dozen numbers.
10. **A space beside a `$$` with its own line stays to be seen,** at the start of the next line. It is in the text.
11. **In right-to-left text** the caret before a picture is wrong until Rune mends it. It becomes a known issue. What is
    typed goes to the right place.
12. **A `$$…$$` among text is at the left.** A field can centre it, but then the caret before and behind it stands at
    the edges of the page, far from the formula.

## Order and size

| Stage | Tasks | Lines with tests |
|---|---|---|
| 1. Formulas in Edit mode, changed as TeX | 1 to 14 | 3,000 |
| 2. Insert | 15 to 18 | 1,200 |
| 3. The caret in the drawing | 19 to 28 | 3,500 |
| 4. Selecting and names | 29 to 31 | 1,800 |
| 5. Grids | 32, 33 | 1,200 |
| Look, measures, documents | 34 | |

The tasks follow each other, but **task 19 is done first of all:** it uses nothing of stages 1 and 2, and these are not
merged without stage 3. Tasks 20 to 23 use nothing of the page and can be built beside stage 2. Before task 2, `main`
comes into the branch, for the diagrams of Read mode. **Tasks 2, 3, 9 and 10 are shared with the editing of
diagrams.** If that is merged first, only what is said here of formulas is left of them.

# Stage 1: formulas in Edit mode, changed as TeX

## Task 1: where the formulas of a paragraph are

**Files:** `crates/markdown/src/math.rs`, `math/again.rs`, `inline.rs`, `lib.rs`, their tests; for the new kind also
`edit/shown.rs`, `tests/properties.rs` and `crates/render/src/field.rs`, which match on every `InlineKind`.

```rust
// inline.rs
/// The signs around a formula.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signs { /** `$…$` */ Dollar, /** `$$…$$` */ Dollars, /** Backticks within dollars. */ Ticks(u32) }

pub enum InlineKind { /* … */ Math { /** Without signs and prefixes. */ tex: String, signs: Signs } }

/// As `inlines`, with the formulas of `piece`. What is inside one is not listed.
#[must_use]
pub fn inlines_with_math(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<InlineRange>;

// math.rs
/// All parts of `text`, one paragraph, heading or cell without prefixes, each with where it is. The formulas are
/// among them: a list of these alone would not say where the text beside them is.
pub(crate) fn find(text: &str, …) -> Vec<(Part, Range<usize>)>;
```

- `find` and `parts` share `runs`, `pairs`, `is_money` and `code_formulas`. There is no second set of rules.
- The text between formulas is read with each formula taken out, as `read_again` does, and the places are mapped back.
- `inlines` stays as it is until task 7, so nothing changes on the page.

**Tests:** `a_formula_has_its_place`, on the first piece:

| Text | Kinds and ranges |
|---|---|
| `a $x$ b` | Text 0..2, Math 2..5 `x` Dollar, Text 5..7 |
| `**$x$**` | Strong 0..7, Math 2..5 |
| `[$x$](u)` | Link 0..8, Math 1..4 |
| `$a_1 b_1$` | Math 0..9, no Emphasis |
| `$a\$b$` | Math 0..6 `a\$b`, no Character |
| `` $`x`$s `` | Math 0..5 `x` Ticks(1), Text 5..6 |
| `> $$\n> x\n> $$` | Math 2..13 `\nx\n` Dollars |
| `$5-$10`, `$x$s`, `$ x$`, `\$x$` | No Math |

Property tests: `the_field_has_the_formulas_of_read_mode` (for random documents of text, formulas, containers and all
line endings, the `tex` and `signs` of all pieces are those of `parse_with_math`, in order), and
`without_a_dollar_nothing_changes` (both functions give the same).

**Commit:** `feat(markdown): say where the formulas of a paragraph are`

## Task 2: two faults in the rules for code

**Files:** `crates/markdown/src/edit.rs`, `edit/between.rs`, `edit/delete_between.rs`; new `edit/code_line.rs`, tests.

Two faults: a deletion that joins lines of code can leave a line without the indent of its item, which ends the item and
the block. And code on a line that lacks the space after a `>`, or the indent of its item or fence, loses as many spaces
of its own. One rule mends both. No line but the first and the last that the edit writes into or joins is touched.

```rust
/// Gives the first and the last line that an edit wrote code into what they lack of quote marks, the space after a `>`,
/// and the indent of their item and fence. A line that reads as `wanted` keeps its start.
pub(super) fn with_starts(at: Spot<'_>, edited: Edited, wanted: &str) -> Edited;
```

**Tests:** `code_stays_in_its_item`: in `- a\n\n  ```\n  x\n\n  yz\n  ```\n`, deleting 15..19 gives
`- a\n\n  ```\n  x\n  z\n  ```\n`. `an_indent_is_kept_after_a_bare_quote_mark`: in `> ```\n>\n>   a\n> ```\n`, deleting
7..10 gives `> ```\n>   a\n> ```\n`. `an_indent_is_kept_in_a_fence_with_one`: in `  ```\n\n  ```\n`, `  a` typed at 6
gives `  ```\n    a\n  ```\n`. `a_line_that_reads_right_keeps_its_start`: `b` typed at the end of `>x` in a fence adds
no space, and `  a` typed at 7 in `> ```\n>\n> ```\n` gives `> ```\n>   a\n> ```\n`, as today. A random test over
quotes, items, both fences and all line endings: the code is the wanted one, it is still one block, and no byte outside
it changed. Known issue 55 goes.

**Commit:** `fix(markdown): keep a line of code in its item and its indent`

## Task 3: a `math` block is one piece

**Files:** `crates/markdown/src/pieces.rs`, `pieces/splitter.rs`, `lib.rs`, `edit/code_line.rs`, `edit/lists.rs`,
`edit/delete_between.rs` with `delete_between/own.rs`, `edit/between.rs`; new `edit/fences.rs`;
`crates/render/src/math.rs`; tests.

```rust
// pieces.rs
/// Whether code with this info string is a formula. Read mode and Edit mode ask the same.
pub fn is_math(info: &str) -> bool;
impl Piece {
    /// Whether the piece is a whole `math` block with a closing fence, which has a formula and no text to edit.
    pub fn is_math(&self, text: &str) -> bool;
}
// edit/fences.rs
/// `edited`, with longer fences if a line of the code would close the block now.
pub(super) fn with_longer_fences(at: Spot<'_>, edited: Edited) -> Edited;
```

- `is_math`: the first word is `math`, as `of_code` has it today. In Edit mode the fence also has to be closed, and an
  open one is edited as code. Read mode draws both, as today. A block up to `PIECE_BYTES` is one piece, whatever the
  number of its lines. A longer one is cut as other code, and edited as code.
- The fences get one mark more than the longest line that would close. That is one replacement. `Spot::write_code`
  asks for it, so typing, deleting and Enter have it, and so does Shift+Tab, which can bring such a line to the left.
- Deleting the block is `Page::delete_selected` over its bounds, as for a table. It has to leave no fence. So
  `is_bare` in `delete_between.rs` counts a `math` block of one piece as a block without text, and gets the text for it.
  Copying in `between.rs` asks the same, so a cut takes what it deletes. Text right below the block gets a blank line
  when that goes, as below a rule.

**Tests:** `a_math_block_is_one_piece` (100 lines: one piece; the same with `rs`: two; 17 KB: more than one).
`a_closing_line_makes_the_fences_longer`: in `` ```math\nx\n```\n ``, a line break and three backticks typed at 9 give
````` ````math\nx\n```\n````\n `````, with the caret at 14, and the replacement is 3..10. With `~~~` the fences are
tildes, and a closing fence that is long enough stays. `a_math_block_goes_whole`: at each place where the tests for
tables delete one, a block leaves the same text. In quotes, in items and at the end of the document too.

**Commit:** `feat(markdown): keep a math block whole when it is edited`

## Task 4: the signs around a formula

**Files:** new `crates/markdown/src/edit/signs.rs`, `edit/signs/around.rs`, `edit/signs/tex.rs`, and `edit/signs/tests.rs`
with `document.rs` and `random.rs`.

```rust
/// The place of a formula in the document: the formula with its signs, or what is in its place.
pub(super) struct Around<'a> { at: Spot<'a>, place: Range<usize> }

/// The TeX as the lines it has in the document, with the caret.
pub(super) struct Tex { lines: Vec<Line>, caret: (usize, usize) }
/// `start` is the line break before the line and the quote marks and indents behind that, as they are written.
struct Line { start: String, text: String, is_edited: bool }

/// The TeX with its signs, and where the caret is in that.
pub(super) struct Form { signs: Signs, tex: Tex, source: String, caret: usize }
pub(super) enum Choice { Written(Form), /** Only blanks are left. */ Empty, None }

/// The first form of `tex` that works. `padded` is how many backticks are around it now, if they have a space beside
/// them.
pub(super) fn choose(around: &Around<'_>, first: Signs, tex: Tex, padded: Option<u32>) -> Choice;
/// Whether the block has this formula, and all else in it as before.
fn have(lines: &Lines<'_>, form: &Form) -> bool;
```

- The order is that of the spec. At most 12 readings, and one or a few to compare them with. A step that gives a
  text that was tried is left out.
- **The lines keep what they start with,** so an edit changes no line ending and no quote mark of a line that it does not
  join. More than one line can be edited, since a paste brings several.
- **Joining** puts a space in place of the break before each edited line, and of the blanks after it. If that is not
  enough, also of the break behind the last. After a line with a `%` that has no `\` before it, nothing is joined.
- `have` compares two readings: with the form, and with the formula that is there now. The kinds, texts and addresses of
  `inlines_with_math` are the same but for the place, and so are all blocks, their quotes and items, and the
  definitions. The TeX is that of the form, but for blanks at the start of its lines.
- Where no formula is yet, `, ,` stands for one. A comma is a sign, as `$` is, so `**` beside it reads the same. One
  comma alone could be an address, as in `[a]: ,`, in which no formula is. Two with a space cannot. But they do not keep
  other signs apart: in `from $5 (, ,) to 6$` the amounts are a formula. Then `` $`x`$ `` or `$x$` stands for it. The text
  before the edit is no measure there: a typed letter is new, and a join can change the kind of the block.
- It splits only the lines of this block, below what `signs/above.rs` (from [task 6](#task-6-text-beside-a-formula) on)
  gives: the real block right above it, if no blank line is between the two, and before that what opens the quotes and
  items that go on in it. That is a line with a marker for each, as wide as the real one, and a blank line in them.
  Where there are none it is only a blank line, so nothing at the start is front matter. A wide item gets a number,
  since five spaces after a `-` begin code. What a line is depends on what is right above it, as below a definition,
  HTML or a table, so no made-up line can stand for that.
- The block above can itself depend on the one above it. So it is read there, and if its kind, levels or length are not
  those in the document, more blocks go before it: two, then four, twice as many each time. So a long row of such blocks
  is read a few times, not once for each block. Of a block over 16 KiB the first two lines and the last are enough. Only
  definitions can read otherwise then, if the last one has more than one line.
- The underline of a heading is one of the lines, and so is the start of the line below the block. A line below that is
  like the second row of a table is read whole, since all its columns count. If the block does not read as in the
  document then, the whole document is read. `is_same_block` of today is not enough: it takes the prefixes off, and
  `2. y` ends an item only on a line that has no indent.
- A form can also make front matter of all above it, with a line that has only `---` and an odd space. The whole
  document tells.

**Tests:** `the_first_form_that_works`, with `¦` for the formula:

| Around | First signs, TeX | Written |
|---|---|---|
| `¦` | `$`, `x` | `$x$` |
| `¦s`, `a¦`, `5 ¦0`, `# ¦s`, `**¦s**`, `[¦s](u)` | `$`, `x` | `` $`x`$ `` |
| `**¦**` | `$`, `x` | `$x$` |
| `` $`x`$¦ `` | `$`, `y` | `` $`y`$ `` |
| `$x$¦` | `$`, `y` | `None`: with either alone the other is text, so [task 6](#task-6-text-beside-a-formula) changes both |
| ``a ` b ¦s`` | `$`, `x` | ``` $``x``$ ``` |
| `¦s` | `$`, `` ` `` | ``` $`` ` ``$ ``` |
| `¦` | `$`, `a + b` and a space | `$a + b$` |
| `¦` | `$`, `a\` | `$a$` |
| `¦` | `$`, `a\` and a space | `` $`a\ `$ `` |
| `¦` | `$`, `\text{$x$}` | `` $`\text{$x$}`$ `` |
| `(¦)` | `$$`, `f[a](` | `` $`f[a](`$ `` |
| `(¦)` | `$$`, `f[a](b)` | `$$f[a](b)$$` |
| `¦$`, `` ¦$`b`$ `` | `$$`, `a` | `` $`a`$ `` |
| `¦` | `$$`, `\text{$x$` | `$$\text{$x$$` |
| `¦` | `$`, `a\n+b` | `$a\n+b$` |
| `¦` | `$`, `a\n+ b`, line 1 | `$a + b$` |
| `¦` | `$$`, `\na\n- b\n`, line 2 | `$$\na - b\n$$` |
| `¦` | `$$`, `\na\n=\nc\n`, line 2 | `$$\na =\nc\n$$` |
| `¦` | `$$`, `\n- a\n`, line 1 | `$$ - a\n$$` |
| `¦` | `$$`, `\na\n\nb\n` | `$$\na\nb\n$$` |
| `- a\n  ¦` | `$`, `x\n1. y`, line 1 | `$x 1. y$` |
| `- a\n¦` | `$$`, `x\n2. y`, line 1, with no indent on either line | `$$x 2. y$$` |
| `¦` | `$$`, `\na % c\n+ b\n`, line 2 | `None` |
| ``a ` b ¦`` | `$`, `` \text{`c'} `` | `None` |
| `\¦` | `$`, `x` | `None` |
| `¦` | `$`, a space; `$$`, `\n\n` | `Empty` |

`a_form_works_as_in_the_whole_document`: for random documents and TeX, what the lines of the block say of each form is
what the parser reads in the whole document. There are 12 forms in the order, so more readings cannot be.

**Commit:** `feat(markdown): choose the signs around a formula by reading it`

## Task 5: a formula in its document

**Files:** new `crates/markdown/src/edit/formula.rs`, `edit/formula/source.rs`, `edit/formula/new.rs`,
`edit/formula/tests.rs`, `tests/formula/`; `edit.rs`, `edit/cell.rs`, `edit/shown.rs`, `edit/paragraph.rs`,
`edit/enter.rs`, `edit/link/block.rs`.

```rust
/// A formula that is edited. Its TeX is without prefixes, with `|` for the `\|` of a cell, and without the empty first
/// and last lines of a `$$`. A `math` block is a formula too.
pub struct FormulaSpot<'a> { /* the TeX as pieces of the source */ }
impl<'a> FormulaSpot<'a> {
    /// The formula `index` of the piece, or of `cell` in it.
    pub fn new(at: Spot<'a>, cell: Option<(&'a Grid, Cell)>, index: usize) -> Option<Self>;
    pub fn tex(&self) -> &str;
    /// `None` for a `math` block.
    pub fn signs(&self) -> Option<Signs>;
    pub fn range(&self) -> ByteRange;
    /// Whether Enter can put a line break in it. `first` are the signs it had when it was opened.
    pub fn has_lines(&self, first: Option<Signs>) -> bool;
    /// Where byte `at` of the TeX is in the document, and the other way round.
    pub fn place(&self, at: usize) -> u32;
    pub fn at(&self, caret: u32) -> usize;
    /// What makes the formula `tex`, whose caret is at `at`. `first` are the signs it had when it was opened.
    /// A `math` block has none.
    pub fn write(&self, first: Option<Signs>, tex: &str, at: usize) -> Written;
}
/// The same for a formula that is not in the text yet, or not any more. `comma` is the edit of `text` that types a
/// comma there. `tex` has its empty first and last lines.
pub fn write_new(text: &str, ending: LineEnding, split: &Split, comma: &Edited, first: Signs, tex: &str,
    caret: usize) -> Written;
pub enum Written {
    /// `now` is the TeX that the document has then. It is behind `tex` while something waits.
    /// `shown` is there if that is not the TeX that was given: line breaks became spaces, or spaces at the start of a
    /// line went where they are not read. It is the TeX to show from then on, with what waits, and its caret.
    Edited { edited: Edited, now: String, shown: Option<(String, usize)> },
    /// Nothing is left but what waits. The formula goes, with its signs.
    Emptied(Edited),
    /// No signs hold it.
    Refused,
}
```

- The replacement is what differs between the old and the new source of the formula, cut to whole characters. If the
  text is as before, it is empty.
- A line break gets the ending of the document and the prefix of the line before it. In a cell `|` becomes `\|`.
- The empty lines of the new TeX go before it is compared with the old one, and then the empty first and last lines of
  the source come back. So in `$$a$$` the line that Enter opens waits too.
- Each line that stays keeps what it starts with, also a line of a quote without its `>`. The lines are compared one by
  one, since what waits can make the change longer than what was typed. A line counts as edited if it is new, has other
  text, or is below another line because the one between them went. A line that was only pushed down does not, nor does
  the last one if it only has more that waits.
- The TeX line has to follow when line breaks are joined, or the next key would bring them back. `shown` says how. A
  marker alone on a line, as `+`, begins an item once the next line is joined to it: such an edit is refused.
- `Emptied` goes through `delete`, so marks around nothing and blank lines go by the rules of today.
- From here on `edit/shown.rs` reads with `inlines_with_math`, and a formula shows as `IMAGE`. Else `delete` takes the
  signs in the TeX for marks and writes outside the formula: 2..7 of `a $x*y$ b*` would give `a  *b*`.
- **`is_line_break` in `edit/paragraph.rs` is no for an `IMAGE`.** It looks for a line break in the source, so `settle`
  takes a formula of several lines for one and deletes it with the letter beside it. An image with a line break in its
  text is lost like that today.
- `write_new` puts the form in the place of the comma, as one replacement. The page makes `comma` as it does for a typed
  letter: with `insert`, `insert_on_row` or that of the cell, and with `Kept`. So blank lines, marks and line breaks
  around it come by the rules of today, also where there is no piece. The signs themselves cannot go through `insert`:
  it looks for the characters `$y$`, finds a formula, and drops the bold.

**Tests** (`the_document_after_an_edit`, whole texts, with the replacement):

| Document | New TeX | Document then |
|---|---|---|
| `> $$\n> a\n> $$\n` | `ab` | `> $$\n> ab\n> $$\n`, 8..9: all edits take a line break right behind along |
| The same with CRLF | `a\nb` | `> $$\r\n> a\r\n> b\r\n> $$\r\n` |
| `$$\na\n$$`, `$$a$$` | `a\n` | As before, `now` is `a` |
| `$$\na\nb\n$$` | `b` | `$$\nb\n$$`, 3..5 |
| `$x$` | `x` and a space, then `x y` | As before, then `$x y$` |
| `$a+b$` | `a+` | `$a+$` |
| `` $`x`$s ``, first `$` | `xy` | `` $`xy`$s `` |
| `a **$x$** b` | nothing | `a  b`, and `Emptied` |
| `a $x*y$ b*` | nothing | `a  b*`, and `Emptied` |
| `- $$\n  a\n  $$\n` | `a\n+ b` | `- $$\n  a + b\n  $$\n` |

In a cell with `$a$`, the new TeX `a|` gives `$a\|$`, and `tex()` is `a|` again.

`a_letter_beside_lines_goes_alone`: in `$$\nx\n$$a`, deleting 7..8 leaves `$$\nx\n$$`, and in `![a\nb](u)a`, deleting
9..10 leaves `![a\nb](u)`. A space can be typed behind both.

`a_formula_comes_back` (`write_new` after `Emptied`, with its `Kept`): `y` for `x` in `a **$x$** b`, `a\n$x$\nb`,
`$x$ b`, `- $x$`, `> $$\n> x\n> $$\n` and `- a\n\n  $$x$$\n` gives the same text with `y`. In an empty document `$$` and
`x` give `$$x$$`.

Random tests in `tests/formula/`, over the corpus, hard texts (`` ` ``, `$`, `\`, `%`, `|`, brackets, blanks, starts of
blocks) and random ones, in paragraphs, headings, quotes, items, cells, `$$` and `math` blocks, with LF, CRLF and CR:

- `writing_the_same_changes_nothing`: the replacement is empty.
- `an_edit_changes_only_its_formula`: all bytes outside of the formula are the same, and all lines of it that stay. The
  document has `now` there, and all other blocks and formulas read as before. The caret is where it was asked for, and
  `Change::revert` gives the first bytes. After `Emptied` only the formula is gone, with marks and spaces beside it.
- `lines_stay_lines`: in a `$$`, a line break at each place and then a text, and deleting all of a line, leave one
  formula with all of its TeX, with and without empty first and last lines.
- `each_formula_of_the_corpus_can_be_typed` and taken away, letter by letter: the signs change only behind a `\ `.
- `a_formula_that_went_comes_back`, with the same bytes, where a letter would come back too.

**Commit:** `feat(markdown): change the TeX of a formula in its document`

## Task 6: text beside a formula

**The rule:** after an edit of the text, each formula that was there is still one, with the same TeX, and a new one is
made only of `$` that the user typed as text, never with a sign of a formula that was there.

- **On purpose** is what makes a formula of such text: the `$` that completes it, or a deletion or a join that takes
  away what kept it from being one, as in `$5-$10` without the `10`. Until the caret has gone elsewhere, that formula
  counts as text for the next edit, which can make text of it again.
- **Where no signs can keep a formula,** a format or a link is not made, as Bold on the `10` of `$5-$10`. Typed text and
  a deletion are made, and the formula is text. The spec names that case: a `\` right before it is the usual one.
- It is **one edit**, not a repair after it: the rules never see a text in which a formula is text.

**How:** the rules work on a text in which each formula has signs that hold whatever stands beside it: a row of backticks
that nothing around has. For typing and deleting, a sign that nothing around has stands for each `$` of the text, so none
becomes part of a formula meanwhile. The parser reads each way of writing with the formulas in it, and no rule has to
guess. The result then gets the signs back that each formula had. The parser reads that once more, and only a formula
that is none with them gets one backtick, two, or the shortest free row. If that keeps not all, every formula gets the
free row, one that is none even then is given up, and the others get their old signs back where these work.

**A link with a formula in its label** is not opened by the rules, nor is one with any other `$` there, as `[$5]`: a
sign that stands for the `$` would make another label. In the held text, `[$x$]` and `[$x$][]` are links whose whole
text is one held formula, and the definitions have that as a label. So the rules see a link as any other: what stands
behind it, before it or around it counts as it does for `[b]`. The text gets its bytes back whole. It has no other
signs, and the parser has to read a link there, with blanks around its text or without. What is typed at the start or
end of its text goes outside. In `[text][$x$]` the text is open, with its formulas held, and signs that no rule reads
stand for the `$` and the backticks of the label. Two edits do open `[$x$]`: one of a part of its text, and the form for
links, which sees it with its label written behind the text. For the rules, each text in brackets that is a label in the
document is one with held formulas too, or a mark that goes could make a link of it unseen. Another TeX for a formula in
such a label is refused.

**The lines are read below the real block above them,** as for the [signs](#task-4-the-signs-around-a-formula), but
never with the whole document. If a block with a `$` is right above or below, without a blank line, its formulas are
held too, since the edit can make one block of the two. Below, text can also take in what is between: a definition,
HTML, code by indent, or a table. So all blocks count up to the last one with a `$` that comes before a blank line, the
start of the next item and the end of 16 KiB. The first one counts however long it is.

**Files:** new `crates/markdown/src/edit/beside.rs`, `edit/beside/held.rs`, `edit/beside/labels.rs`,
`edit/signs/above.rs` and tests; `edit.rs`, `edit/signs/around.rs`, `edit/cell.rs`, `edit/join.rs`,
`edit/delete_between.rs`, `edit/format.rs`, `edit/link.rs`, new `edit/formula/both.rs`. What `paragraph/ways.rs` has
since task 5 to guess at text beside a formula goes.

```rust
pub struct Kept {
    /* … */
    /// A formula that the last edits made out of text starts here.
    pub new_formula: Option<u32>,
}
```

- `insert`, `delete`, joining, `delete_between`, `set_format`, `set_link` and their forms in a cell go through it. Text
  without a `$` leaves at once.
- `FormulaSpot::write` and `write_new` do the same if no form of the TeX works beside another formula: each form is tried
  with other signs around that one. The parser reads the formula there and all else as before, or the edit is refused.
- In a cell `new_formula` is moved into its text and back: `CellSpot` makes a new `Kept` and would drop it.
- `set_block` does nothing if a formula has a comment before a line break and the block would have one line.

**Tests** (`signs_change_beside_text`):

| Before | Edit | After, caret |
|---|---|---|
| `$x$` | `s` at 3 | `` $`x`$s ``, 6 |
| `$x$` | `,` at 3 | `$x$,`, 4 |
| `$x$` | `a` at 0 | `` a$`x`$ ``, 1 |
| `$x$` | `\` at 0 | `\$x$`, 1: text now |
| `**$x$**` | `s` at 5 | `` **$`x`$s** ``, 8: both stay bold |
| `$x$ $y$` | delete 3..4 | `` $`x`$$`y`$ ``, 5 |
| `$$\nx\n$$ $$\ny\n$$` | delete 7..8 | Both formulas are there |
| `$$a$$` | `$` at 5 | `` $`a`$$ ``, 6 |
| `$$a$$\n\n$$b$$` | Backspace at 7 | `` $`a`$$`b`$ ``, 5 |
| `$x$` | Bold over all | `**$x$**` |
| `$5-$`, new at 0, also in a cell | `1`, then `0`, at the end | `$5-$10` |
| `$a % c\nb$` | Heading 3 | As before |
| `see $a$ now and $b$` | `is` at 7 | `` see $`a`$is now and $b$ ``: the second one keeps its signs |
| `[$x$]` with its definition | `z` at 5 | `[$x$]z`: the label stays |
| `see [$x$] $y$` with its definition | `` ` `` at 0 | `` `see [$x$] $y$ `` |
| `[a]: u\n    see $y$` | `s` at the end | ``[a]: u\n    see $`y`$s`` |

`deleting_between_two_formulas_keeps_both`, for all pairs of signs. Random keys one after the other, in text with several
formulas, prices, cells, items and quotes: the parser reads each formula that was not deleted with its TeX, or no signs
could keep it, and signs change only where the old ones do not work. The random tests of Edit mode get formulas in their
words.

**Commit:** `feat(markdown): keep a formula when text is put beside it`

## Task 7: formulas in the fields of the page

**Files:** `crates/render/src/field.rs`; `crates/markdown/src/edit/shown.rs`, `inline.rs`; `crates/ui/src/page.rs`,
`page/draw.rs`, `page/input.rs`, `page/keys.rs`, `page/mouse.rs`, `changes.rs`, `lib.rs`, `undo.rs`, `math/cache.rs`,
`view/formulas.rs`; new `page/pictures.rs` and tests.

```rust
// render: a unit. The caret passes it, and an edit takes it whole.
UnitKind::Math { tex: String, signs: Signs, /** Whether it has a line of its own among text. */ is_apart: bool }

// ui, page/pictures.rs
/// How each formula of a field is shown.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Showing { /** Its TeX. */ Tex, /** The same, with the dotted line. */ Failed, Drawn }
/// The field's text with its formulas shown like that: concealed bytes, replacements and pills.
pub(super) fn edit_of(field: &Field, showing: &[Showing]) -> TextEdit;
impl Page {
    /// Puts the drawings that are there into the field with the caret. Returns whether anything changed. It asks for
    /// none.
    pub(crate) fn take_drawings(&mut self, formulas: &Formulas) -> bool;
}
// math/cache.rs
impl Formulas {
    /// What is there for a formula, in whatever look. Asks for nothing, and does not make it count as near.
    pub(crate) fn there(&self, key: &Key) -> Shown;
}
```

- `inlines_with_math` becomes `inlines`, and the old one goes. In `crates/render/tests/field.rs`, `check_edited` no longer
  leaves out the pieces with a formula. Bold goes around a formula whole, and inline code and a
  link treat it as an image.
- `is_apart`: `Dollars`, not alone, directly in a paragraph. A formula that is too wide gets smaller, as in Read mode.
- **Drawings are asked for in one place, and read in another.** Each row asks when it is built, with `Formulas::get`, as
  in Read mode. The row with the caret does so too, but shows what its field has, with the pictures of `there`. If only
  `take_drawings` asked, the formulas of this row would count as far once the page is built, and a full cache would let
  them go and draw them again without end.
- `take_drawings` runs in `poll` behind `take_arrived`, and at the end of `on_page`, `open_page` and `travel`. `poll`
  alone is not enough: an answer to a question, as after Down into a table, can come after it in the same frame, and the
  TeX would flash. It changes the marks only: the text, caret and selection of the field stay.
- **`take_drawings` does nothing while the field has a text that the document has not.** When composed text is written,
  Rune asks for the field before it reports the change, and that calls `on_page`. Marks at the old places would move the
  caret then, and `take_edit` would delete letters of a formula. While text is still composed the drawings come: it is
  not in the text of the field yet.
- Edit mode calls `page_is_built` as Read mode does, and `pixels` is that of Read mode. The version of the rows gets
  `formulas.revision` and `pixels`, or a passive row does not change when its drawing arrives or the window goes to
  another screen.
- `has_letters`, `shows` and `concealed` count a formula. The rule for images stays.
- Left and Right leave a unit in their own direction. Shift with them takes it whole. Backspace behind one and Delete
  before one select it, and the next press deletes. A click selects it, until task 11.
- **A click is on a formula** only if the point is in its picture. Rune gives the same byte for the letter beside it. So
  the page asks Rune at the point, and half a picture to its left and to its right. If the point gives one side of the
  formula and one of the two the other side, it is in the picture. One direction is not enough: in right-to-left text
  the sides are swapped. Hidden marks beside a formula belong to its side (`a **$x$** b` gives 9, not 7), and a `$$`
  among text has its sides inside, around the pill. All three are asked when the button is released: what is asked in
  the answer to the press can be answered after the release.
- After the 200th formula of a field all show their TeX.

**Tests:** in `render/tests/field.rs` the units of `a $x$`, `> $$\n> x\n> $$`, a cell with `$a\|b$`. In `page/pictures`:

- `no_sign_shows_at_any_place_of_the_caret`: for the corpus in each kind of block, before and after the drawing is
  there, the shown text has no `$`, backtick or fence of a formula.
- `the_arrows_pass_a_formula`: in `ab $$\nx\n$$ cd` Right goes 0, 1, 2, 3, 10, 11, 12, 13, and Left back. The same
  before the drawing is there.
- `backspace_selects_first`: in `a $x$` at 5, one press selects 2..5 and changes nothing. The second leaves `a `, by the
  rules of today for a space at the end.
- `a_click_beside_a_formula_does_not_take_it`, also between two formulas, in bold and in right-to-left text;
  `a_drawing_that_arrives_moves_no_caret`, nor ends a composition; `composed_text_goes_to_its_place`: the drawings come
  while `に` is composed at each place of `$x$ $y$ b`, and `日` and `a ` written there give the same text and caret as
  without drawings; `a_composition_over_two_blocks_shows_no_tex`; `a_passive_row_gets_its_drawing`;
  `a_full_cache_comes_to_rest`: with more pictures than it keeps, the caret's among them, in view and scrolled away, the
  worker has nothing to do after a while; `a_paragraph_of_formulas_has_a_caret`;
  `a_selection_takes_a_formula_whole`; `money_shows` for `$5-$10` and `$HOME/$USER`, key by key;
  `typed_signs_make_a_formula`: `$x$` typed is a unit after the last key; `tab_does_what_it_does_beside_text`;
  `many_formulas_are_quick` (200, in the measures).

Two tests of today change: `only_read_mode_has_formulas` in `render` goes, and
`typing_beside_formulas_in_edit_mode_changes_one_byte` clicks beside a picture and has a worker. The tests set
`Runtime::poll`, as the app does. The frames after a key are looked at one by one, or a flash is missed.

Known issue: the caret before a formula in right-to-left text.

**Commit:** `feat(ui): show the formulas of a paragraph in edit mode`

## Task 8: a formula alone in its paragraph

**Files:** `crates/ui/src/page/draw.rs`, `page/pictures.rs`, tests.

- The one unit of the paragraph, with `Dollars`: the field is centred. If the picture is wider than the page, the field
  is as wide as the picture and 4 points, in a `scroll_x` box, at the left. What is composed there does not wrap.
- With anything else in the paragraph it is that of task 7. The switch happens with the key that puts text there.

**Tests:** `a_lone_formula_is_centred` and `a_wide_one_scrolls_to_the_caret`: at the end of the paragraph the caret is
in view, for the source in one line and in three, plain and in a quote. The place on the page is that of Read mode, to a
point. `text_beside_it_ends_that`: `a` typed behind `$$x$$` gives `$$x$$a`, which is still a formula, so the signs stay.
It is at the left then, with a line of its own.

**Commit:** `feat(ui): centre a lone formula in edit mode and scroll a wide one`

## Task 9: the caret on a `math` block

**Files:** `crates/ui/src/page.rs`, all files of `page/` that match on `Where`; new `page/on_block.rs` and tests;
`view.rs`, `view/formulas.rs`; `math_row` in `crates/render/src/math.rs`; the catalogs.

```rust
pub(crate) enum Where { /* … */ /** On a block that is drawn, with a frame. There is no text caret. */ On(usize) }
```

- The block is drawn with `alone_el` of Read mode, from the row that `math_row` makes of its piece. Until the drawing is
  there, its room is empty: the source shows only for what cannot be drawn. The frame is in the accent color, at least
  3:1 against the page.
- An empty block is an empty code block, and one that cannot be drawn is its code with the dotted line, as in Read mode.
- Keys, as on a diagram: the arrows go on to the block above or below, Enter opens (task 11), Backspace and Delete
  delete the block, typed text begins a paragraph below. Backspace at the start of the text below, and Delete at the end
  of the text above, go onto the block and delete nothing. Undo and a change of mode put a caret from inside the block
  on it. A held Backspace or Delete stops on it, and only a new press deletes it.
- While the caret is in the field of the language, the block shows as code, or `mathematica` could not be typed.
- Quote and the lists go around the block, and Insert table goes below it. The other commands for text and blocks are
  greyed. Among other blocks that are selected, Paragraph leaves it as it is, and Code goes around it as around a table.
  Copy and Cut take it with its fences.
- In an item whose first text was just deleted, the text typed next goes above the block that is left in it.
- Text of an input method begins a paragraph below. A selection takes the block as a whole, and a drag within it is a
  click.
- A screen reader gets "Formula" and the TeX as the description. That Enter edits it comes with task 11.
- **Every `_`, `matches!` and `let … else` over `Where` is looked at,** here and in tasks 11 and 12: many take a new
  place for one with text. They are in `page.rs`, `cells.rs`, `commands.rs`, `commands/table.rs`, `held.rs`, `input.rs`,
  `keys.rs`, `mouse.rs`, `row.rs`, `selected.rs` and `vertical.rs`. `has_field` is no for a `math` block.

**Tests:** `each_key_on_the_frame`: with `a\n\n```math\nx\n```\n\nb\n`, Down from `a` goes on the block, Down again to
`b`. Backspace on it leaves what the same place leaves for a table, and Undo gives the first bytes with the caret on it.
`c` typed gives `a\n\n```math\nx\n```\n\nc\n\nb\n`. Backspace at the start of `b` changes nothing. `no_fence_shows`, at
each place of the caret, after Undo, a reload and a change of mode. The same in a quote and an item.
`a_held_key_deletes_a_block_only_with_a_new_press`. The random tests of the page have formulas in place of code too.

**Commit:** `feat(ui): draw a math block in edit mode and stop on it`

## Task 10: the panel

**Files:** new `crates/ui/src/page/float.rs` and tests; `page.rs`, `page/draw.rs`, `page/on_block.rs`,
`view.rs`.

```rust
/// Where the panel goes, in the page area: below what is edited, or above. `caret` is where the caret is from top to
/// bottom.
pub(super) fn place(area: [f32; 4], row: [f32; 4], size: [f32; 2], caret: f32) -> [f32; 2];
/// The panel over the page, if it is open. `view.rs` puts it over the layer for the mouse.
pub(crate) fn layer(s: &State, t: &Theme) -> Option<El>;
/// `row` of the page, which the panel belongs to.
pub(super) fn owner(row: El) -> El;
```

- What is edited sets `Page::float.inner`, a function that draws the content with the page's own field. Nothing but the
  tests does so before task 11. Without it there is no panel.
- `place` gets the top of the row for the caret until the drawing has a caret of its own (task 25).
- 8 points from the edges and from the formula. It follows a scroll, and the wheel over it and beside it scrolls the
  page.
- The place comes from the row in the last frame. In the first frame it is drawn unseen, and it has the focus already.
- The layer for the mouse of the page does not reach through the panel.
- A row far out of view is not built. Which rows are in view says on which side the formula is then, and the panel is at
  that edge, where the text of the page begins. The offset of the scroll does not say it, as a zoom and a change above
  the view move it too.
- A row that comes into view says where it is a frame later. Until then the panel stays where it was, or unseen.
- It is never wider or higher than the page area without the gaps.

**Tests** (`place`, area `[0, 0, 1100, 700]`, panel 400 × 120):

| Formula | Place |
|---|---|
| `[200, 100, 60, 30]` | 200, 138 |
| `[200, 600, 60, 30]` | 200, 472 |
| `[900, 100, 60, 30]` | 692, 138 |
| `[200, 100, 60, 150]`, area 300 high, caret at 240 | 200, 8 |
| The same, caret at 110 | 200, 172 |

`the_panel_stays_whole` at 1100 × 760, 480 × 640 and 360 × 420, scrolled to both ends. `opening_moves_no_row`.

**Commit:** `feat(ui): add a panel for what is edited on the page`

## Task 11: open a formula as TeX

**Done** on 2026-12-30, with task 12 in one commit. Left for tasks 24 and 25, which change it anyway: "Edit as TeX" in the
right-click menu, the keys that go into a formula, and the paragraph as a text with a box in the line. The paragraph stays
the field it was, with the picture marked in it.

**Files:** new `crates/ui/src/page/formula.rs`, `page/formula/{keys,line,typing}.rs`, tests; `page.rs`, `page/draw.rs`,
`page/input.rs`, `page/mouse.rs`, `page/menu.rs`, `page/commands.rs`, `page/held.rs`; the catalogs.

There is no `Where` for an open formula. The page has its caret inside the formula, in the paragraph or cell, or on the
`math` block, and `Page::open` has what the panel shows. Each move of that caret and each edit closes the formula. Only what
is typed in the panel puts it back. So no other code has to know of a new place.

```rust
/// Which formula of the page.
struct FormulaPlace { piece: usize, cell: Option<CellPlace>, index: usize }

/// The formula that is open.
struct Open {
    id: BlockId,
    place: FormulaPlace,
    /// The signs it had when it was opened. They come back as soon as they work again.
    first: Option<Signs>,
    /// The TeX that the document has. The field is ahead of it while something waits.
    written: String,
    edit: TextEdit,
    /// The text and the selection of the field when it was looked at last.
    seen: String,
    selected: (usize, usize),
    note: Option<Message>,
    /// Set once all of its TeX is deleted: the line breaks to write around what is typed next.
    gone: Option<[&'static str; 2]>,
}
```

- **Opens:** a click, Enter with exactly one formula selected, Enter on the frame. The second click of a double click does
  nothing.
- **While it is open** the picture in the paragraph has the background of selected text. The field is in the panel, in the
  font of code, one to eight lines. For a formula in a table, the panel is below the table.
- **Keys in the line:** Left at its start and Right at its end close it on that side. Up on the first line and Down on
  the last go to the line of the page above or below. Home, End, Ctrl+A and drags stay in it. Page Up and Page Down do
  nothing. Escape
  closes with the caret behind. Enter closes in `$` and backticks, and in a heading or cell. Else it writes a line
  break. Tab does nothing (in a `math` block it is to
  indent). Backspace at the start and Delete at the end do nothing.
- A click beside formula and panel closes it, and the caret goes there. One on the toolbar leaves it open. The commands
  for blocks, text, links and tables are greyed.
- **The language of closed code becomes `math`:** the block is drawn as a formula when the caret leaves the field of the
  language (task 9), and it opens if the caret goes into the block.
- An open formula of a paragraph that gets longer than 16 KiB closes. After a change on disk it stays open if the caret
  is still in one.

**Tests:** `a_click_opens_and_escape_closes` (no byte changes, caret behind it), for `$x$`, `$$`, backticks, a cell, a
heading, a link, a `math` block. `each_key_of_the_line`, one row for each sentence above.
`the_first_line_does_not_show`: `$$\nx\n$$` has the line `x`, CRLF and quotes too. `nothing_moves_when_it_opens`: the
heights and the other lines are the same as before, with links, images and right-to-left text in the paragraph.
`the_language_becomes_math`: closed and open code, `math` and `mathematica`, key by key. `with_the_keys_alone` each
formula of a page is reached, selected, opened, left. `one_that_fails_opens`, and all do without the feature `math`. The
field is named "Formula".

**Commit:** `feat(ui): open a formula in a line with its TeX`

## Task 12: type in the TeX line

**Done** on 2026-12-30, with task 11. The random keys of task 14 are done for an open formula.
Two things are simpler than in the spec, and lose nothing: Undo takes back only what waits, also right after typing, and
the typing before it with the next press. And an Undo or Redo that leads to the emptied formula closes its line.

**Files:** `crates/ui/src/page/formula.rs`; new `page/formula/typing.rs`, tests; `page/input.rs`, `page/held.rs`,
`undo.rs`, `page.rs`, the catalogs.

- `take_edit` gives the whole text of the field to `FormulaSpot::write`. `Edited` goes into the document as a step by
  the cause that Rune names. If only what waits changed, there is no step.
- `Refused`: the field gets its last text back, and the note "These signs cannot be written in this place." shows in the
  panel and is announced, until the next key.
- `Emptied`: the formula goes, and the document has nothing of it. The line stays open (`Open::gone`), and typing makes the
  formula again at the caret of the page, with `write_new` and the signs it had. Backspace in the empty line closes it, but
  not when held down. An empty `math` block keeps its fences. Undo brings the formula back.
- **Undo** gives the TeX of the document to the field, and the caret of the step. If something waits and nothing was
  written since the last step, it takes back only that. An undo of another place closes the formula. A closed one stays
  closed: the caret is behind the changed formula, or on the block.
- **Paste:** the signs around one whole formula go: `$`, `$$`, backticks, `\(…\)`, `\[…\]`, the fences of a `math`
  block. Where Enter closes the line, line breaks become spaces and comments go.
- While something waits, saving writes the document, and the title shows no change.

**Tests:** key by key, with the document after each:

| Document, formula open at its end | Keys | Document |
|---|---|---|
| `$x$` | space, `+` | `$x$`, `$x +$` |
| `$x$` | `\`, `,` | `$x$`, `$x\,$` |
| `$x$` | `\`, `$` | `$x$`, `$x\$$` |
| `$$\na\n$$` | Enter, `b` | as before, `$$\na\nb\n$$` |
| `$$\na\n$$` | Enter, `+`, space | as before, `$$\na\n+\n$$`, the same with a space behind the `+` |
| The same, then `b` | | `$$\na + b\n$$` |
| `` a ` b $x$ `` | `` ` `` | As before, with the note |
| `$x$` | Backspace, `y` | nothing, `$y$` |

(A `+` with nothing but a space behind it begins no item in a paragraph, so nothing is joined yet.)

`an_emptied_formula_can_be_typed_again`: `$x$`, Backspace, `y`, then two times Undo gives `$x$`, and Redo the same way
back. After Escape nothing opens. `undo_while_something_waits`; `undo_goes_through_a_change_of_signs`;
`a_paste_leaves_the_signs`, one row for each form; `closing_drops_what_waits`, also with a reload and a change of mode;
`composed_text_is_written_when_it_is_done`.

**Commit:** `feat(ui): change a formula in its TeX line`

## Task 13: the drawing of an open formula

**Files:** `crates/ui/src/worker.rs`, `math/cache.rs`; new `math/open.rs` and tests; `page/formula.rs`, `changes.rs`.

```rust
pub(crate) struct Settings { /* … */ /** How many slow threads can be left behind. */ pub(crate) left_behind: usize }

/// The drawings of the open formula: the last good one and the newest text. Texts typed on the way are not kept.
pub(crate) struct OpenDrawing { /* … */ }
impl OpenDrawing {
    /// Asks for `tex`, unless it was asked for last in this look. Only the last text waits.
    pub(crate) fn ask(&self, tex: &str, is_display: bool, look: Look);
    /// The last good drawing, and whether the newest text cannot be drawn.
    pub(crate) fn shown(&self) -> (Option<&Drawn>, bool);
    pub(crate) fn take_arrived(&mut self) -> bool;
}
```

- The other formulas keep their worker with three. The one here has one, and is made with the first formula that opens.
- The row asks when it is built, as in task 7: it knows the look, also after a zoom.
- It begins with the drawing that the page has, so something shows while a slow thread is left behind.
- When the TeX cannot be drawn, the last good drawing stays at half strength, with "This formula cannot be drawn."
- When it closes, the drawing goes to the cache of the page, so the row does not flash.

**Tests:** `the_picture_follows_the_keys`; `a_slow_text_stops_no_other_formula` (with a slow test engine: the window
goes on, and other formulas are drawn); `texts_on_the_way_are_not_kept`: after 1,000 keys that cannot be drawn, `failed`
and the bytes of the cache are those after 100; `the_old_drawing_stays_at_half_strength`; `closing_does_not_flash`.

**Commit:** `feat(ui): draw an open formula with each key`

## Task 14: random keys on the page, and the other specs

**Files:** new `crates/ui/src/page/formula/random_tests.rs`; `crates/ui/src/measure.rs`; docs.

- **Random keys** over documents with formulas in every kind of block: arrows, letters, `$`, `` ` ``, `\`, Enter,
  Backspace, Delete, Escape, paste, undo, clicks. After each: no panic, the page is that of `split`, no sign of a
  formula shows, and the bytes outside the edited block are the same. Undoing all steps gives the first bytes.
- **Measures:** a key in a field with 200 formulas, in an open TeX line of 16 KiB with and without 1,000 lines, and the
  first frame of 1,000 formulas in Edit mode. The UI thread takes at most 1 ms and 2 ms for the two long ones.
- `2026-12-24-math.md`, `architecture.md`, `README.md` and the roadmap no longer say that only Read mode shows formulas.
  `2026-12-22-live-preview-editing.md` says that the signs of a formula can change, and that a formula is one unit.

**Commit:** `test(ui): press random keys in documents with formulas`, then the docs of the stage.

# Stage 2: insert

## Task 15: insert a formula

**Not in the first version.** There is no command to insert a formula yet: one types it between dollar signs.

**Files:** `crates/ui/src/commands.rs`, `commands/toolbar.rs`, `page/commands.rs`; new `page/commands/formula.rs`,
tests; `crates/core/src/history.rs`; `crates/ui/src/undo/buttons.rs`; the catalogs.

```rust
// core
pub enum StepKind {
    /* … */
    InsertFormula,
    InsertReaction,
    /// A part of a formula was put in with a button, a sign or a name.
    FormulaPart,
}
// ui
pub(crate) enum Command { /* … */ InsertFormula, InsertReaction }
pub(super) struct NewFormula {
    /* … */
    /// Before the first sign, in an empty row.
    row: Option<NewRow>,
    /// Whether no formula was there before.
    is_inserted: bool,
}
```

- In an empty row `$$`, else `$` at the caret. Nothing is written before the first sign. That one goes in with the row,
  in one replacement (`write_new`), checked on a copy of the page as `new_table` does. A first sign that waits, such as
  a `\`, stays in the box until the next one.
- Beside another formula both get backticks, as in task 6.
- With text of one paragraph selected, its shown characters become the TeX, if `choose` finds signs. Greyed with an
  image or a formula in it, over several blocks, in code, HTML, front matter, an address, a formula, and on a frame.
- Escape, a click elsewhere, Backspace in the empty box and the first Undo close it, and no byte has changed. That Undo
  is `close_row`, for a box with `is_inserted` only. In one that `Emptied` left, Undo brings the formula back.
- `WIDE` grows from 650 to 700. `glyph`, `chord`, `all` and `state_in_row` get the two commands: `glyph` has a `_` arm.

**Tests:** `the_first_sign_writes_it`: `x` in the empty row after `a\n\n` gives `a\n\n$$x$$`, with the blank lines that
a table gets there. At 2 in `a b`, `x` gives `` a $`x`$b ``. `y` behind `$x$` gives `` $`x`$$`y`$ ``. In `- `, `# ` and
an empty cell it is `$x$`. `a_selection_becomes_a_formula`: `a x^2 b`, 2..5, gives `a $x^2$ b`; `a\_b` gives `$a_b$`.
`greyed_where_it_cannot_be`. `no_byte_before_the_first_sign`, also after a save. Undo after the first sign gives the
first bytes.

**Commit:** `feat(ui): insert a formula`

## Task 16: the buttons for parts

**Not in the first version.** There are no buttons for parts yet: fractions and powers are typed with `/`, `^` and `_`.

**Files:** new `crates/ui/src/page/formula/bar.rs`, tests; `style.rs` (icons), the catalogs.

```rust
/// What a button puts in: its TeX, with `¦` for each box.
pub(super) struct Template { name: Message, tex: &'static str }
```

- The groups and the TeX are those of the spec. In the TeX line the caret goes to the first `¦`, and selected text into
  it. A letter after a command gets a space between them.
- A click leaves the keyboard in the field. F6 puts the focus into the bar, the arrows go along it, Escape goes back.
  Each button has a name. Where the panel is narrow, the groups are menus.

**Tests:** `each_button_writes_its_tex`, all of them, and the engine draws each with `a` in its boxes. `a+b` selected,
then Fraction: `$\frac{a+b}{}$` with the caret in the second box. `\alpha` before `x`: `\alpha x`.
`the_bar_with_the_keys_alone`. Each is one step of the history.

**Commit:** `feat(ui): add buttons for the parts of a formula`

## Task 17: chemistry

**Not in the first version.** A chemistry formula opens its TeX line.

**Files:** new `crates/ui/src/page/formula/reaction.rs`, tests; `crates/markdown/src/edit/formula.rs`; the catalogs.

```rust
/// What is between the braces of `tex`, if all of it is one `\ce{…}` or `\pu{…}`.
pub fn reaction(tex: &str) -> Option<ByteRange>;
pub(super) enum Line { Tex, Reaction }
```

- The line has only what is between the braces, and an edit writes only there. Insert chemistry writes `\ce{` and `}`
  with the first sign. When the line is empty, all goes, as an empty formula.
- The last brace: `{`, `}` and `\` are counted. The TeX is always `\ce{`, the line and `}`. If `reaction` no longer
  finds one in it (a brace too many, a `%`, a `\` at the end), it is written as typed, the old picture stays with the
  note, and the line keeps its text. Opened again, it has the TeX line.
- Buttons: `->`, `<=>`, `->[¦]`, `^`, ` ^`, ` v`, `(aq)`. A `math` block with one `\ce{}` has this line too.
- Within a larger formula, a `\ce{}` is in the TeX line until task 25.

**Tests:** typed in an empty row, `2H2 + O2 -> 2H2O` gives `$$\ce{2H2 + O2 -> 2H2O}$$`, and at the end of `a ` it gives
`a $\ce{2H2 + O2 -> 2H2O}$`, key by key: after `2H2` and a space the document has `\ce{2H2 }`, since that space is
within the braces. `\ce{H2} + x` has the TeX line. `no_ce_shows`. `a_brace_too_many`: `a}` gives `$\ce{a}}$`, and the
line has `a}`. `a{` and `a\` keep the line too. `\pu{1.5 m}` has the line `1.5 m`.

**Commit:** `feat(ui): insert and change a chemical reaction`

## Task 18: random keys with the new commands

**Not in the first version.**

The random test of task 14 gets the commands, the buttons and the line of the reaction. The first bytes come back after
all undos, also when a box was open. Then the end of the stage.

**Commit:** `test(ui): insert formulas at random places`

# Stage 3: the caret in the drawing

## Task 19: try the field over the drawing in the app

Throwaway code, on a branch of its own that is not merged: the lines of the trial for the quadratic formula, over its
picture, in the real window on Windows. Japanese input with its window, a dead key, Narrator (name, value, caret, by
letter), the magnifier at 100 % and 150 %, a click, both themes.

**Go on** if the input method opens at the caret and composes there, and Narrator says name, value and caret. **If
not,** Rune's `ime_cursor` is the second way, but then a screen reader gets no text: ask the owner before going on. What
came out goes into the spec.

**Done for the input method** on 2026-12-25, in the real window: Japanese was composed and written in the power of the
root, at the caret. Windows' own interface for screen readers gives a text field with the name "Formula" and the TeX.

**Done for Narrator** on 2026-12-26, by hand: it finds the field and reads its text, the TeX ("backslash frac"). Left and
Right read the character of the TeX at the caret at each step. So task 25 can be built as planned. Whether it says the
name "Formula" was not noted, but the test of the trial checks that. Reading a formula in words is put off.

**Left to try by hand** before task 25: a dead key and the magnifier.

**Commit:** `docs(specs): say how a drawn formula takes an input method`

## Task 20: read TeX into parts

**Files:** new `crates/markdown/src/tex.rs`, `tex/commands.rs`, `tex/tests.rs`; `lib.rs`.

```rust
/// TeX as parts. Each byte belongs to one.
pub struct Tex { parts: Vec<Part>, boxes: Vec<TexBox> }
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)] pub struct PartId(u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)] pub struct BoxId(u32);
pub struct Part { pub range: ByteRange, pub kind: PartKind, pub within: BoxId, pub boxes: Vec<BoxId> }
pub enum PartKind {
    /// A letter, digit or sign, or a command for one, with its `\limits`, and `\big` with its bracket.
    Sign,
    /// Blanks and comments, or a command such as `\,`.
    Space,
    /// A command for all that follows, such as `\displaystyle`.
    Switch,
    /// `^`, `_` and `'`, after what they stand at.
    Scripts,
    /// A command with boxes, a group, `\left…\right`.
    Built,
    /// One piece for the caret, such as `\ce{…}`, `\color{red}{x}` or, until stage 5, an environment.
    Whole,
}
pub struct TexBox {
    /// Without its braces.
    pub range: ByteRange,
    pub name: BoxName,
    pub is_text: bool,
    pub parts: Vec<PartId>,
}
pub enum BoxName {
    All, Numerator, Denominator, Power, Index, Root, RootIndex, Above, Below, Brackets, Text, Letters, Group,
}

/// Where the caret can be. A byte alone does not say it: byte 3 of `x^2` is in the power, and behind it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)] pub struct Place { pub at: u32, pub within: BoxId }

impl Tex {
    /// `None` for TeX that the reader does not understand.
    pub fn read(tex: &str) -> Option<Self>;
    /// In the order of their ids. `PartId` and `BoxId` give their number with `index()`. The first box is all of it.
    pub fn parts(&self) -> &[Part];
    pub fn boxes(&self) -> &[TexBox];
    pub fn places(&self) -> impl Iterator<Item = Place>;
    pub fn next(&self, place: Place) -> Option<Place>;
    pub fn previous(&self, place: Place) -> Option<Place>;
    /// The start of the next box, or the end of the one before.
    pub fn next_box(&self, place: Place, forward: bool) -> Option<Place>;
}
/// The commands that the reader knows, each with its number of boxes, for the test against the engine.
pub fn commands() -> impl Iterator<Item = (&'static str, usize)>;
```

- Depth 32 at most. Not read: `\def` and its like, `\tag`, `\hline`, `\verb`, `\phantom`, `\over`, `\htmlStyle`, a `&`
  or `\\` outside an environment, a brace without its other one, unknown commands.
- A box without braces is one sign or command: `\frac12`, `x^2`, `\sqrt x`, `x^\frac{a}{b}`, `\frac\alpha2`.
- Blanks and comments make no place of their own. The place is before them.

**Tests:** `parts_and_boxes`, for `x^2` (Sign 0..1, Scripts 1..3 with the box 2..3), `\frac12`, `\sqrt[3]{x}`,
`\left(a\middle|b\right)`, `f'^2`, `a % c\n b`, `\text{a b}`, `\sum\limits_{i}`. `the_places_of_x_squared`: (0, All),
(1, All), (2, Power), (3, Power), (3, All). `every_byte_belongs_to_a_part`, for the corpus and random texts, without a
panic. `each_place_is_reached`: from each, `next` ends at the end and `previous` at the start, and `next_box` meets each
box. 49 formulas of the corpus are read. 16 KiB in under 1 ms (a bench).

**Commit:** `feat(markdown): read TeX into parts`

## Task 21: type and delete in the parts

**Files:** new `crates/markdown/src/tex/edit.rs`, `tex/edit/tests.rs`, `tests/tex.rs`.

```rust
/// An edit of the TeX, and where the caret is then, in the TeX as it is read again.
pub struct TexEdited { pub made: Replacement, pub place: Place }
pub enum Deletion { Edited(TexEdited), /** A built part is selected first. */ Select(PartId), Nothing }
pub fn type_sign(tex: &str, read: &Tex, place: Place, sign: char) -> Option<TexEdited>;
pub fn delete(tex: &str, read: &Tex, place: Place, forward: bool) -> Deletion;
pub fn delete_part(tex: &str, read: &Tex, part: PartId) -> Option<TexEdited>;
```

- After each edit the text is read again. All parts beside the edited box have to be the same bytes, else the braces
  that make it so are tried, else the edit is not made.
- `% # & $ { }` are written with a `\`, `~` as `\sim`. The caller refuses letters.
- In `\text` a space is a space, and `/` and `'` are signs. The engine takes no `\sim`, `_` or `^` there. So `_` is
  `\_`, and `~` and `^` are `\textasciitilde` and `\textasciicircum`. The reader knows these.

**Tests:** `the_table_of_the_spec`, where `¦` is the caret:

| Before | Edit | After |
|---|---|---|
| `x^2¦`, in the power | `3` | `x^{23¦}` |
| `x^2¦`, behind it | `3` | `x^23¦` |
| `x^{23¦}` | Backspace | `x^{2¦}` |
| `x^2¦`, in the power | Backspace | `x^{¦}` |
| `x^{¦}` | Backspace | `x¦` |
| `\alpha¦` | `x` | `\alpha x¦` |
| `\frac12¦`, in the denominator | `3` | `\frac1{23¦}` |
| `\frac{a}{¦}` | Backspace | `a¦` |
| `x^\frac{a+b}{¦}` | Backspace | `x^{a+b¦}` |
| `\alpha\frac{b}{¦}` | Backspace | `\alpha b¦` |
| `\sqrt x¦`, in the root | `y` | `\sqrt {xy¦}` |
| `a  +  b¦` | `c` | `a  +  bc¦` |
| `a¦` | `%` | `a\%¦` |
| `\frac{a}{b}¦` | Backspace | Selects the fraction, then nothing is left |
| `\text{a¦}` | `_`, `^`, `~` | `\text{a\_¦}`, `\text{a\textasciicircum¦}`, `\text{a\textasciitilde¦}` |

Random tests: `only_the_box_changes` (all bytes outside it are the same, but for added braces and one space; a part that
is taken away leaves what is in its other boxes), `the_edit_can_be_taken_back`, `the_caret_is_at_a_place`, and no panic,
for the corpus, random parts and random texts.

**Commit:** `feat(markdown): type and delete in the parts of a formula`

## Task 22: fractions, powers and templates

**Files:** new `crates/markdown/src/tex/edit/build.rs`, since it is made of what `edit` has, `build/operand.rs`,
`tex/commands/signs.rs`, tests.

```rust
/// `None` where the edit cannot be read again, as in task 21.
pub fn fraction(tex: &str, read: &Tex, place: Place) -> Option<TexEdited>;
pub enum Script { Power, Index }
pub fn script(tex: &str, read: &Tex, place: Place, script: Script) -> Option<TexEdited>;
/// `template` has `¦` for each box. What is in `selected` goes into the first.
pub fn insert(tex: &str, read: &Tex, place: Place, selected: Option<ByteRange>, template: &str) -> Option<TexEdited>;
```

- **What goes into the numerator** is only what is surely an operand. A comma, a wide space such as `\quad` and a switch
  end it, as an operator does, and so do `\sum`, `\int`, `\lim` and all that has `\limits`. `\sin` and its like go in.
  `|a+b|` counts as closed brackets, and so does `|a⟩`. Signs such as `＋`, `，` and `（`, of East Asian keyboards, count
  as `+`, `,` and `(`. Which line goes with which is told only by what is before it, so in rare cases, such as
  `\ln|\ln|x||`, the numerator is empty or too long. A selection says it then.
- **A sign that only looks otherwise is what it was:** `\hat{=}`, `\dot{\cup}`, `\mathrm{=}`, `\cancel{=}` and
  `\textcolor{red}{=}` end the numerator too, and `\textcolor{red}{(}` is a bracket. Of the signs that the engine does not
  know, letters, digits, money, units and pictures go in, and no others: a `・` or a `➕` ends it.
- **All that belongs to it comes along:** the scripts behind the caret or the selection, and a `\not` before it. What is
  put in goes behind the scripts of what is before the caret.
- **What cannot come along stops the edit:** a power behind `\mod{…}`, which is of the last sign in that box, and a color
  or a style in the selection that is for more than the selection. So does a selection that would be a second power. The
  key then does nothing.
- With a selection the caret is in the first empty box, or else behind the content. The cells of a grid are no boxes, so
  there the caret is behind it, and tasks 16 and 27 find the first cell themselves.

**Tests:** `/` after `x=-b` gives `x=-\frac{b}{¦}`; after `(a+b)` `\frac{(a+b)}{¦}`; after `2\pi r` `\frac{2\pi r}{¦}`;
after `a+` `a+\frac{¦}{}`; after `x^2` `\frac{x^2}{¦}`. `^` after `x` gives `x^{¦}`, after `x^2` goes into the power and
changes nothing, after `x_1` gives `x_1^{¦}`, at the start `^{¦}`. In `\text` all are signs, as in task 21. Each
template of task 16 in `a¦b` and at `\alpha¦`. The random tests of task 21 with these. In `nagira-ui`, the engine
reads the same as before but for what is built: the corpus and random formulas.

**Commit:** `feat(markdown): build fractions and powers in a formula`

## Task 23: the drawing with marks

**Files:** new `crates/ui/src/math/engine/marks.rs`, `marks/copies.rs`, `marks/same.rs`, tests; `math/engine.rs`,
`engine/svg.rs`, `engine/weight.rs`, `math/no_engine.rs`, `math.rs`.

```rust
// math.rs, so that a build without `math` has it too
/// Where the parts and boxes of a drawn formula are, in em from its left and its baseline, y down.
pub(crate) struct Places { parts: Vec<Option<Rect>>, boxes: Vec<Rect> }
pub(crate) struct Rect { left: f32, top: f32, right: f32, bottom: f32 }
// math/engine/marks.rs
/// Draws `tex` with squares in its empty boxes. No places if the drawing with marks differs or fails.
pub(super) fn draw_open(tex: &str, read: Option<&Tex>, is_display: bool, look: Look)
    -> Result<(Bitmap, Option<Places>), String>;
/// Two copies of the TeX: the one that is drawn, and the one with a mark around each part. With it comes which parts
/// share a mark.
fn copies(tex: &str, read: &Tex) -> Copies;
/// Whether both have the same shapes at the same places, to a millionth of an em, whatever their colors.
fn are_same(drawn: &DisplayList, marked: &DisplayList) -> bool;
```

- A mark is `\htmlStyle{color:#00002a}{…}`, with the number of the part from 1 on. It goes **around the scripts** that
  follow the part too. The color of the part itself is then that of the base and of its `'`, and the boxes have theirs.
- None inside `\mathbf`, `\textbf` and their like, behind a `\bf`, for single signs in `\operatorname`, and for the
  first sign in the base of `\overset`, in `\pmb`, `\slashed` and `\cancel`: the letters there are matched in order. If
  their number does not fit, no part of the formula has a place, since a caret would stand at the wrong letter.
- A name such as `\max`, a bracket such as `\big|` and a letter with an accent, such as `é`, are not one letter each, and
  the same in any font. So they get a mark there too, without their scripts, as does `\hat{x}` in `\mathbf{\hat{x}_i}`.
  Else a formula could have as many letters as signs by chance, and a letter the place of another one.
- A font inside another one, such as the `\mathcal` of `\bm{\mathcal{F}_t}`, gets no mark: the place of the index
  depends on the letter before it, which a mark hides.
- What is behind a `\rm` and its like has the mark of its box around it, and so has all that is in a box with a `\colon`.
  Else the letters of `T_{\rm eff}` would share the mark of the `T`.
- `\dots`, `\cdots`, `\dotso`, `\dotsc` get what the engine makes of them before the next sign, `\limits` stays with its
  sign, `\colon` has no mark, own colors get the number of the part. All as in the spec. Nor has a `\color{red}` without
  braces behind it, which is like a switch.
- An empty box of a text gets a `\rule` without a size in the copy with marks, so that its place is known too. A box
  that has only space, as in `\frac{\,}{x}` or `\frac{{\,}}{x}`, gets one at each end. Each box is at least as high as a
  caret for its letters.
- **Without places, and so opened as TeX:** a hat over a hat, an operator at the end of a `\mod{…}`, a `\pmod` right
  behind a `+`. The engine looks through these to the sign next to them, which a mark hides. So are a word with
  limits, a `\bmod` or a `\slashed` in another font, such as `{\bf \max_x f}`.
- The rectangle of a letter is its advance, its height and its depth, from the metrics of the font or the borrowed
  letter.
- The limit of 16 KiB is for `tex`, not for the copies.

**Tests:** `the_marked_drawing_is_the_same` for the 49, the five of the spec, the letters of the system's fonts and the
empty boxes, in both styles. `at_least_47_have_places`. `x²`, `\htmlStyle` and 16 levels have none.
`the_reader_knows_the_engine`: each entry of `tex::commands()` has the number of boxes of `ratex_parser`'s `FUNCTIONS`,
or is a sign there, and the drawing with marks is the same. `each_box_has_its_place`.

**Commit:** `feat(ui): find the parts of a formula in its drawing`

## Task 24: carets, lines and clicks

**Files:** new `crates/ui/src/page/formula/places.rs`, tests.

```rust
pub(super) struct Caret { x: f32, top: f32, height: f32 }
pub(super) fn caret(read: &Tex, places: &Places, place: Place) -> Caret;
/// The lines for Rune's field. They cover all of `shown`, the TeX with `composed` at the caret.
pub(super) fn lines(read: &Tex, places: &Places, place: Place, tex: &str, composed: Range<usize>, em: f32)
    -> Vec<TextGeometryLine>;
/// The place for a click at `at`.
pub(super) fn hit(read: &Tex, places: &Places, at: [f32; 2]) -> Place;
/// The nearest place in the box above or below.
pub(super) fn beside(read: &Tex, places: &Places, place: Place, up: bool, x: f32) -> Option<Place>;
```

- **Caret:** as tall as its box. Behind a part it is at the right edge of its rectangle, and behind scripts at the edge
  that is farther right, of them or their base. A part without a rectangle takes the left edge of the next one. In an
  empty box it is in the middle of the square.
- **Lines:** cut at every place and around every sign, inside the braces, wherever the caret is. The line that begins at
  the byte of the caret has the height of `place`. If the caret is at the end of the text, a line without bytes stands
  there. Composed text is a line of its own.
- **Click:** the smallest box at the point, or the nearest one. Boxes of the same size: the inner one. If a sign of this
  box is there, the side of it that is nearer. Else the nearest place of the box from left to right.

**Tests:** with `Places` made by hand, not by the engine: `the_two_carets_of_x_squared`, `between_two_boxes` (after the
last letter of a numerator the caret is up there), `lines_cover_all_bytes` for each place, with and without composed
text. With the engine: `a_click_in_each_sign`, `a_click_in_each_empty_box`, and in a runtime `rune_agrees`: for each
place of ten formulas `input_caret` and `ime_area` are those of `caret`, to half a point.

**Commit:** `feat(ui): place the caret in a drawn formula`

## Task 25: open the drawing

**Files:** `crates/ui/src/page/formula.rs`, `page/formula/keys.rs`, `math/open.rs`; new `page/formula/drawing.rs`,
tests; the catalogs.

```rust
pub(super) enum Line { Tex, Reaction, Drawing(Drawing) }
pub(super) struct Drawing {
    read: Tex,
    place: Place,
    places: Option<Places>,
    /// A click before the places are there.
    clicked: Option<[f32; 2]>,
}
```

- The three checks of the spec decide between `Drawing` and `Tex`, on opening and after each edit. After a failed one
  the TeX line opens with the caret at the same byte.
- `OpenDrawing` draws with `draw_open` now, and gives the places with the picture.
- **The squares are for an open formula only.** When it closes with an empty box, its row shows the picture with squares
  until its own is there, for which it asks at once. The picture with squares never counts as the one of that TeX.
- The field lies over the picture: clear text, clear selection, Rune's caret, `text_geometry` from `lines`.
- Until the places come, the caret is at the end, or at the start if it came from there. Then a click takes effect,
  unless something was typed. If they do not come, the TeX line opens: the drawing failed or took too long, or the one
  slow thread is still there and nothing can be drawn, which `OpenDrawing` says.
- **Keys:** Left, Right, Up, Down, Tab, Shift+Tab, Home, End, Escape, Enter as in the spec. Right from the text goes in,
  and Up and Down go in only on a line of its own. `\`, Shift with the arrows, drags and a paste do nothing yet.
- The name of the box is announced when the caret goes into another one.
- A `\ce` within a larger formula is one piece. A click on it opens the line of task 17, for its braces, and so does
  Enter when it is selected. When the line closes, the caret is behind the piece in the drawing.
- Within `\text` the buttons are greyed.

**Tests:** `the_arrows_go_through`: `a $x^2$ b` from 2, Right: 3 All, 4 All, 5 Power, 6 Power, 6 All, then behind the
formula at 7. Left the same way back. Up from the denominator of `\frac{a}{b}` to its numerator. `tab_goes_to_each_box`.
`home_goes_to_the_box_first`. `a_click_waits_for_the_places`. `a_formula_that_fails_the_check_opens_as_tex`: `x \tag{1}`
and `x²`. `the_box_is_announced`. `no_square_stays`: `\frac{a}{}`, closed and drawn again.
`nothing_changes_by_going_through` for all of the corpus.

**Commit:** `feat(ui): put the caret into a drawn formula`

## Task 26: type in the drawing

**Files:** new `crates/ui/src/page/formula/draw_keys.rs`, tests; `page/formula/drawing.rs`, `page/held.rs`,
`math/engine.rs`, `math/engine/borrowed.rs`, `math/no_engine.rs`, the catalogs; `docs/round-trip-fidelity.md` and the
head of `crates/markdown/src/edit.rs`.

- Text and parts change at the key, on the UI thread. `OpenDrawing` gives picture and places together. Until then the
  old places stay, moved by the edit. New text without a place has that of the caret.
- The new text goes through `FormulaSpot::write`, so signs, prefixes and what waits are those of stage 1.
- **Refused with a note:** `²` and its like, and letters that the app cannot draw. The others are written. One function
  of the engine says it at the key, without a look at a font: `unicode_sub_sup` finds the like of `²`, and
  `stands_alone` the letters. ASCII passes. If no font has a letter after all, the check fails and the TeX line opens.
- `Held` keeps the `Place` too, since the byte alone does not say the box after an undo. If the TeX lacks this place,
  since something waited then, it is the end of the box, and without a `Place` that of the byte.
- `round-trip-fidelity.md` has the `|` of a cell as its one exception for a `\` that nobody typed. The signs that TeX
  uses itself are the second one, and it says so from here on, as does the head of `edit.rs`.
- **Composed text** is drawn as text over the formula, from the caret on, and written when it is done, by the same
  rules.
- `$`, `%` and the others as in task 21. Space leaves the box. At the end of the formula it leaves it and is a space in
  the text. An empty formula is that of task 12, with a square.

**Tests:** the example of the spec, key by key: `x=-b/2a`, Space, Escape in a new formula gives `$x=-b$`,
`$x=-\frac{b}{}$`, `$x=-\frac{b}{2a}$`. `the_places_move_with_the_keys`: three keys before a drawing arrives, and the
caret is behind each. `a_letter_of_another_script`: `ж` is written, `ا` is not, with a note.
`composed_text_stands_at_the_caret`. `undo_puts_the_caret_into_its_box`, also when a space waited.
`a_key_that_breaks_the_check_opens_the_line`.

**Commit:** `feat(ui): type in a drawn formula`

## Task 27: build in the drawing

**Files:** `crates/ui/src/page/formula/bar.rs`, `page/formula/draw_keys.rs`, tests.

`/`, `^`, `_` and the buttons use `build.rs`, each as a step `FormulaPart`. With nothing selected, the buttons for power
and index do what `^` and `_` do, or `x^2` would get a second power, which TeX does not take. A deleted part is a step
`Deletion` of its own. Until stage 5 a button for a grid writes it and opens the TeX line, with the caret in the first
cell.

**Tests:** each button in the drawing, with the caret in its first box, and in the TeX line for the three grids.
`no_button_within_text`. `a_fraction_is_one_step`: Undo after `/` gives `$x=-b$` with the caret behind `b`.
`two_presses_delete_a_fraction`.

**Commit:** `feat(ui): build fractions and powers in a drawn formula`

## Task 28: random keys in the drawing

The random test of task 14, with the keys of the drawing, all formulas of the corpus, and an engine that answers late.
After each key: the text of the field is that of the document but for what waits, the caret is at a place, and all bytes
outside the box are the same but for what the spec names. Undo of all gives the first bytes. The count of the formulas
that can be edited in the drawing is an assertion, so an update of the engine that lowers it shows. Then the end of the
stage.

**Commit:** `test(ui): press random keys in drawn formulas`

# Stage 4: selecting and names

## Task 29: select, copy and paste

**Not in the first version.** A selection in the drawing comes later. To copy or delete a whole formula, select it
on the page.

**Files:** `crates/markdown/src/tex/edit.rs`; new `crates/ui/src/page/formula/selected.rs`, tests.

```rust
/// The whole parts of one box from `anchor` to `place`: the box that has both.
pub fn selected(read: &Tex, anchor: Place, place: Place) -> ByteRange;
pub fn replace(tex: &str, read: &Tex, range: ByteRange, new: &str) -> Option<TexEdited>;
```

- Shift with the arrows and a drag. The page draws the selection from the rectangles, since Rune draws its own by its
  own layout. A drag out of the formula takes it whole and goes on in the text. Ctrl+A: the formula, then the document.
- Copy gives TeX without signs. Paste is that of task 12, with line breaks as spaces and without comments. If the text
  could no longer be edited in the drawing, nothing is pasted, with a note.

**Tests:** in `a+\frac{b}{c}`: from in front of `b` to `+` selects `+\frac{b}{c}`. `\alpha + b` without ` + `:
`\alpha b`. `$x^2$` pasted into `\frac{¦}{}`: `\frac{x^2}{}`. `\def\a{b}` is not pasted. A drag into the text and back.
Random selections are whole TeX, and what is copied and pasted into an empty formula is the same, but for comments and
line breaks.

**Commit:** `feat(ui): select, copy and paste in a drawn formula`

## Task 30: names after a backslash

**Not in the first version.** Names after a backslash come later.

**Files:** new `crates/ui/src/page/formula/name.rs`, tests; `crates/markdown/src/tex/commands.rs`.

`suggestions(start: &str) -> impl Iterator<Item = &'static str>`: at most eight, the usual ones first. The small field
is at the caret, in the panel's frame. Its keys are those of the spec. Nothing is in the document until the name is
finished.

A name that is typed in full wins over a longer one. One that is not whole becomes the first suggestion with Enter and
Tab only. Within `\text` a name is refused with a note.

**Tests:** `\al`, Enter: `\alpha`. `\al`, Space: it stays, with the note. `\in`, Enter: `\in`, not `\int`. `\frac` and
Space: `\frac{¦}{}`. `\,` at once. `\foo` stays with a note, Escape drops it. `\alpha+` writes `\alpha+`. One step each,
and none for a dropped one.

**Commit:** `feat(ui): type the name of a sign in a formula`

## Task 31: words, and buttons around a selection

**Not in the first version.** Words that become a function or a Greek letter come later.

**Files:** `crates/markdown/src/tex/build.rs`, `crates/ui/src/page/formula/draw_keys.rs`, tests.

`name_before(tex, read, place) -> Option<TexEdited>`: all letters in a row before the caret, if they are a function or a
Greek letter.

**Tests:** `sin` and Space: `\sin`, and Undo gives `sin`. `xsin`: Space leaves the box. `x^{pi¦}`: `x^{\pi¦}`. Within
`\text` a space. `a+b` selected, each button, and `/`, `^` and `_`: it is in the first box, and the caret in the next
empty one. The random test of task 28 with selections, names and words. Then the end of the stage.

**Commit:** `feat(ui): turn typed words into functions and Greek letters`

# Stage 5: grids

## Task 32: rows and columns in the TeX

**Files:** `crates/markdown/src/tex.rs`; new `tex/read/environment.rs`, `tex/edit/grid.rs` and `tex/edit/grid/cells.rs`,
since it is an edit like the others there, tests; the tests of the engine and of the marks in `crates/ui`.

**Still to do, with [task 25](#task-25-open-the-drawing),** which makes the file: the names of the cells in
`crates/ui/src/page/formula/drawing.rs` and in the catalogs, "row 2, column 1".

`BoxName::Cell { row: u32, column: u32 }`, from 0 on, for the matrices without a star, `smallmatrix`, `cases`, `aligned`
and `array` without lines. The part is `Built` then. Others stay one piece, and so does one with a `\cr`, with a
`\notag` or `\nonumber`, behind which nothing can be in a row, or with a `\ce` or `\pu` that is not plain. A plain one
begins with a letter or digit and has no command, `&` or comment in it. What rows and cells the engine makes of others is
not known to the reader. `Whole` stays for them. TeX with `\hline` is not read, as before.

```rust
pub enum GridEdit { RowAbove, RowBelow, ColumnLeft, ColumnRight, DeleteRow, DeleteColumn }
pub fn change_grid(tex: &str, read: &Tex, place: Place, edit: GridEdit) -> Option<TexEdited>;
```

- In an empty cell the caret is behind its blanks, but before the line break in front of the `\end`. Those blanks are not
  of the cell, and those behind what is in a cell are.
- The cells are those that the engine draws. It leaves out what is behind a last `\\` if nothing comes there, but not in a
  `smallmatrix`. So a row that has only one empty cell needs a `\\` behind it at the end, and gets one.
- `[2pt]` behind a `\\` is of the row above it.
- A new row is written like the row beside it, with its blanks and breaks, and has as many cells as the longest row. A new
  column goes only into rows that have the column beside it. An `array` gets and loses a letter with it.
- A row that goes takes its own comments along, and so does a cell that is the only one of the last row. When a column
  goes, a comment behind its cell can stay. Those of other cells stay, and no edit makes a blank line, which would
  end a formula in Markdown. With a `\r` by itself and a `\n` in one formula there is no edit: a line can end there for
  Markdown and not for a comment.
- The last row or column that goes takes the grid along.
- Backspace and Delete in an empty cell do nothing, unless all cells are empty: then the grid goes. An empty cell gets a
  square like each empty box. In a cell where nothing is drawn, such as `\color{red}`, the caret is in its row and
  column.

**Tests:** in `\begin{pmatrix} a & b \\ c & d \end{pmatrix}`, a row below the first gives
`\begin{pmatrix} a & b \\ & \\ c & d \end{pmatrix}`, a column right of the first
`\begin{pmatrix} a & & b \\ c & & d \end{pmatrix}`, without the first row `\begin{pmatrix} c & d \end{pmatrix}`. The
same with each row on its own line, and with a comment. Random edits: the other cells have their bytes, and the engine
has the same rows and cells as the reader, before and after.

**Commit:** `feat(markdown): change the rows and columns of a matrix`

## Task 33: grids on the page

**Not in the first version.** A matrix opens its TeX line.

**Files:** `crates/ui/src/page/formula/keys.rs`, `bar.rs`, `page/menu.rs`, tests; the catalogs.

Tab goes to the next cell, and out after the last. Enter goes to the cell below, and in the last row adds one. The
right-click menu has the six edits. The three grid buttons put the caret into the first cell of the drawing.

**Tests:** the button for the matrix, then `a`, Tab, `b`, Tab, `c`, Tab, `d`, gives
`\begin{pmatrix} a& b\\ c& d\end{pmatrix}`. `enter_adds_a_row`. Each item of the menu, each one step. The random test
with grids. Then the end of the stage.

**Commit:** `feat(ui): edit matrices and cases in the drawing`

## Task 34: look, measure and document

1. **Look at it in the app on Windows,** both themes, zoom 50, 100 and 300 %, screens at 100 and 150 %: each group of
   the bar, the panel at each edge, a formula in a heading, a cell, a quote, a link, right-to-left text; a wide one; one
   that fails. Contrast of the frame, the squares and the background. Japanese input, a dead key, Narrator through a
   formula, all with the keys alone. macOS and Linux if there is one at hand, else say so.
2. **Measure in release,** three runs each, with `measure`, before and after:

| What | To hold |
|---|---|
| A key in the quadratic formula, and in a 10 × 10 matrix, up to the picture on screen | 16 ms at p95 |
| The UI thread at a key in 16 KiB of TeX, and with over 1,000 lines | 1 ms, 2 ms |
| The same for `/`, `^`, `_` and a template | 4 ms |
| A key in a paragraph with 200 formulas | 16 ms at p95 |
| Memory after 1,000 keys that cannot be drawn | That after 100 |
| Memory with one formula of 5,000 items open, and after it is closed | Under 1 MB more, then as before |
| `stress-20k.md` in both modes: start, first frame, scroll, memory | Within the spread of the runs before |
| The release binary | Under 300 KB more. Else find out why |
| CPU with a formula open and nothing typed | Only the blinking caret |

3. **Documents:** `performance.md` with these tables, `architecture.md` (the reader, the open formula, the second
   worker), `README.md`, the roadmap, known issues (right-to-left text, letters that are refused), the status of the
   specs.

**Commit:** `docs: formulas can be edited in edit mode, with the measures`

## Joining it with other branches

**`main` (diagrams in Read mode),** before task 2:

| Place | What to join |
|---|---|
| `worker.rs` | The same commits on both sides. `left_behind` comes on top, and diagrams keep three |
| `Block::CodeBlock { closed }`, `Role::Diagram`, `code_role`, `code_row` | In Read mode a `math` fence is a formula whether it is closed or not, a `mermaid` one only if it is. In Edit mode both only if they are |
| `State`, `poll`, `page_el`, the version of the rows, `item_el` | The lines of both |
| Catalogs, `Message::ALL`, known issues | Count again, and give new numbers to this branch's new entries |

**`highlight` (colors in code):**

| Place | What to join |
|---|---|
| `Row { … }` and `rule` in `page/draw.rs` | Both new fields, `language` last |
| `Drawn::field` | It paints code only. A field with formulas goes through `page/pictures.rs`, and then through `colors.paint`, which gives nothing for it |
| `pieces.rs` | It changes how pieces of code are told apart for a cut block. A `math` block is one piece now. `Code::of_piece` gets it whole |
| `source_el` in `view/formulas.rs` | The code of a `math` block that waits or failed is colored, in both modes |
| Its merge tests | `\frac` in a `math` block that cannot be drawn has the color of Function, in Edit mode too |
| The TeX line | No colors. If wanted later, `Code::of_text` with `latex` gives them |

**Diagram editing,** later or before: whoever is second takes these from the first and adds its own cases.

| Shared | Task here |
|---|---|
| The two faults, longer fences, one piece for the block, deleting it | 2, 3 |
| `Where::On` with the frame and its keys | 9 |
| The place of the panel and its focus. The bar of diagrams goes above what is edited, not below | 10 |
| Which commands are greyed, and that a click beside closes | 11 |
| `WIDE` in the toolbar: each new button adds about 25 points | 15 |
| `StepKind` and its names, `Message::ALL` | 15 |

## What could go wrong

- **Rune in the real window** (task 19) is the largest risk. So that is tried before anything is built.
- **The state and the drawn field differ** for a frame (decision 2). The caret would jump. A debug assertion compares
  their marks when the field is built.
- **Signs are chosen wrongly** in a text nobody thought of. `works` reads the result each time, so the worst case is a
  refused edit or text, never a broken neighbour. The random tests look for more.
- **A paragraph near 16 KiB** needs up to 12 readings of at most 7 ms. If a key goes over its limit in task 14, the
  readings start at the line of the formula, or fewer forms are tried.
- **An update of RaTeX** draws the marked copy differently. The formula opens as TeX then, and the count of task 28
  fails.
- **Many pills in one field.** 200 were quick in the spec's trial, but with nothing else on the page.
- **Stage 3 is large,** and nothing is merged before its end. If it has to stop, ask the owner what becomes of stages 1
  and 2.

## Not included

All that the spec lists under "Not a goal", and Edit mode on phones.
