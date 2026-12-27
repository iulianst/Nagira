# Plan: shared random tests

Date: 2026-12-26. Status: **tasks 1 to 3 are done**, task 4 waits for the open branches. There is no spec: this is test
code, and nothing in the app changes.

**Why:** many faults were found by programs that make random documents and keys and that were thrown away afterwards.
The random tests in the repository each have a part of what is needed: `common::nested()` has no formulas, diagrams or
tables with short rows, and cannot put a certain block beside another. Each test compares the bytes outside an edit in
its own way, and five test modules of `nagira-ui` have an `Act` of their own.

**Goal:** a new random test needs only its own question. The shared parts are test modules, without a new crate and
without a new dependency. `crates/render` and `crates/ui` go on using `crates/markdown/tests/common/` by its path.

## Rules for every task

- One commit for each task, on the branch `random-tests`, with `cargo fmt --all --check`, clippy and all tests clean.
- No test gets weaker: at least the same checks and number of cases, and the same or more kinds of documents and keys.
  Where a test leaves out documents, the share that it checks is counted before and after, and does not fall. The tests
  as a whole take about as long as before (163 s for 1,463 tests on this computer).
- For each test that moves, the code that it guards is broken for a moment, and the test has to fail.
- A document that shows an old fault of the app gets an entry in [known issues](../known-issues.md), from number 140 on.
  Only that form is left out then, with a comment that names the issue. A small and safe fix is a commit of its own.
- A failure becomes a small document by itself. Its seed repeats it only until a generator changes, so the document
  becomes a fixed test, and no file with seeds is committed. `PROPTEST_CASES` gives more cases and `PROPTEST_RNG_SEED` a
  certain start. They replace the number in `with_cases` only inside `proptest!`, so each test uses that macro.
- Five other branches add tests and change old ones. This one changes no file that they change, but for places far from
  theirs. `common/mod.rs` keeps `nested`, `nested_with` and `files`, with the same types. After each task,
  `git merge-tree --write-tree <branch> random-tests` shows no conflict that it does not show with `main` too, but for
  the known issues.

## Task 1: documents and checks

`crates/markdown/tests/common/blocks.rs`, used as `common::blocks`, and in `nagira-ui` as `documents::blocks`.

```rust
pub enum Kind { Paragraph, Heading, Underlined, Rule, Definition, Fence, OpenFence, Drawn, Formula, Indented, Html,
                OpenHtml, Table, FrontMatter, List, Quote }
impl Kind { pub const ALL: [Self; 16];
            pub const fn forms(self) -> &'static [&'static str]; // the ways to write it
            pub fn any(self) -> impl Strategy<Value = String>; }
pub struct Around { pub first: &'static str, pub rest: &'static str } // what is before the first line, and the others
pub struct Neighbour { pub kind: Kind, pub form: &'static str, pub is_apart: bool, pub is_inside: bool }
pub struct Beside { pub text: String, pub block: ByteRange, pub above: Neighbour, pub below: Neighbour,
                    pub around: Around, pub ending: &'static str }
pub fn beside(block: impl Strategy<Value = String>) -> impl Strategy<Value = Beside>;
```

- `Drawn` is a fence with a diagram or formula, `Formula` is one between `$$`. HTML has all seven kinds of CommonMark.
  Each program uses only a part of these files, so they are under an `#[allow(dead_code, reason = "…")]`.
- `beside` takes the text of any block, such as a flowchart from the generator on `diagrams-edit`, in a fence. A test
  that has more than a text gets both with `prop_flat_map(|own| (Just(own.clone()), beside(Just(own.text()))))`. The
  line breaks in the text become those of the document. A test finds its block by the range, since a neighbour can be of
  the same kind. A block is never the first or last of such a document: `nested` has those.
- `nested` gets all forms, but not those of lists and quotes, which it makes itself, nor front matter, which is one only
  at the start of a document. It chooses the kind first and then the form, so HTML, which some tests leave out, does
  not come too often. Each old form still comes less often, so a test runs half as many cases more when it moves.
- **Before the commit**, all tests with `nested` run with many cases, also in `nagira-ui`, and on each open branch, in a
  worktree that is thrown away, with the files of this task that the branch does not change. What fails only there is
  written down for its merge.

`common/checks.rs` and `common/events.rs`. Each check gives `Result<(), String>`, with what is wrong:

```rust
pub fn only_changed(before: &str, after: &str, allowed: &[ByteRange]) -> Result<(), String>;
pub fn same_blocks_but(before: &str, after: &str, changed: Range<usize>) -> Result<(), String>;
pub fn no_new_breaks(before: &str, after: &str) -> Result<(), String>;
pub fn events(text: &str, left_out: &[&str]) -> Vec<String>;
pub fn reads_as(text: &str, wanted: &str, left_out: &[&str]) -> Result<(), String>;
```

- `only_changed`: each byte outside the ranges is there, in the same order.
- `same_blocks_but`: each block outside a range of pieces has its text, language, kind, quotes and items. The number of
  an item can differ. It does not see another sign of a marker, a blank line, a definition, or how many blocks the
  changed ones became. A test that needs these asks `only_changed` too, or keeps its own check.
- `no_new_breaks`: each line break after the edit was there before, so none became one of another kind.
- `events` gives the blocks that the parser reads, and each character with the marks around it, but for those in
  `left_out`, such as `Strong`. `reads_as` compares two documents by them. `nagira-ui` has no parser and cannot use it.

**Tests of the generator** (`crates/markdown/tests/generator.rs`). They count, with a fixed seed:
- Each form alone is read as its kind by the parser, and front matter, which that does not know, by `split`. A closed
  one ends before the next paragraph, an open one does not.
- In 15,000 documents of `beside` for each kind (10,000 can miss a pair by chance), every pair of kinds is there: above
  and below, with and without a blank line, in nothing, a quote, an item and both, in LF, CRLF and lone CR. The block
  and both others are read back from the text without the code that wrote them.
- For each `Around`, the parser finds three paragraphs with blank lines between them in its quotes and items.
- `nested` has each form of each kind outside of quotes and items, in either, and in both. A piece counts only if
  `split` finds its kind and its lines are those of the form, since a cut or joined block can be of another kind.
- Each check accepts what is fine, and finds a changed line ending, a moved line, joined blocks and another reading.

**Tests that move** (no open branch changes them): `format_random`, `link_random`, `block/random` and `keys`. They get
the shared checks, and drop one of their own only where the shared one finds all that it does. The first three also get
documents of `beside`. `format_random`, and `link_random` where the text of the link stays, use `reads_as` without the
marks of the command.

## Task 2: what a person does

`crates/ui/src/tests/acts.rs`:

```rust
pub(crate) enum Act { Press(KeyEvent), Paste(&'static str), Click([f32; 2]), Drag([f32; 2], [f32; 2]), Run(Command),
                      Compose { draft: &'static str, written: Option<&'static str> } }
pub(crate) fn make(rt: &mut Runtime<State>, act: &Act);
pub(crate) fn pressing(keys: Vec<Key>, shift: f64) -> impl Strategy<Value = Act>; // `shift`: how often it is held
pub(crate) fn pasting(texts: Vec<&'static str>) -> impl Strategy<Value = Act>;
pub(crate) fn composing(texts: Vec<&'static str>) -> impl Strategy<Value = Act>;
pub(crate) fn moving(area: [Range<f32>; 2]) -> impl Strategy<Value = Act>; // arrows, Home, End, clicks and drags
pub(crate) fn commands(of: Vec<Command>) -> impl Strategy<Value = Act>;
pub(crate) fn go(rt: &mut Runtime<State>, way: Way, has_button: bool);
pub(crate) struct First { text: String, caret: usize }
impl First { pub(crate) fn of(rt: &Runtime<State>) -> Self; // the caret of the page, or in Source Edit of the field
             pub(crate) fn note(&mut self, rt: &Runtime<State>); }
pub(crate) fn undo_all(rt: &mut Runtime<State>, first: First, has_button: bool) -> Result<(), TestCaseError>;
```

- Undo, redo, cut and select all are keys, which a test adds itself. It mixes the strategies by weight, and wraps `Act`
  in an enum of its own for another act, such as a language or a change of the mode.
- `make` waits until nothing moves, before a click and after each act, and fills in the form of a command. Points are
  those of the window, so `undo/random_tests` adds the corner of the editor to them.
- `go` presses once, and asks `has_focus` whether the shortcut goes to the text or to the window. The old one presses
  again when the number of steps is the same, but in Edit mode an undo that only closes a row does not change that.
- `note`, called before each act and by `undo_all`, takes the caret as it is as long as there is no step to undo.
  `undo_all` goes on until there is no step and no open row. An undo has to close a row that is not written
  (`has_open_row`) and take back no step, or without such a row take back one step. It also fails when the text or the
  caret is not the first one.
- **Tests that move:** `undo/random_tests` and `cells/random_tests`, with all keys and texts that they have. Both get
  pasted and composed text and drags, and so many acts more that each old one comes as often as before, also a letter
  typed in a cell without a selection. `cells/random_tests` ends with `undo_all`, and `undo/random_tests` uses it with
  the button. All other checks stay, also that an act without a step changes no text, which `undo_all` cannot see.
- **Tests of the acts:** each act does in a document what it says. `undo_all` fails with another first text or caret,
  and works with an open row and after a click below the text in Source Edit. In Edit mode without the keyboard in the
  text, `go` closes an open row and takes back no step.

## Task 3: folders of tests (known issue 99)

`pub fn test_folder(name: &str) -> PathBuf` in `crates/core/tests/common/folder.rs` makes a new and empty folder. A
private `TestFolder` deletes the folder when it is dropped, which is when the test ends.

- Each crate names the file once by its path, at its root above the first module of tests. In a `mod tests { … }` the
  path would start in `src/tests/`, which is not there. Windows finds the file even so, but Linux and macOS do not.
- The helpers of the tests return a path, and some 150 tests hold only that. So the thread that asks for a folder keeps
  its `TestFolder`, and drops it when it ends, also after a panic. Each test has its own thread, also with
  `--test-threads=1` and in nextest, and none asks in another one. No caller changes, not even on the open branches.
- `create_dir` makes the folder. Its name has the number of the process and a count, and if it is there, the next count
  is tried. So only a folder that this test made is ever deleted, and each case of a random test gets a new one. A test
  that is killed leaves its folder, and so does an error in deleting it: a panic there would end all tests.
- `config_folder` and the tests in `apps/desktop/src/main.rs`, `file_modes.rs`, `open_files.rs`, `settings.rs` and
  `tests/preferences.rs` need a folder that is not there, because the app makes it. They get a path inside the new one.
- The places are those of `git grep temp_dir`, but for `platform/src/file.rs`, which deletes its folder, and
  `platform/src/lib.rs` and one test in `images.rs`, which make none. `io.rs` and a test in
  `open_files.rs` are changed on `links`, and `page/whole_tests.rs` on two branches, so they stay for later, and issue
  99 says so.
- **Tests** (`crates/core/tests/folder.rs`): the folder is gone after its thread, also after a panic. One that was there
  before stays, and the same name gives another one. A run of all tests leaves only the folders of the places that wait.

## Task 4: after the merges, not now

- `between`, `delete_between`, `code_line_random` and `properties` get the shared checks. `code_line_random` and
  `flowchart_random` give their texts to `beside`. The first then looks for its code in the range of the block, not for
  the first code. `tex` stays as it is: it makes formulas and no documents.
- `whole_tests` and `selection_tests` get the shared acts. The ways to select in `selection_tests` stay there.
  `fence/random_tests` and `tag/random_tests` have them already.
- The seeds in `crates/ui/proptest-regressions/page/whole_tests.txt` repeat nothing: the test has other arguments since
  they were saved. The cases are in the comments beside them. Each one becomes a fixed test, then the file goes.
- The folders of issue 99 that are left, with those of the new tests on `links`. Then the issue goes.
