# Plan: the header of a code block

Date: 2026-12-26. Spec: [the header of a code block](../specs/2026-12-26-code-block-header.md). Status: done (2026-12-26).

**Goal:** a thin line at the top of each code block has its language and a button to copy its code. In Edit mode a click
on the language changes it.

**How:** `nagira-markdown` finds the name and the code of a block, `nagira-render` puts the name in the row, and
`nagira-ui` draws one line for both modes. The open tag is the place `Where::Language` of today, with its field in the
line and keys of its own.

## Rules for every task

- Test first: see the tests fail, then write the code. **Guards** say that nothing else changes, and pass before too.
- Each task ends with a checked diff and one commit, on a branch from `main` with `fence-end`. These have to be clean:
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`,
  `cargo deny check`, `cargo machete`. The tests and clippy of `nagira-ui` also run with `--features math`.
- New files have at most about 500 lines. `page.rs`, `page/draw.rs` and `page/keys.rs` have more: add only a few. No
  test depends on the clock.
- An edit changes only the bytes that follow the fence. The round-trip tests pass unchanged.

## Checked before planning

**Tried** on `fence-end`, without a window:

- **The line as the last child of the card,** pinned to its top. The code keeps its place in the tree, so a selection
  stays when a drawing comes. In Read mode Select all and drags copy no tag.
- **The field in the line** takes the focus, clicks and typing. 300 letters in it or in the label do not move the icon.
- **The check mark:** `Tx::wake_at` after a copy, `poll` ends it, then no wake or frame is left.
- **The keys of the open tag** and undo, for task 4. Of today's tests, without `math`, those failed that 2 to 4 name.
- **The code of a block in Edit mode,** as in task 1, is that of Read mode in all fixtures. Of 133,508 random blocks
  1,969 differed, in blanks and line breaks.

**Read only:** `press_on_return()`, for Enter on a focused button, and `preserve_focus_on_press(true)`.
**Nobody has tried:** a screen reader, a phone, a real input method, the look on a screen.

## Decisions

1. **The name is a range in what follows the fence:** one function for the tag, the colors and what a click selects.
2. **`Block::CodeBlock` gets what follows its fence as written:** `info` is decoded, and HTML has one too.
3. **An open tag is no state of its own.** While the caret is there, `Page` remembers what `Tag` of task 4 has.
4. **Escape writes back,** as a step `Other`. An undo would also take back what is in the same step.

## Task 1: names and code

**Commit:** `feat(render): find the written name of a language and the code of a block`.
**Files:** new `crates/markdown/src/fenced_text.rs` and `fenced_text/tests.rs`; `lib.rs`, `build.rs`, `pieces.rs`;
`crates/render/src/lib.rs`, `math.rs`, `code.rs`, `code/tests.rs`, `tests.rs`, `crates/render/tests/code.rs` (both
modes); `crates/ui/src/page/draw.rs` (`rule`: a field).

```rust
// nagira-markdown, fenced_text.rs
/// Where the name of the language is in `info`, which is what follows a fence on its line.
pub fn language_name(info: &str) -> Option<Range<usize>>;
/// The code of the block that `pieces[first]` starts: without prefixes, with `\n`, without its last line break.
pub fn code_of(text: &str, pieces: &[Piece], first: usize) -> String;
/// What follows the fence that is the first one in `text[start..end]`, on its line. `Piece::language` uses it too.
pub(crate) fn after_fence(text: &str, start: usize, end: usize) -> Option<ByteRange>;
// lib.rs
Block::CodeBlock { /* … */ /** What follows the fence, as written. `None` without one. */ written: Option<&'a str> }
// nagira-render, lib.rs
pub struct Row { /* … */ /** The tag of code with a fence. Empty if it names no language. */ pub tag: Option<String> }
/// The name in `info` for a tag: its first 64 characters, and `…` if there are more.
pub(crate) fn tag_of(info: &str) -> String;
/// The tag of the block of code that starts with `piece`, for Edit mode. `None` without a fence.
pub fn tag_of_piece(text: &str, piece: &Piece) -> Option<String>;
```

- **`language_name`:** blanks at the start go, then all `{` and `.`. The name goes up to the first character that is not
  `is_alphanumeric()` or one of `+ # - _ .`. `None` if it is empty, if `="` or `='` follows, or if a `{` went and the
  name does not start with `is_alphabetic()`.
- **`code_of`:** for each piece up to the one with `Place::Only` or `Place::Last`, each line without
  `Piece::line_prefix`, joined with `\n`. An empty line has no prefix. If the last piece ends where its content ends, so
  that no closing fence follows, one line break at the end goes. A null character becomes `\u{fffd}`.
- `Language::of_info` takes its name from `language_name`. `code_row` gives it `written` where there is one, else
  `info`. So `html`, `yaml` and `toml` stay. The roles of diagrams and formulas still go by `info`.
- `of_first_piece` goes on looking at a bounded part of the line, and so does `tag_of_piece`: the name of a
  cut line is cut too, far behind 64 characters.

**Tests:**

- `the_name_is_the_first_word`: the names in the table of the spec, and `  js x`, `js{1,3}`, `中文`, `c\+\+` give `js`
  twice, `中文`, `c`. The range is that of the name, `2..4` in `  js x`.
- `no_name`: the last row of that table, `diff='a'`, `{ .rs}`, `{1c}`.
- `a_row_has_the_tag_as_it_is_written`: `c\+\+` gives `Some("c")`, a bare fence `Some("")`; indented code, HTML and
  front matter `None`; in a quote and an item and with CRLF as outside. 64 letters are whole, 65 end in `…`.
- `both_modes_have_the_same_code`: `code_of` is the text of the row for each block of the fixtures, with `\n` for
  `\r\n`. For random documents of fences, `> `, `- `, `1. `, tabs, blanks, `<div>` and letters, with both line endings,
  they are equal without blanks and line breaks.
- `code_of_an_open_block`: `~~~\na\n\n\n` gives `a\n\n`, ` ```\n\n``` ` and ` ``` ` give an empty text.
- `code_has_only_its_own_text`, `code_of_a_block_in_pieces_is_whole`: marks, indents, the three line breaks, a null
  character, and a block of more than four pieces in a quote.
- `no_name_loses_its_colors`, a **guard:** `python=12`, `js{1,3}`, `{r, echo=FALSE}` have the language of before.

**Test of today that changes:** `a_diagram_in_a_list_has_its_marker_in_a_row_of_its_own` compares two rows: also the tag.

## Task 2: the line in Read mode

**Commit:** `feat(ui): show the language of code and copy it in Read mode`.
**Files:** new `crates/ui/src/view/code_head.rs`, `copied.rs`, `copied/tests.rs`, `view/code_head/tests.rs`;
`view/items.rs`, `view/diagrams.rs`, `view/formulas.rs`, `view.rs`, `changes.rs`, `lib.rs`, `icons.rs`, `page/draw.rs`,
`page/tests.rs`, `colors/tests.rs`, `colors/tests/edit.rs`, `view/diagrams/tests.rs`,
`view/diagrams/tests/reasons.rs`; `crates/i18n/src/lib.rs`, the four catalogs.

```rust
// copied.rs
/// A block of code: the start of its row in the text. Task 3 adds `Block(BlockId)`, the one in Edit mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CodeAt { Item(u32) }
/// The block that shows the check mark, and which page it is on: the two counters of the pages in `State`.
#[derive(Debug, Default)]
pub(crate) struct Copied { at: Option<(PageNumber, CodeAt)>, until: f64 }
impl Copied { pub(crate) fn is_over(&mut self, now: f64) -> bool; }
impl State { pub(crate) fn is_copied(&self, at: CodeAt) -> bool; }
pub(crate) fn copy_code(s: &mut State, tx: &mut Tx, at: CodeAt);
// view/code_head.rs
pub(crate) fn head_height(scale: f32) -> f32;                 // 28 × the scale, at least 28
/// `card` with the line at its top. `tag` is `None` for code without a fence.
pub(crate) fn with_head(card: El, tag: Option<El>, icon: El, scale: f32) -> El;
pub(crate) fn tag_el(s: &State, name: &str, t: &tok::Theme, scale: f32) -> El;
pub(crate) fn copy_el(s: &State, at: CodeAt, t: &tok::Theme) -> El;
/// `card` with the line of Read mode.
pub(crate) fn with_head_of(card: El, row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El;
```

- `with_head` sets the padding at the top to `head_height` and adds a row as the **last** child, pinned at the top, left
  and right: the tag, which shrinks, and the icon, 44 wide and pinned at the right, both as high as the line. The tag
  ends before the icon. The padding at the left is in the tag.
- `tag_el`: `code_font`, `t.text_secondary`, `truncate()`, `unselectable()`. Its label is `Message::CodeLanguage` and
  its description the name. Without a name it shows `<>` and has only the label, so it can still be found and pressed.
- `copy_el`: `icons::COPY`, or `icons::CHECK` if `s.is_copied(at)`, both from Lucide 1.96.0, in `t.text_secondary`, with
  the role `button`, `Message::CopyCode`, the hand, `t.hover` and `t.press`. In Read mode also `focusable(true)`,
  `press_on_return()` and `preserve_focus_on_press(true)`.
- `code_el` takes the row and the `Pictures`, and moves out of `row_el` into `item_el`. It, `diagram_el` (for the code
  it shows) and `source_el` of a row with `Role::CodeBlock` call `with_head_of`.
- `copy_code` finds the row in `s.items`, puts `\n` for `\r\n` and `\r`, and does nothing with an empty text. After
  `copy_then` answers `Ok`: `at`, `until = tx.clock() + 2.0`, `tx.wake_at(until)`, `tx.announce` with `Message::Copied`,
  politely. `is_over` is asked in `poll`, clears `at`, and says once that something changed. A block of another page is
  never the one that was copied, though the ids of a new page start again. `virtual_rows_version` stays: a new one costs
  the keys of all rows.
- **Texts:** `copy-code`: "Copy code", "Copiar el código", "Copier le code". `copied`: "Copied", "Copiado", "Copié".

**Tests:** `the_line_has_the_tag_and_the_icon` (the kinds of code in the spec, both themes, widths 900 and 360, 300
letters: the icon is inside the card, and the tag ends before it), `the_icon_copies_the_code` (` ```rust\nlet a;\n 
b\n``` ` gives `let a;\n  b`; also in an item and a quote, front matter with CRLF, and a diagram that failed; by click,
Enter and the space bar), `an_empty_block_copies_nothing` (the clipboard keeps `old`, no check mark),
`a_failed_copy_shows_nothing`, `the_check_mark_goes_after_two_seconds` (after it `rt.next_wake()` is `None` and
`rt.frame` draws nothing; a second block takes the mark and keeps it for its own 2 seconds),
`a_copy_is_announced`, `a_selection_leaves_the_line_out` (Select all, and drags from the tag, the icon and the text
above), `a_drawn_diagram_has_no_line`, `a_drawn_formula_has_no_line`,
`a_new_page_has_no_check_mark` (also when the clipboard answers after the page changed),
`a_screen_reader_hears_the_language_and_the_button`. **Guards:** `a_selection_stays_when_a_diagram_fails` and those like
it.

**Tests of today that change:** `nothing_moves` compares `rust` with `rusx`: the tags are taken as the same.
`a_cut_block_has_the_colors_of_read_mode` leaves the tags out.
`a_reason_above_the_view_does_not_move_the_text` scrolls further, by the height of the line. Edit mode has no line yet,
so `the_page_shows_no_syntax` and `a_block_is_where_read_mode_has_it` leave blocks of code out until task 3.

## Task 3: the line in Edit mode

**Commit:** `feat(ui): show the language of code and copy it in Edit mode`.
**Files:** new `crates/ui/src/page/code.rs` (`card` and `code` of `draw.rs`, moved) and `page/code/tests.rs`;
`page.rs`, `page/draw.rs`, `page/mouse.rs`, `copied.rs`, `view/code_head.rs`, `page/tests.rs`, `colors/tests/edit.rs`.

```rust
// page/mouse.rs
enum Under { /* … */ Tag(BlockId), Copy(BlockId), /** The rest of the line. */ Head(BlockId) }
struct Mouse { /* … */ /** The icon under the mouse. */ pub(super) icon: Option<BlockId> }
// page/code.rs
impl Page {
    pub(crate) fn code_text(&self, text: &str, id: BlockId) -> Option<String>;
    /// Where the code of a piece starts, behind the marks and the indent of its first line.
    pub(super) fn code_start(&self, text: &str, piece: usize) -> u32;
}
```

- Only a piece with `Place::Only` or `Place::First` has the line. Its tag is `tag_el`, or `active_el` with
  `code_font`, `single_line()`, `grow(1.0)` and the label `Message::CodeLanguage` if the caret is in
  `Where::Language` of the piece. Below it is always the field of the code, also with the caret in the tag. Code without
  a field then, so `content.is_empty()`, has an empty element one line high with `Under::Head`.
- The label has `Under::Tag`, the icon `Under::Copy`, the space between them `Under::Head`. The open field has none, so
  a press in it is one in text.
- `hover`: the hand over `Tag` and `Copy`. `icon` gives the tint; when the pointer leaves the layer
  (`on_hover_change`), it is `None`. After a scroll, `track_scroll` asks again what is under the mouse.
- `press`: `Copy` calls `copy_code`; `Tag` puts the caret behind the name, in `Where::Language`; both after
  `when_written`, with `mouse.press = None`, so a drag does nothing. `found`: all three are `code_start`, for drags
  and the right button too.
- `copy_code` takes `code_text` at once. Only for the block that text is composed in (`own_code`) it waits for
  `when_written` first. An edit can give the id of a block to another one, so the page counts its edits, and the check mark ends with the next one, as in Read mode.
- For screen readers the icon and the closed tag have `on_press`, which does the same.

**Tests:** `both_modes_have_the_same_line` (texts and places), `a_block_of_several_pieces_has_one_line`,
`a_click_on_the_icon_copies_all_pieces` (300 lines; caret, selection and focus stay),
`a_copy_takes_composed_text_along`, `the_hand_is_over_the_tag_and_the_icon`, `a_click_beside_the_tag_goes_to_the_code`
(`"On|e\n\n```rust\nlet a;\n```"` gives `|let a;`), `a_drag_from_the_line_selects_nothing` (from icon and tag),
`the_field_of_the_tag_is_in_the_line` (with 300 letters it is as high as before, the icon and the code do not move),
`a_right_click_on_the_line_opens_the_menu`, `select_all_leaves_the_line_out`,
`the_icon_copies_the_code_without_what_is_around_it` (in quotes and items, with CRLF, without a fence, empty),
`a_click_on_the_tag_puts_the_caret_behind_the_name` (also by a screen reader), `a_screen_reader_presses_the_icon`,
`a_drag_to_the_line_ends_at_the_start_of_the_code`, `what_is_typed_after_a_click_goes_into_the_tag`,
`a_piece_has_the_tag_of_its_fence`, `a_scroll_takes_the_hand_and_the_tint_from_the_icon`,
`an_edit_ends_the_check_mark_and_the_tint`.

**Tests of today that change:** `the_language_shows_only_with_the_caret_there` becomes the test of the field.
`the_page_shows_no_syntax` and `a_block_is_where_read_mode_has_it` have the code again. **Guard:** `moving_the_caret_moves_nothing`.

## Task 4: keys in the tag

**Commit:** `feat(ui): change the language of code in its tag`.
**Files:** new `crates/ui/src/page/tag.rs`, `page/tag/tests.rs`, `page/tag/escape_tests.rs`,
`page/tag/random_tests.rs`; `crates/ui/src/commands.rs`, `page.rs`, `page/keys.rs`,
`page/input.rs`, `page/cells.rs`, `page/code.rs`, `page/mouse.rs`, `page/held.rs`, `page/fence.rs`, `page/replaced.rs`,
`page/selected.rs`, `page/tests.rs`, `page/code/tests.rs`, `page/fence/tests.rs`, `page/fence/random_tests.rs`,
`page/keys/tests.rs`, `page/commands.rs`.

```rust
/// What the keys of the open tag bring back.
pub(super) struct Tag { /** What followed the fence when the tag was opened. */ before: Arc<str>,
    /** What follows the fence now. */ info: ByteRange }
impl Tag {
    /// The tag after `made`. `None` if that is not only for what follows the fence.
    pub(super) fn after(self, made: &Replacement) -> Option<Self>;
}
impl Page {
    pub(super) fn open_tag(&mut self, text: &str, id: BlockId);   // selects the name
    /// After each move and each edit.
    pub(super) fn see_tag(&mut self, text: &str);
    /// Does `change`, which changes only what is around blocks.
    pub(super) fn keep_tag(&mut self, doc: &mut Document, change: impl FnOnce(&mut Self, &mut Document));
    /// The piece whose tag is open, if its fence was not just typed.
    fn old_tag(&self, text: &str) -> Option<usize>;
    /// Handles a key in an open tag. Returns whether nothing is left to do.
    pub(super) fn tag_key(&mut self, doc: &mut Document, ev: &KeyEvent, is_all: bool) -> bool;
    /// What of `new` can take the place of `range` in the tag. `None` if nothing can.
    pub(super) fn fits_tag<'a>(&self, text: &str, range: ByteRange, new: &'a str) -> Option<&'a str>;
    /// The start of the code, if it has a line and `caret` is in `Where::Language` left of its text. Else `caret`.
    pub(super) fn past_fence(&self, text: &str, caret: u32) -> u32;
}
```

- `open_tag` takes the id of the block, as the press on the closed tag has it, which can wait for text that is being
  composed. The block can have another id then, so its fence is found again by its number. It moves here from `page/code.rs`.
- **What Escape brings back** has one rule: with `before` behind the fence, the document is as it was when the tag was
  opened. `Tag::after` keeps the tag through an edit that is all in `info`, and forgets it after any other.
  `see_tag` comes after each `see_line`, in `go_to`, `update_by`, `follow_caret` and `select`. It keeps the tag if
  what follows the fence with the caret is at `info`, and else makes one from the text of the field, or none away from
  a fence. So no fence, name or line is ever compared with an older one.
- **`keep_tag`** is for what changes only around blocks: `toggle_box`, Tab and Shift+Tab, and the commands for lists,
  quotes and numbers. If as many fences are above the caret and in the document as before, and the text of the field is
  the same, the new tag takes over `before` and what was selected.
- The commands for blocks look at the caret while it is in a tag, and not at the name selected there: what follows a
  fence is no text of its block.
- `Held` keeps the tag beside `fence`, and `restore` sets it after `set_fence`.
- **`old_tag`** is `None` with a selection over blocks, with `kept.above`, and with `is_on_new_fence`.
- **`tag_key`** comes in `take_key` right after `is_all` is known, before `Escape` ends a selection. In an old tag:

  | Key | What it does |
  |---|---|
  | Ctrl+A | `select` from the start of the field to its end |
  | Escape | Writes `before` behind the fence, if it differs, as a step `Other`. Then as below |
  | Enter, Shift+Enter, Tab | `press(Enter)` with nothing selected: the caret goes to the start of the code |
  | Shift+Tab | Nothing |
  | Backspace, also with Ctrl or Shift, at the start | Nothing, unless the fence is the last line of its block |

  A selection is deleted as in text. The step of Enter is a `LineBreak` in `recorded`, as in `take_key`, and ends the
  selection in it. After Escape the caret goes to the start of the code, behind the prefix of its line,
  and stays if the fence is the last line of its block. With a fence just typed and no selection over blocks, Escape
  alone is handled: the caret stays, or is behind `before` if that was written. Escape leaves nothing selected.
- **`write`** asks `fits_tag` first, for a deletion too. It takes the first line of `new`, and refuses it if that is
  empty and `new` is not, if what follows the fence would start with the character of the fence, or if it would have a
  backtick after a fence of backticks. Then `activate` shows what was there, and what was selected before is selected.
  What takes the place of a selection over blocks is written as before, without the check. `delete_selected`, as for Cut
  in the menu, goes through `write` for what is selected in one field.
- `go_back_to` of `page/cells.rs` goes back to the tag, so a new number of the item keeps the name selected in it.
- **`past_fence`** is used by `Page::new`, and by `restore` for a step without a place: with nothing selected, both ends
  that `select_source` gets are from it. A press on `Under::Tag` calls `open_tag`. The other presses
  of a double click there do nothing while the tag is open, so the name stays selected.

**Tests,** with `|` for the caret after a click on the tag, then the keys, `⎋` for Escape and `⌫` for Backspace. Each
also undoes all steps, which gives the first text, and ends with the focus in the page:

| Document, with the caret before the click | Keys | After |
|---|---|---|
| `a\|⏎⏎```rust {1,3}⏎x⏎```⏎` | `js` | ` ```js\| {1,3}⏎x ` |
| the same | `js`, then Enter, or Tab | ` ```js {1,3}⏎\|x ` |
| the same | `⌫` | ` ```\| {1,3}⏎x ` |
| the same | `js⎋`, then undo, undo | ` ```rust {1,3}⏎\|x `, ` ```js\| {1,3} `, ` ```rust\| {1,3} ` |
| `a\|⏎⏎```rust⏎x⏎```⏎` | `⌫⌫⌫` | ` ```\|⏎x ` |
| the same | Ctrl+A, `c` | ` ```c\|⏎x ` |
| `a\|⏎⏎```⏎x⏎```⏎` | ``a`b`` | ` ```ab\|⏎x ` |
| `a\|⏎⏎~~~⏎x⏎~~~⏎` | `~js~` | `~~~js~\|⏎x` |
| `a\|⏎⏎~~~rs⏎x⏎~~~⏎` | `~js` | `~~~js\|⏎x` |
| `a\|⏎⏎> ~~~  rs  ␍⏎> x␍⏎> ~~~␍⏎` | `~js~` | `> ~~~  ~js~\|  ␍⏎> x` |
| ` ```rust⏎ab\|c⏎```⏎ ` | `js`, then Enter; or `js⎋` | ` ```js⏎\|abc `; ` ```rust⏎\|abc ` |
| `a\|⏎⏎```rs` | Enter, `y` | ` ```rs⏎y\| ` |
| `a\|⏎⏎> ```rs⏎> ``` ` | Enter, `y` | `> ```rs⏎> y\|⏎> ``` ` |
| `a\|⏎⏎- ```rs⏎  x⏎  ```⏎` | Enter, `y` | `- ```rs⏎  y\|x` |

- `a_fence_just_typed`: ` ```rs⎋ ` gives ` ```| `, then `c`, Enter, `x` give ` ```c⏎x|⏎``` `. ` ``` ` before `rust⏎x`,
  then Escape gives ` ```|rust⏎x `. ` ````rs `, Home, `⌫⎋` give ` ```|rs `. `a⏎⏎```rs`, Ctrl+A, `⎋` keep it.
- `what_opens_a_tag`: a click, also a double one or with Shift; a paste that ends in a fence and Backspace from the row
  below, with nothing selected; an undo, with what was selected.
- `the_other_keys`: Home, End, the arrows, also at the ends; Shift with a key and a drag select; Shift+Tab, Backspace
  (also with Ctrl) at the start and Delete at the end do nothing. In the tag at the top of the page Shift with Left, Up
  or Home selects no further than its start.
- `an_item_above_code_has_the_keys`: an item left without text above its code gets Enter and what is typed.
- `escape_brings_back_the_right_name`: type in the second tag, click the first, undo, Escape: the first text. The same
  after `js⎋`, undo, undo, Escape. After a deletion that ends in another tag Escape changes nothing. ` ```rs `, Enter,
  undo, Escape give ` ```| `. After `js` and Quote, a list, other numbers or Tab, Escape gives
  the old name too, and the caret is at the start of the code. With the caret away and back on the line, or a fence
  that was text for a while, there is nothing to bring back. After `js` and Paragraph in the tag of `~~~a⏎```b⏎x⏎```⏎~~~`, Escape leaves
  `b`. So it does after Delete with a selection from behind the `x` of `> ```a⏎⏎> x```b⏎> 1` back into the tag of `a`.
  After `js` and a box checked above, Escape gives the old name.
- `where_a_page_opens`: from byte 0 of ` ```rust⏎x⏎``` ` and `-⏎  ```⏎  x` the caret goes before `x`; at bytes 3 and 7
  of the first it stays; also after a reload and an undo of a step of Source Edit. Delete with a selection from there
  that ends right before the fence of an empty block leaves that block.
- `a_paste_of_lines`: in an old tag `js⏎x` gives `js`, and `⏎x` nothing. After a fence just typed all lines are there.
- `a_selection_that_leaves_the_tag`: Shift+Down twice, then Enter, Tab, Escape and Ctrl+A do what they do in text. After
  `js`, a drag down and back, or Select all in the menu and Escape, the next Escape gives the old name.
- `an_input_method_in_the_tag`: composed text, a composed backtick; Escape while composing is for the input method.
- `saving_and_other_modes_keep_what_was_typed`.
- `only_the_name_changes`, and the same in random documents: for each fence of the corpus, `zz` typed after `open_tag`
  changes only the bytes of its name, or is in front without one. One undo or Escape gives the original bytes. Of the
  file of 20,000 lines, which repeats its blocks, only some fences are tried.
- `escape_gives_the_document_as_it_was_when_the_tag_opened`: random keys on and beside a line whose fence is taken apart
  and typed again, against a plain model that keeps the whole text from when a tag was opened. One undo takes Escape
  back. `what_changes_around_code_leaves_the_old_name`: a command around a random block of code.
- `leaving_the_tag_goes_to_the_start_of_the_code`: from each place in the code and each selection there, a click on the
  tag, a name, a command or Tab over all, then Enter, Tab or Escape.
- `a_command_for_blocks_takes_the_code_with_its_name_selected`: a quote and both lists keep the name selected.
- `keys_in_a_tag_change_only_what_follows_the_fence`: random keys, pastes and compositions in the tag of a random fence
  leave all else as it is, and as many pieces. Escape or the undos give the original bytes.

**Tests of today that change,** for a fence of the file: `a_fence_on_another_line_of_the_text_is_new`,
`a_fence_put_in_place_of_several_lines_is_new` and
`an_old_fence_put_right_after_a_key_that_moved_its_line_is_still_old` (Backspace at the start: get the short fence with
`change` of `page/tests.rs`, now `pub(super)`), `a_fence_that_was_plain_text_for_a_while_is_still_new` and
`a_key_that_leaves_the_caret_on_the_line_leaves_the_fence_as_new_or_old_as_it_was` (a backtick, Tab and Shift+Tab),
`shift_enter_over_a_selection_deletes_only_where_it_breaks` (its last case gives ` ```rust⏎|a `),
`a_drag_from_the_line_selects_nothing` (a drag from the tag selects the name), and `fence/random_tests.rs`, which clicks
tags too.

## Task 5: the command in place of the form

**Commit:** `feat(ui): open the tag from the menus in place of a form`.
**Files:** `crates/ui/src/commands.rs`, `form.rs`, `form/tests.rs`, `page/commands.rs`, `page/commands/tests.rs`,
`page/menu/tests.rs`, `page/fence/tests.rs`, `page/fence/random_tests.rs`, `undo/buttons.rs`, `dialog.rs`;
`crates/core/src/history.rs`.

- `Command::Language` runs `open_tag` for the first piece of the block in `on_return`, as Undo in the menu, takes the
  focus, and calls `reveal_page_caret`, which alone does not scroll in a piece in view. When it can be used stays.
- `About::Language`, `Form::for_language`, `Page::language`, `Page::set_language` and `StepKind::CodeLanguage` go.
  `Command::step` gives `StepKind::Other` for it, and nothing asks. `Message::CodeLanguage` stays.

**Tests:** `the_command_opens_the_tag` (from line 60 of a block and from its third piece, with its top out of view: the
tag is in view, its name is selected, `js` and Enter go to the start of the code), `the_command_is_greyed_without_a_fence`.
Tests of the form and of `set_language` go, or test typing in the tag. `a_reload_closes_the_form` keeps the link.

## Task 6: measures and documents

**Commit:** `docs: code has a line with its language and a button to copy`.
**Files:** `crates/ui/src/measure.rs` only if it needs it; `docs/performance.md`, both specs, this plan, the roadmap.

- Run `cargo run --release -p nagira-ui --example measure --features measure`, also with `--edit`, on the document of
  20,000 lines, before task 1 and now. The limits of [performance](../performance.md) hold. Write the numbers there.
- Look at both modes and themes on Windows: 100 %, 200 %, zoomed, narrow, a formula and a diagram that failed. A phone
  and a screen reader are left to a person, and the spec says so.
- **[Live preview editing](../specs/2026-12-22-live-preview-editing.md):** the tag shows the language; a link to the
  new spec says how it opens. Enter there goes to the start of the code.
- **[Code highlighting](../specs/2026-12-25-code-highlighting.md):** the language is typed in the tag; "Which language"
  links to the new rule, with its four odd cases; "no new text" is about colors; "Not now" loses name and button.
- The new spec gets "built" and its date, this plan "done", and the roadmap its line.
