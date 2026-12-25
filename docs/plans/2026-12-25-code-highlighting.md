# Plan: code highlighting

Date: 2026-12-25. Spec: [code highlighting](../specs/2026-12-25-code-highlighting.md). Status: **built**
(2026-12-25).

**Tried:**

- **Windows, drawn without a window,** in both themes and both modes: Rust, Python, JSON, HTML, CSS, a diff, front
  matter, a quote and an item. Also typing `/*` and quotes, composed Japanese, a selection, and setting a language. A
  file of 44 slow blocks comes to rest.
- **Linux:** clippy is clean, and 934 unit tests pass.
- **Android:** it compiles. It was not run on a phone.
- These checks did not cover a real input method, or pasting into a word processor.
- **The measures** are in [performance](../performance.md#code-in-colors-2026-12-25).

**Goal:** code blocks with a known language have six colors, in Read and Edit mode. Nothing else changes.

**How:** `nagira-render` finds the language of a block and reads its code with `rune-highlights`. The result is a list
of byte ranges, each with one of six kinds. `nagira-ui` reads a block when its row is built, keeps the kinds as long as
a row has them, and gives them to Rune as ranges that can only change the color. A frame stops reading after 4 ms, and
the next one goes on.

## Rules for every task

- Test first: write the tests, see them fail, then write the code. Tests that say that nothing else changes pass
  without the code too. They are marked as **guards**, with the change to the code that has to make them fail.
- Each task ends with a reviewed diff and one commit, on the branch `highlight`. These have to be clean:
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`,
  `cargo deny check` and `cargo machete`. Where `measure.rs` changes, clippy and the tests of `nagira-ui` also run with
  `--features measure`.
- Files stay under about 500 lines. No `unsafe`, and no panic on any text.
- Only `crates/render/src/code.rs` and the files under `code/` name `rune_highlights`.
- No test depends on the clock. In tests of `nagira-ui` a frame has no limit on time, unless the test sets it to zero.
- The tests of today pass unchanged, those of the round trip and of editing above all.

## Checked before planning

With throwaway code against the pinned Rune, all parts of this plan together:

- **Both modes agree.** Over the fixtures and 3,000 random documents with quotes, items, tabs and all line endings, the
  text that the engine gets in Edit mode is that of Read mode, and so are the kinds. There are two differences. Blanks
  at the start or end of a line can differ: a tab that a quote or an item takes in part shows as spaces in Read mode.
  And a range can hold such blanks only. Neither shows, but in Markdown and Makefiles, where such a tab has a meaning,
  a line can then have other colors in the two modes.
- **Front matter keeps its `\r\n` in Read mode,** where fenced code and HTML have `\n`. So Read mode needs the same
  moving of ranges as Edit mode. One type does it for both.
- **Tokens end late.** The range of `let` is `let ` with the blank after it. Tests compare the text without blanks
  around it.
- **Nothing moves.** With `rust` and with the unknown `rusx`, the elements, the tree for screen readers and the copy
  are equal, also with Arabic, Hebrew, emoji and tabs. This makes the test easy.
- **The time in a frame.** With a limit of zero, each frame reads one block, then no frame is asked for. A key builds
  the rows twice in its frame, so it reads two.
- **When the rows go,** what is kept is empty after 20 frames of 16 ms. Rune can stop asking for frames one before
  that. Then the kinds of a few blocks stay until the next frame, whatever it is for.
- **Times in a release build,** for 16 KB: 0.27 to 0.32 ms for dense Rust, of which 0.014 ms makes the text. The slowest
  known took 10.1 ms (Svelte), 9.5 ms (ABAP, Wolfram), 8.5 ms (Astro), 7.1 ms (HTML) and 5.6 ms (MDX). On those of
  Svelte and MDX the engine gives up.

Not checked: Android, the release times of the whole app, and the size of its binary.

## Decisions

1. **`Code` is the one way to the engine.** It is made from the text of a row or from the pieces of a block. It holds
   the language, the colored part with `\n` as its line breaks, and where each line stands in the source of the text.
2. **`Row` gets `language` as its last field.** So it does not touch the line that the branch `math` adds. A field gets
   no new member: `Code::of_piece` answers for it, from the first piece of its block.
3. **The colored part is always copied,** also where it could be borrowed. That takes 0.014 ms for 16 KB, and one path
   is simpler than two.
4. **The table of tokens is a list of names,** as in the spec, the names without a color too. It is turned into an array
   by token once, when the first block is read. A token that is not in the list has no color, and a test finds it.
5. **Names left out** (`console`, `shellsession`, `csv`, `tsv`, `log`) are left out by name, not by language. `console`
   is another name for the shell in the engine, and `sh` keeps its colors.
6. **An escape or entity in the name of a language** is not decoded in Edit mode. So `c\+\+` is C++ in Read mode and C
   in Edit mode, and `&#114;ust` has no colors there. Nobody writes it, and decoding needs the parser.
7. **What is kept** is a map from the language to a map from the text to the kinds. So a lookup needs no copy of the
   text.
8. **The theme** counts as dark if its text is lighter than its background. Rune's theme does not say it.

## Task 1: run `poll` in the measures

The measures leave out `poll`, which the app runs in each frame. From task 6 on, code would stay plain in them after 4
ms. This comes first, so that the times before and after are taken in the same way.

**Files:** `crates/ui/src/measure.rs`.

- `run` and `run_edit` set `rt.poll = Some(poll)` right after `Runtime::new`, before the first frame.

**Tests:** those of today with `--features measure`. By hand: `cargo run --release -p nagira-ui --example measure
--features measure`, and again with a file and `--edit`. Both print all their measures as before.

**Then take the times before,** with this task and none of the others, as [task 8](#task-8-look-measure-and-document)
says, and build the release binary for its size.

**Commit:** `test(ui): run poll in the measures`

## Task 2: the language of a code block

**Files:** `Cargo.toml`, `Cargo.lock`, `crates/render/Cargo.toml`, `crates/render/src/lib.rs`,
`crates/ui/src/page/draw.rs` (`rule`); new `crates/render/src/code.rs` and `code/tests.rs`;
`crates/render/src/tests.rs`.

**Cargo:**

- `rune-highlights` in `[workspace.dependencies]`, from the same repository and commit as `rune`. Only `nagira-render`
  uses it.
- `[profile.dev.package.rune-highlights]` with `opt-level = 3`, and why: the slowest inputs take over 5 s otherwise.
- At `[profile.release]` a comment: no profile may set `panic = "abort"`, since the engine stops itself with a panic and
  catches it.

**Interfaces:**

```rust
/// A programming language that has colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Language(rune_highlights::Lang);

impl Language {
    /// The language that the info string of a code block names.
    pub fn of_info(info: &str) -> Option<Self>;
}

pub struct Row { /* as today, then: */ pub language: Option<Language> }
```

- `of_info`: skip blanks at the start, then all `{` and `.`. The name ends before the first character that is not an
  ASCII letter, a digit or one of `+#-_.`. An empty name is `None`.
- Then, in any case of letters: a name in `NOT_CODE` is `None`. A name in `ADDED` is read as the one it stands for. The
  rest goes to `Lang::from_name`. `Lang::PLAIN` is `None` too, or `text` would have a language.
- `items` sets `language` in the arm of `Block::CodeBlock`, from its `info`. The parser already gives front matter the
  info `yaml` or `toml`, and HTML `html`. All other rows have `None`.

**Tests** in `code/tests.rs`, where `name(info)` is `Language::of_info(info).map(|l| l.0.name())`:

- `the_first_word_names_the_language`:

| Info | `name` |
|---|---|
| `rust`, `Rust`, `rust,ignore`, `rust title="a"` | `rust` |
| `js {1,3}`, `js{1,3}`, `js:app.js` | `javascript` |
| `{.python}`, `{python}` / `{r, echo=FALSE}` | `python` / `r` |
| `c++` / `c#` / `f#` | `cpp` / `csharp` / `fsharp` |
| `{#name .python}`, `foo`, `text`, `plain`, an empty one, `{`, `é` | `None` |

- `names_that_the_engine_lacks_are_added`: for each of `ADDED`, `Lang::from_name` of the name is `None` and `name` is
  that of its language. The pairs are written out in the test: `node` javascript; `python3`, `py3` python; `posh`
  powershell; `obj-c` objective-c; `ndjson` jsonl; `geojson`, `webmanifest` json; `xhtml` html; `udiff` diff; `cfg`,
  `conf` ini; `shell-script` shellscript; `nasm` asm; `jenkinsfile` groovy; `arduino` cpp; `mysql`, `postgresql`,
  `postgres`, `plpgsql`, `sqlite` sql; `math`, `katex` latex. `NODE` works as `node` does. The right side is a name that
  `Lang::from_name` knows, and the test compares the languages.
- `what_is_not_code_has_no_language`: `console`, `shellsession`, `csv`, `CSV`, `tsv`, `log`, `asciidoc`, `rst`, `imba`,
  `marko` are `None`. `sh` and `mermaid` are not.

In `crates/render/src/tests.rs`:

- `a_row_says_its_language`: the rows of `---\na: b\n---\n`, `+++\na = 1\n+++\n`, `<div>\n</div>\n`, a `rust` fence, one
  without a name and indented code have the languages of `yaml`, `toml`, `html`, `rust`, `None` and `None`. A paragraph
  has `None`.

**Commit:** `feat(render): find the language of a code block`

## Task 3: the kinds of code

**Files:** `crates/render/src/code.rs`, `code/tests.rs`, `crates/render/src/lib.rs`, `crates/render/Cargo.toml`; new
`crates/render/src/code/kinds.rs` (the table) and `crates/render/benches/code.rs`.

**Interfaces:**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeKind { Comment, Keyword, String, Constant, Function, Type }

/// A part of the colored text of a `Code`, or of a shown text, that has a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeSpan { pub range: ByteRange, pub kind: CodeKind }

/// How much of a block gets colors, in bytes.
pub const COLORED_BYTES: usize = 16 * 1024;

/// The part of a code block that gets colors, as the engine reads it.
#[derive(Clone, Debug)]
pub struct Code { language: Language, text: String, starts: Vec<(u32, u32)> }

impl Code {
    /// The code of a row, from its shown text. `None` if no part of it can have colors.
    pub fn of_text(language: Language, shown: &str) -> Option<Self>;
    pub fn language(&self) -> Language;
    pub fn text(&self) -> &str;
    /// What each part of `text` is. This is the slow step.
    pub fn spans(&self) -> Vec<CodeSpan>;
    /// Those of `spans` that are in the range `part` of the source, each counted from the start of `part`.
    pub fn placed<'a>(&'a self, spans: &'a [CodeSpan], part: ByteRange) -> impl Iterator<Item = CodeSpan> + 'a;
}
```

- **`text`:** the first lines of the source, joined with `\n`, as many as fit whole in `COLORED_BYTES`. `\r\n` and a
  single `\r` count as one line break. An empty text gives `None`. A line that does not fit ends it and is not copied,
  so a long block or line takes no more memory than a short one.
- **`starts`:** pairs of a place in `text` and one in the source, only for lines where the distance between them
  changes. The source of a row is its shown text. A row without `\r` has one pair, `(0, 0)`.
- **`spans`:** a new `Highlighter` each time. A token without a kind gives no span.
- **`placed`:** one walk over both lists. It is right since no span goes over a line break.
- **`kinds.rs`:** `pub(super) fn kind_of(token: Token) -> Option<CodeKind>`. It reads a `LazyLock` array with
  `Token::COUNT` places, made with `listed(name) -> Option<&'static Listed>`. That looks up the whole name in the table
  of the spec, then without its last part after a dot, and so on. A `Listed` is a row of the table: its names, and
  `kind: Option<CodeKind>`, which is `None` for those without a color. (An `Option<Option<_>>` does not pass clippy.)

**Tests** (`kinds(info, code)` gives the text of each span without blanks around it, and its kind):

- `every_token_is_in_the_table`: `listed(token.name())` is `Some` for each of `Token::all()`.
- `the_longest_name_counts`: the `kind` of `listed` is Constant for `string.escape`, String for `string.regex`, Function
  for `selector.class`, Keyword for `selector.pseudo`, Type for `tag.component.jsx`, Keyword for `tag.jsx`, Keyword for
  `variable.special`, and `None` for `variable.parameter`. `new.token` is not listed.
- `common_languages_have_their_kinds`, where the list is all that `kinds` gives:

| Info | Code | Kinds |
|---|---|---|
| `python` | `def f(self): return 'a' # b` | Keyword `def`, Function `f`, Keyword `self`, `return`, String `'a'`, Comment `# b` |
| `json` | `{"a": [1, true, "b"]}` | Function `"a"`, Constant `1`, `true`, String `"b"` |
| `html` | `<!-- a --><a href="b">c</a>` | Comment `<!-- a -->`, Keyword `a`, Function `href`, String `"b"`, Keyword `a` |
| `toml` | `[b]`, then `c = "d"` | Function `b`, `c`, String `"d"` |
| `sql` | `SELECT a, 1 FROM b -- c` | Keyword `SELECT`, Constant `1`, Keyword `FROM`, Comment `-- c` |
| `c` | `#include <a.h>`, then `int x = 0;` | Keyword `#include`, String `<a.h>`, Type `int`, Constant `0` |
| `diff` | `-a`, then `+b`, then ` c` | Constant `a`, String `b` |
| `latex` | `\frac{a}{b} % c` | Function `\frac`, Comment `% c` |
| `mermaid` | `graph LR`, then `A-->B %% x` | Keyword `graph`, Constant `LR`, Comment `%% x` |

- `rust_has_all_six`: `enum E {}`, `fn f() -> u8 { 1 }` and `"a" // b` on three lines hold Keyword `enum`, Type `E`,
  Function `f`, Type `u8`, Constant `1`, String `"a"` and Comment `// b`.
- `only_the_first_16_kb_have_colors`: `a=12;\n` as JavaScript, repeated to 20,000 bytes, gives a `text` of 16,379
  bytes, which ends in `;`. With one letter more in the first line it has 16,380, and its last line still has a span. A
  line of exactly 16,384 bytes is whole, alone and with another line below it.
- `a_long_first_line_has_no_colors`: 16,385 letters, then `\nlet a = 1;`, give `None`. So does an empty text.
- `line_breaks_do_not_move_the_colors`: YAML `a: b\r\nc: 1\rd: 2` has the `text` `a: b\nc: 1\nd: 2`. `placed` over the
  whole source gives Function at 0..1, 6..7 and 11..12, String at 3..4, and Constant at 9..10 and 14..15.
- `the_slowest_inputs_end`: each of `SLOW` below, repeated to 16 KB, gives spans that hold the rules of the next test.
  SCSS, LESS, CSS, Svelte and MDX give none, since the engine gives up.
- `ranges_are_in_order` (property test, 2,000 cases): any of `Lang::all()`, and up to 400 pieces, each a random
  character, a line break, or one of `` ` ``, `"`, `'`, `/*`, `<a `, `{`, `\`, `#`, `fn`, an emoji and a null character.
  Each span is not empty, starts at or after the end of the one before, is on character boundaries, ends within `text`
  and has no `\n`.

`benches/code.rs` times `Code::of_text` with `spans`, for 16 KB each. **To hold** in release: 0.5 ms for `usual`, which
is `fn main() { let x = "a"; } // c` on each line, and 25 ms for each of `SLOW`. The test and the bench each have that
list: SCSS `{#\#`, LESS `{""@@`, CSS `{<'::\'''`, Svelte `<?php> `, Wolfram `_a`, ABAP `-a`, Astro `<?php-->`, HTML
`<?php%>(*` and MDX ``\``` ``. The first three came from step 3 of task 8.

**Commit:** `feat(render): tell what each part of code is`

## Task 4: the code of a cut block

Edit mode cuts a block into pieces, and each piece has the quote marks and indents of its lines.

**Files:** `crates/render/src/code.rs`, `code/tests.rs`; new `crates/render/tests/code.rs`.

**Interface:**

```rust
impl Code {
    /// The code of the whole block that `pieces[index]` belongs to. `None` if it is not code or HTML, or if no
    /// part of it can have colors.
    pub fn of_piece(text: &str, pieces: &[Piece], index: usize) -> Option<Self>;
}
```

- Go back from `index` to the piece whose place is `Only` or `First`, and take its language: `html` for
  `PieceKind::Html`, else the text of `Piece::language`. Front matter is a `Code(Some(_))` without one that starts at 0:
  `yaml` if the text starts with `---`, `toml` with `+++`. Indented code is `Code(None)` and has none.
- Then add the lines of the pieces from there to `Only` or `Last`, each without `Piece::line_prefix` at its start, which
  is cut to the length of the line. It can be longer: a block without a line, as in `` > > ```rust `` above `> a`, has
  the prefix of the line below it. Between two pieces is one `\n`. The source of `starts` is the document.
- For a field, `placed(spans, piece.content)` gives the ranges in its text, since a field is as long as the content of
  its piece, byte for byte.

**Tests** in `code/tests.rs`, with `split` and the span texts of each piece:

- `a_cut_block_is_read_from_its_start`: a `rust` fence with `/*`, 100 lines `a`, `*/` and `let b = 1;` has more than one
  piece. Each line `a`, in the second piece too, is a Comment, and `let` a Keyword. Asked with any index, `of_piece`
  gives the same `text`.
- `marks_around_the_block_are_left_out`: `> - ~~~ rs\r\n>   let a = "b\r\n>   c"; // d\r\n>   ~~~` has the `text`
  `let a = "b\nc"; // d`. The spans in the source have the texts `let`, `"b`, `c"` and `// d`.
- `front_matter_and_html_have_a_language`: `---\r\na: 1\r\n---\r\n`, `+++\na = 1\n+++\n` and `<a b="c">\n` give the
  languages of `yaml`, `toml` and `html`. A fence without a name below such front matter gives `None`, and so do
  indented code, a paragraph and a table.
- `the_language_of_an_open_fence_counts`: `` ```rust\nlet a `` gives Keyword `let`.
- `a_block_without_a_line_is_no_code`: `` > > ```rust\n> a `` gives `None` for its first piece, and does not panic.

In `tests/code.rs`, which takes `common` as `tests/field.rs` does:

- `both_modes_have_the_same_colors`, over `common::files()` and (property test) `common::nested()`. That has hardly any
  code with a token in it, so its text is changed first: a line break after ```` ``` ```` gets `rust` before it, `code`
  becomes `let a = "b`, and a tab with `in` becomes a tab with `c"; // d`. The rows with `Role::CodeBlock` and the
  pieces that start a block of code or HTML are as many, in the same order. For each pair the language is the same. The
  lines of `text` are the same without blanks at their start, and without blanks and line breaks at the end of the text.
  The span texts without blanks around them and their kinds are the same, those with only blanks left out. No span is in
  a hidden range of the `Field`. A pair counts as equal if one side is `None` and the other has only blanks.

**Commit:** `feat(render): read the code of a cut block as a whole`

## Task 5: colors in Read mode

**Files:** new `crates/ui/src/colors.rs`, `colors/tests.rs`; `crates/ui/src/lib.rs`, `changes.rs`, `style.rs`,
`view.rs`, `view/items.rs`, `page/draw.rs`.

**Interfaces:**

```rust
// style.rs
pub(crate) fn code_color(kind: CodeKind, t: &tok::Theme) -> Color;

// colors.rs
type Kinds = Arc<[CodeSpan]>;

/// What the code on the page is, as long as a built row has it.
#[derive(Debug, Default)]
pub(crate) struct Colors {
    kept: RefCell<HashMap<Language, HashMap<Box<str>, Kept>>>,
    /// How many blocks were read.
    #[cfg(test)]
    reads: Cell<usize>,
}
#[derive(Debug)]
struct Kept { kinds: Kinds, is_asked: Cell<bool> }

impl Colors {
    /// Drops what no row has and nobody asked for since the last call.
    pub(crate) fn next_frame(&mut self);
    /// What the parts of `code` are, read now if it is not kept.
    pub(crate) fn get(&self, code: &Code) -> Kinds;
    /// Gives `drawn` its colors. It shows the range `part` of the source of `code`.
    pub(crate) fn paint(&self, drawn: El, code: Option<&Code>, part: ByteRange, t: &tok::Theme) -> El;
}

// view/items.rs
pub(crate) fn row_el(row: &Row, t: &tok::Theme, link: Color, scale: f32, colors: &Colors) -> El;
pub(crate) fn code_el(
    code: &str, language: Option<Language>, t: &tok::Theme, scale: f32, colors: &Colors,
) -> El;
fn indented(drawn: El, row: &Row) -> El;
```

- `State` gets `colors: Colors`. It derives `Debug`, so `Colors` derives it too. Task 6 writes one by hand, since a
  waker has none.
- `get` returns an `Option` from task 6 on. Here it would always be `Some`, which does not pass clippy.
- `next_frame` keeps an entry if `is_asked.take()` or if `Arc::strong_count` is over 1, and drops a language with no
  entry. Both conditions are looked at each time, so that the mark is always cleared.
- `paint` returns `drawn` as it is without `code`. Else it adds `color_spans_shared` with `placed`, and
  `.data(kinds)`, also when the kinds are empty. So the row holds the kinds.
- `poll` calls `s.colors.next_frame()` once, first, whatever else has arrived.
- `code_el` no longer adds the indent. `row_el` does, with `indented`. The branch `diagrams` has the same two.
- `rendered_items` sets `.virtual_selection_skip_eager(true)`.
- `code_color`, light and dark: Comment `5b5e63` `9b9ea5`, Keyword `611597` `b88ee8`, String `206b38` `86d797`, Constant
  `753515` `e89960`, Function `145db8` `8bbff6`, Type `016569` `8adbdb`.

**Test helpers** in `colors/tests.rs`: `ink(rt, text) -> Color`, the color of the first `PaintCommand::Text` of
`rt.frame_snapshot(0.0)` whose part `bytes` of `display`, without blanks around it, is `text`. That call is a frame of
its own, with its `poll`. `kept(rt) -> usize`, how many blocks are kept. `shape(rt)`, the role, place, text and text
size of all elements, and the tree for screen readers.

**Tests:**

- `code_has_its_colors`: in `` ```rust\nlet a = "b"; // c\n``` ``, `let`, `"b"` and `// c` have the colors of Keyword,
  String and Comment, and `a =` that of the text. The same in a quote, in an item, and for `yaml` front matter with
  CRLF.
- `code_without_a_language_is_plain` (a guard: `Lang::from_name_or_auto` in place of `from_name`): with `foo`, `text`,
  `console`, none and indented code, the whole line has the color of the text. `reads` is 0 and `kept` has a capacity of
  0, so no memory was taken.
- `each_color_can_be_read_on_the_card`: the contrast of all six on `theme(false).card` and `theme(true).card`, worked
  out in the test by the formula of WCAG, is at least 4.5. The cards are white and `1c1d20`.
- `nothing_moves` (a guard: `.spans` with italics in place of the colors): `shape` is equal for a block in `rust` and in
  the unknown `rusx`, where `reads` is 1 and 0. Its code has a string with Arabic, Hebrew, Chinese, an emoji of a family
  and a combining mark, a comment between Arabic letters, a tab, and a comment of over 100 letters that wraps. Select
  All and a copy give the same text and the same HTML.
- `a_theme_reads_nothing_again`: after `rt.set_system_dark(true)`, `let` has the dark color of Keyword and `reads` did
  not change.
- `a_block_is_read_once`, with `rt.poll = Some(poll)`, since nothing is dropped without it: over 10 updates of the view,
  with two frames after each, `reads` stays 1, for `rust` and for MDX ``\``` `` repeated to 16 KB, on which the engine
  gives up. Two blocks with the same code are read once.
- `only_built_rows_keep_their_colors`, with `rt.poll = Some(poll)`: 300 different blocks. After 30 turns of the wheel
  and 30 frames at rest, `kept` is the number of blocks among the elements, and all of these are kept.
- `nothing_is_kept_without_code`, with `poll`: after `set_mode` to Source Edit, after another document without code, and
  after `files::close_file`, `kept` is 0 within 40 frames of 16 ms, which the test runs whether Rune asks for them or
  not. `rt.next_wake()` is `None` then.
- `rows_of_a_selection_are_not_built`, with `poll`: with all of the 300 blocks selected and a jump to the middle,
  `reads` is under 60 in all. It is over 300 if Rune builds all selected rows. What is kept is the blocks that are built
  and at most the first and the last.

**Commit:** `feat(ui): show code in colors in read mode`

## Task 6: the time in a frame

**Files:** `crates/ui/src/colors.rs`, `changes.rs`; new `crates/ui/src/colors/tests/time.rs`.

**Interfaces:** `Colors` gets these fields, and a `Default` and a `Debug` by hand:

```rust
/// How long a frame may read code.
limit: Duration,
spent: Cell<Duration>,
has_read: Cell<bool>,
/// Whether a block was left for the next frame.
is_left: Cell<bool>,
wake: Option<Waker>,

pub(crate) fn start(&mut self, wake: Waker);
/// As before. It also starts the time again and says whether blocks were left.
pub(crate) fn next_frame(&mut self) -> bool;
```

- `limit` is `TIME_IN_FRAME`, 4 ms, and `Duration::MAX` in tests.
- `get` now returns `Option<Kinds>`. What is kept is given at any time. Else, if a block was read in this frame and
  `spent` is at least `limit`, it sets `is_left`, wakes the app if it was not set before, and returns `None`. So the
  first block is read whatever it takes, and a frame wakes the app once at most. For `None`, `paint` returns `drawn` as
  it is.
- `setup` calls `s.colors.start(wake.clone())` beside that of the images.
- `poll` joins the answer of `next_frame` with a single `|`. A `||` would leave it out when images arrive. It answers
  `true` when blocks were left, so all rows are built again.
- During a scroll with blocks left, a debug build of Rune can warn once that `poll` changed the view in many frames.
  That is meant here: each of these frames shows new colors.

**Test driver** `Slow` in `time.rs`: a `Runtime` with `poll`, a limit of zero, and a waker that counts. `blocks(n)`
makes `n` different Rust blocks of 6 lines with a paragraph between them. `reads()` takes the count. `plain()` is how
many built blocks are not kept. `rest() -> usize` runs a frame of 16 ms while the app was woken since the last one, 100
at most, and asserts that each read one block at most. It can be none, when the rows that were left are gone or have
their colors already. Then it runs 30 frames and asserts that none read a block or woke the app, that `plain()` is 0 and
that `rt.next_wake()` is `None`. It returns the number of frames.

**Tests:**

- `each_frame_reads_one_more_block`: the first frame reads 1 and `plain()` is over 0. `rest()` returns as many frames as
  were plain, or fewer when rows go.
- `a_page_gets_its_colors_after_a_scroll`: `rest()` ends after 30 turns of the wheel, and after `scroll_to_y` to the
  end.
- `a_page_gets_its_colors_with_both_ends_of_a_selection_away`: Select All, a jump to the middle, `rest()`. Then an
  update that changes nothing, and `rest()` again.
- `what_was_left_does_not_matter_later`: while blocks are left, change to Source Edit, close the file, or show another
  file, or the changed file from disk (`Change::Read` in `s.changes`). Each comes to rest within 40 frames: nothing is
  read any more, or, where the new document has code, `rest()` ends.
- `a_theme_does_not_start_it_again`: at rest, a change of theme reads 0 and wakes nobody.
- `the_time_adds_up`, without a runtime: with a limit of zero, `get` of two blocks gives `Some` and `None`, and the
  waker ran once. A third gives `None` and it still ran once. After `next_frame`, which is `true`, the second gives
  `Some`. With `Duration::MAX` all three give `Some`, and `next_frame` is `false`.

**Commit:** `feat(ui): read slow code over several frames`

## Task 7: colors in Edit mode

**Files:** `crates/ui/src/page/draw.rs`, `crates/ui/src/colors.rs`; new `crates/ui/src/colors/tests/edit.rs`.

- **`Colors::paint_piece`** gives a field its colors with `paint`, from `Code::of_piece(text, pieces, index)` and the
  `content` of the piece. **`Drawn::field`** passes what it returns today through it. This covers the field with the
  caret and all others, for code and HTML. Other pieces give `None` before any text is copied.
- **`Colors::read_piece`** is `Code::of_piece` and `get`. The result is dropped: it is only asked for, so that it is read
  first and kept. **`page_el`** calls it before it builds rows, for `Where::Piece(at)` and `Where::Language(at)`.
- `draw.rs` has over 500 lines. So only the calls are there, and the work is in `colors.rs`.

**Tests** (with `open_at`, `typed`, `primary('z')`, `ink`):

- `a_key_has_its_colors_in_its_frame`: caret at the start of `let a = "b"; // c`. After typing `//` the whole line has
  the color of Comment, in the frame that follows. After an undo `let` is Keyword again. After typing `/*` the line
  below is Comment too.
- `the_language_can_be_typed`: caret after `rust`. `x` makes the line plain, and Backspace gives it back its colors.
- `a_cut_block_has_the_colors_of_read_mode`: the block of 100 lines in a comment of task 4, plain, in a quote, in an
  item and with CRLF. The colors of all runs of code are those that Read mode draws, line by line. The windows are 3,000
  points high: Rune draws no run out of view, and the `let` at the end has to be compared too.
- `front_matter_and_html_have_colors`: `a` in `---\r\na: 1\r\n---` has the color of Function, and `a` in `<a b="c">`
  that of Keyword.
- `colors_stay_around_a_composed_text`: with `Ime::Preedit("xy")` before `let`, `xy` has the color of the text, and
  `let` and `// c` keep theirs. `reads` does not change. Once it is written, the frame that follows has the colors of
  the new text.
- `nothing_moves_in_edit_mode` (a guard, as in task 5): the same, with the caret in the block and outside it, plain and
  in a quote. The copied Markdown differs only in the name of the language. `shape` does not notice italics in a field,
  so the style and place of each drawn letter are compared too.
- `a_key_comes_before_the_blocks_that_are_left` (with `Slow`): caret in the fourth block. The first frame reads that
  one. Three letters, a frame after each: each time the new code is kept at once, 2 blocks at most are read, and others
  may still be left. The same for an undo. Then `rest()` ends.
- `a_language_comes_before_the_blocks_that_are_left`: the same for the `s` that makes `rs` of the language `r`.
- `the_page_comes_to_rest_with_the_caret_away` (with `Slow`): caret in the first block, a jump to the middle, `rest()`.
- `each_frame_reads_one_more_block_in_edit_mode`, and after the wheel, a jump to the end, and Select All.

**Commit:** `feat(ui): show code in colors in edit mode`

## Task 8: look, measure and document

**Files:** `docs/performance.md`, `architecture.md`, `stack-decision.md`, `coding-rules.md`, the roadmap, `README.md`,
the spec and this plan.

1. **Look at it in the app on Windows,** in both themes and both modes: Rust, Python, JSON, HTML, a diff and front
   matter, in a quote and an item too. Type `/*` and `"` into a block, type a language, select over code, copy it into a
   word processor. Then with an input method, such as Japanese, in the middle of a comment. Then a file with 40 slow
   blocks, and see that the window is still in the end: no CPU.
2. **Android:** build the app and scroll through a file with code. If no phone is at hand, say so in the report.
3. **Look for slower inputs in a release build,** with a throwaway program: for each language, texts of 16 KB made of
   one to three short pieces, for about 10 minutes. The 15 ms in the spec came from such a run. Put the slowest into the
   bench and the test of task 3. **To hold:** 25 ms for each. It was 16 ms, but SCSS, Sass, LESS and CSS take 20 to 21
   ms, where the engine stops itself. With 8 KB, LESS takes 21 ms too, so `COLORED_BYTES` stays at 16 KB
   ([the spec](../specs/2026-12-25-code-highlighting.md#in-a-release-build)).
4. **Measure in release,** before (`main` with task 1) and after, three runs each, in turns, with nothing else running.
   The files are made outside the repository. Each runs in both modes:

| Document | To hold |
|---|---|
| `stress-20k.md` | The budgets of `performance.md` |
| The same, with every ` ```rust ` as ` ``` ` | Load, first frame, scroll and peak memory within the spread of the three runs before |
| One Rust block of 300 lines, all of it colored | A letter within 16 ms at p95 |
| One Rust block of 1,000 lines, and one of 5,000 | A letter within 16 ms at p95, or as long as before if that was more |
| 40 different blocks of 16 KB, `_a` as Wolfram and `<?php> ` as Svelte in turns | First frame within 500 ms. A letter may take 42 ms, as the spec has it |

   Also `cargo bench -p nagira-render --bench code`, with the two limits of task 3.
5. **The size of the release binary** (`cargo build --release -p nagira-desktop`), before and after. **Over 2 MB more,
   ask the owner before the merge.** The number goes into the stack decision and the spec.
6. **Documents:**
   - `stack-decision.md`: the row names only `rune-highlights`, with what it adds to the binary. It reads the blocks
     that are built, up to 16 KB of each. Without `tree-sitter`.
   - `architecture.md`: `nagira-render` finds the language and the kinds of code. The bounded cache for highlighting
     moves from its row to that of `nagira-ui`. Under Threads, "highlighting" leaves the list of what runs in the
     background, and a sentence says that code gets its colors on the UI thread, 4 ms in a frame.
   - `coding-rules.md`: "highlighting of big blocks" leaves the list of what runs in the background, for the same
     reason.
   - The roadmap, M4: all off the UI thread but the colors of code, which have a limit. Code has colors since the date
     of the merge.
   - `README.md`: "Shows code blocks in colors, for over 180 languages." after the line on what it renders.
   - `performance.md`: a section with the tables of step 4. The spec: the measured numbers and the status. This plan:
     its status.

**Commit:** `docs: code has colors, with the measures`

## Order

2 to 8 follow each other in this order. Each needs the one before, or changes the same files. Only 1 needs nothing and
can be built beside 2 to 4, in a checkout of its own. The times before are taken with 1 alone.

## Joining it with `diagrams` and `math`

Both branches change the same places. This one keeps its part of them small. Whoever merges last joins these:

| Place | What to join |
|---|---|
| `Row { … }` in `crates/render/src/lib.rs` and `rule` in `page/draw.rs` | Both new fields: `math` after `images`, `language` last. The compiler finds the rest |
| The arm of `Block::CodeBlock`, or `code_row` of `math` | `Language::of_info` for **every** code block, `mermaid` and `math` included. The role is decided first and does not matter here |
| `row_el` in `view/items.rs` | The arm for `Role::CodeBlock` and `Role::Diagram` calls `indented(code_el(&row.text, row.language, t, scale, colors), row)`. `indented` is `pub(crate)`, as in `math` |
| `diagram_el` in `view/diagrams.rs` | It draws the code itself while it works and when it fails: `code_el` there gets `row.language` and the colors too |
| `source_el` in `view/formulas.rs` | It draws the source of a `math` block itself. For `Role::CodeBlock` that text goes through `colors.paint` |
| `poll` in `changes.rs` | One call of `s.colors.next_frame()` in each `poll`, before anything that can leave early, joined with a single `\|` |
| `setup`, the fields of `State`, `mod` lines, `Cargo.toml` | All lines of all branches |
| `rendered_items` | `virtual_selection_skip_eager(true)` once |
| Whether a theme is dark | `diagrams` works it out in the same way. One function in `style.rs` for both |
| `measure.rs` and `measure/diagrams.rs` | `rt.poll` is set for each `Runtime`. In `run_diagrams` any frame can then take a drawing, also one of `settle`, where `last` is not set. So its waker sends the time, `last` is the latest that was sent, and the call of `poll` by hand goes |
| Stack, architecture, roadmap, README, performance | All rows and sentences. The roadmap says of M4 that all but the colors is off the UI thread |

Three tests come with the merge, in `colors/tests.rs`: `graph` in a `mermaid` block that is not drawn has the color of
Keyword in Read mode, `\frac` in a `math` block that cannot be drawn has that of Function, and both have them in Edit
mode. If Edit mode draws diagrams and formulas by then, their code still goes through `Drawn::field`.

## What could go wrong

- **An upgrade of Rune adds a token or takes a language away.** `every_token_is_in_the_table` and
  `names_that_the_engine_lacks_are_added` fail. New colors for a token are a choice, so the test is not made to pass by
  itself.
- **A slower input than those known.** The time in a frame limits how many are read, not one alone. The engine stops
  itself, after 21 ms with the slowest known. Over 25 ms, the limits have to be looked at again.
- **A frame without `poll`.** After 4 ms in all, every block stays plain. A new shell or test of time has to set it.
- **`panic = "abort"`** in a profile would close the app on some MDX. The comment in `Cargo.toml` says so.

## Not included

All that the spec lists under "Not now".
