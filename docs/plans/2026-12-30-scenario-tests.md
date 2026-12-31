# Plan: scenario tests of the whole app

Date: 2026-12-30. Spec: [scenario tests](../specs/2026-12-30-scenario-tests.md). Status: **done**
(2026-12-31). The pictures wait for the owner's approval, and macOS for its first run of CI.

**Goal:** small folders with a document, clicks and keys, and the expected file, which the app itself is tested with.

**How:** the test `scenarios` of `apps/desktop` starts the app for each run, without a window, and reads the saved file
and the element tree that Rune writes.

## Rules for every task

- One commit for each task, useful by itself, on the branch `scenario-tests` from the new `main`. Clean before it:
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`.
- `S` below is `cargo nextest run -p nagira-desktop --test scenarios`. It ends with `N passed` and nothing failed.
- **See each test fail.** For a check: the small tree in its test, which is cut from that of a real run. For a
  scenario: one byte of `after.md` changed for a moment, and the message has to name the scenario and show both files.
- A scenario that finds a fault of the app stays out until the fault is fixed, or is written so that it does not meet
  it. The fault gets an entry in [known issues](../known-issues.md). No expected file is made to fit a fault.
- A field or function comes with the task that reads it, since Clippy refuses unused ones in a test too.
- No new dependency. JSON is read with `rune::rune_json`, which `apps/desktop` has already.
- All fixtures are written byte for byte. `.gitattributes` keeps Git from changing line breaks.

## Files

| File | What it has | Task |
|---|---|---|
| `apps/desktop/tests/scenarios/main.rs` | The list of the scenarios, one test for each, and what is checked | 1, then all |
| `apps/desktop/tests/scenarios/run.rs` | Reads a folder, gives the steps their times, starts the app | 1, 2, 3 |
| `apps/desktop/tests/scenarios/screen.rs` | What is seen in a tree: code, overlaps, cut text | 6, 7 |
| `apps/desktop/tests/scenarios/pictures.rs` | Compares pictures, on one PC only | 12 |
| `tests/fixtures/scenarios/<name>/` | `before.md`, `after.md`, `scenario.json` | 1, 5, 6, 8 to 10 |
| `settled.rs` and others in `crates/ui/src/`, `apps/desktop/src/main.rs` | Whether the app has nothing left to do | 2 |

`tests/scenarios/main.rs` and not `tests/scenarios.rs`: Cargo would take the other files beside that for tests too.

## Task 1: one scenario from end to end

**Files:** `main.rs`, `run.rs`, `tests/fixtures/scenarios/text-typed/`.

```rust
// run.rs
pub struct Scenario { pub before: Vec<u8>, pub after: Vec<u8>, pub steps: Vec<Value> }
impl Scenario { pub fn read(name: &str) -> Self; }   // panics with the file and the fault, also for unknown fields
/// The saved file. Panics with stderr if the exit code is not 0 or no tree is there.
pub fn run(before: &[u8], steps: &[Value]) -> Vec<u8>;
fn timed(steps: &[Value]) -> (Vec<Value>, f64);      // the steps with their times, and when the last one ends
```

- **Times:** the first step at 0.5 s, each next one 0.25 s after the end of the one before. A letter takes 0.035 s, and
  a gesture the time that Rune gives it. `run` adds `{"type": "key", "name": "s", "cmd": true}` as the last step.
- **The process:** `<folder>/doc.md --script … --tree … --at <end + 3 s> --realtime`. After 60 s it is ended, and the
  test fails. Its stderr goes to a file, so that a full pipe cannot hold it. The folder is one of `test_folder`, from
  `crates/core/tests/common/folder.rs` by its path, as `main.rs` of the app has it.
- **Settings:** `theme = dark`, `accent = blue`, `language = en-US`, `web-images = off` in `Nagira/settings.txt` of a
  config folder in the same folder. `APPDATA`, `LOCALAPPDATA` and `XDG_CONFIG_HOME` name it. On a Mac `HOME` does, with
  `Library/Application Support` before `Nagira`. Linux keeps its `HOME`, for the cache of its fonts.
- `main.rs` begins with `#![cfg(debug_assertions)]`, with the reason: a release build would open a window.
- A macro `scenarios! { text_typed }` makes the test `text_typed`, which checks the folder `text-typed`.

**The scenario:** `# Title\n\nSome text.\n`, steps: tap `mode-edit`, tap `field-2`, key `End`, type ` Added`. Expected:
`# Title\n\nSome text. Added\n`.

**Tests:** `text_typed`: the saved file is `after`, else both are shown as text with escapes.
`every_folder_is_a_test`: the folders and the list are the same, and in each folder `before.md` and `after.md` differ.
`steps_get_times`: three steps, one with 4 letters, start at 0.5, 0.75 and 1.14 s.
`a_step_waits_for_the_end_of_a_gesture`, since the review of the branch: what is typed after a triple-click.

**Run** `S`: `3 passed`, in about 4 s. **Commit:** `test(desktop): run the app on a first scenario`

## Task 2: wait until the app is done

**Tried first:** `settle_ready` with a condition that is false for 1 s, `--settle` and `--tree-at` in a debug build. The
app waits at each time of `--tree-at`, and a step after it comes later. So `--realtime` is not needed.

**Files:** `crates/ui/src/settled.rs`, `lib.rs`, `io.rs`, `io/lines.rs`, `request.rs`, `diagrams.rs`, `images.rs`,
`colors.rs`, `math/cache.rs`, `apps/desktop/src/main.rs`, `run.rs`.

```rust
/// Whether nothing is under way: no file is read or written, nothing waits for that, and all that the page asked for is
/// drawn and loaded. A run without a window waits for it before it looks at the page.
pub fn is_settled(s: &State) -> bool;
```

- It asks whether no line of `Lines` is left, and **then** whether the `Inbox` is empty. In the other order, a job that
  ends between the two looks would be missed: it puts its result into the `Inbox` before its line ends.
- It asks too: the document is not saving and `save_again` is empty, `Request` is empty, `is_asking()` of formulas and
  diagrams and one like it of images is false, and no code is left for the next frame (`is_left` of `Colors`).
  `is_asking` and `is_empty` of `Request` are there for tests today. They move to the code and stay one function each.
- The watcher does not count. It only tells of files that others changed, and no scenario has any.
- `main.rs`: `.settle_ready(SETTLE_TIME, nagira_ui::is_settled)` with 10 s. Without `--settle` Rune never asks.
- `run.rs`: `--settle` instead of `--realtime`, a time one frame before each step in `--tree-at`, and 0.5 s at the end.

**Tests in `nagira-ui`:** `a_page_that_is_saved_is_settled`: false from the save until the write has arrived, with the
held jobs of the tests. `what_was_found_and_a_file_that_is_awaited_are_not_settled`, and
`the_lines_are_idle_only_when_the_last_one_has_ended` with real threads. `a_formula_that_is_drawn_is_settled`,
`a_diagram_…`, `an_image_…`: false while asked for. `code_that_is_left_is_not_settled`: false until the next frame has read it.

**Run** `S` 50 times: no failure, each under 1 s.
**Commit:** `feat(ui): tell headless runs when nothing is under way`

## Task 3: undo everything

**Files:** `run.rs`, `main.rs`.

- `scenario.json` can have `ends`, `"read"` or `"source"`. Without it the scenario ends in Edit mode.
- `run` returns `Run { saved, tree }`. The tree of the first run has to agree with `ends`: Edit mode has the key `page`,
  Source Edit `source`, and Read mode `doc` without either. Else the test fails.
- `pub fn undone(steps: &[Value], ends: Mode) -> Vec<Value>`: the steps, a save, a tap on `mode-edit` after Read mode,
  and one `z` with `cmd` for each step and each typed letter. `run` gives them their times and adds the last save.
- Every scenario runs twice now. The second has to give `before.md`.

**Tests:** `text_typed` has both. `undo_goes_past_every_step`: 2 steps with 3 letters give at least 5 undos.
`another_mode_at_the_end_fails`, on small trees.
**Run** `S`: `5 passed`. **Commit:** `test(desktop): undo every scenario to its first bytes`

## Task 4: no errors

**Files:** `run.rs`, `main.rs`.

- `Run` gets `log`, what was on stderr.
- `pub fn errors(log: &str) -> Vec<&str>`: all lines but those that begin with `rune: ` and those with
  `cannot replace yet`. A line with `--settle timed out` or `panicked` stays in it.

**Tests:** `a_warning_is_an_error`, with a line of each of the five kinds. Every scenario: `errors(&log)` is empty in
both runs. `a_missing_element_stops_the_run`: a tap on `nope` panics with `no element with key "nope"`.
**Run** `S`: `7 passed`. **Commit:** `test(desktop): let warnings of the app fail a scenario`

## Task 5: the first formulas

Only fixtures and names in the list. All begin with a tap on `mode-edit`.

| Scenario | Before | Steps | After |
|---|---|---|---|
| `formula-typed` | `Area: ⏎` | tap `field-1`, `End`, type `$x^2$ is` | `Area: $x^2$ is⏎` |
| `formula-fraction` | `$$⏎x⏎$$⏎` | tap `field-1`, `End`, type `/2` | `$$⏎\frac{x}{2}⏎$$⏎` |
| `formula-in-line` | `Before $a+b$ after⏎` | tap `field-1`, `Home`, 8 times `ArrowRight`, `Backspace`, `Enter`, `End`, type `+c` | `Before $a+b+c$ after⏎` |
| `formula-deleted` | `Before $a+b$ after⏎` | as before up to `Backspace`, then `Backspace` | `Before  after⏎` with two spaces |

**Run** `S`: `11 passed`. **Commit:** `test(desktop): add scenarios that edit formulas`

## Task 6: no code in Edit mode

**Files:** `screen.rs`, `run.rs` (`allow`), `main.rs`, the scenario `money`.

```rust
pub struct Seen<'a> { pub path: &'a str, pub text: &'a str }
pub fn seen(tree: &Value) -> Vec<Seen<'_>>;                      // panics if no text is seen, or one has no color
pub fn code(tree: &Value, allow: &[String]) -> Vec<String>;      // asked for only if the scenario ends in Edit mode
```

- The rules are those of the spec. The page, with the panel over it, is what is below the key `doc-area`.
- `code` panics if nothing that is seen is below `doc-area`: the toolbar has text too, so `seen` would not notice.
- A color ends in its alpha: `#00000000` is unseen. A text of size 0 is unseen too.
- `money`: `It costs ⏎`, tap `mode-edit`, tap `field-1`, `End`, type `$5-$10`, gives `It costs $5-$10⏎`, with
  `"allow": ["It costs $5-$10"]`.

**Tests** on small trees: `stars_and_dollars_are_code`, `the_unseen_text_of_a_formula_is_no_code` (alpha 0, size 0),
`code_in_a_code_block_is_left_out`, `a_diagram_as_code_is_code` (the tag `mermaid`, also with the caret in it),
`the_source_of_a_drawn_block_is_code` (a drawn `math` block has the role `code` too), `a_tree_without_text_fails`
(none at all, none below `doc-area`, one without a color), `an_allowed_text_that_is_not_there_fails`.
**Run** `S`: `19 passed`.
**Commit:** `test(desktop): find code that edit mode shows`

## Task 7: nothing overlaps or is cut off

**Files:** `screen.rs`, `main.rs`, `docs/known-issues.md`.

```rust
pub fn overlaps(tree: &Value) -> Vec<String>;   // both texts and the shared area
pub fn cut(tree: &Value) -> Vec<String>;        // seen texts with `textCut`, and Rune's warnings
```

- `seen` gives the icons too, and the ink of each, cut to what clips it. An icon has no `inkBounds`, so its `rect`
  counts. Some parts of a text have none either and are left out, but `overlaps` panics if no text has any. Rune ends
  `inkBounds` at the box of the text and warns only of what sticks out to the side, so the height is that of `textSize`.
- `cut` panics if the tree has no `warnings`.
- Left out: an element and what is in it (its path with `/` or `#` behind it), and two elements in different layers. A
  layer is a part of the path that ends in `-scrim` or begins with `page-float-`; the page is the one without.
- Rune also warns of the unseen TeX of an open formula, as in `formula-fraction`. A warning has the path of its element,
  so one of an unseen text is left out.
- **Known issue** with the next free number: at the first size of the window, 900 points, "Unsaved changes" in the
  toolbar of Edit mode has 45 points and ends in `…`, with `textCut`. No scenario meets it, since each ends saved.
  It stays as it is until documents open in tabs, where a dot in place of the close icon takes over from the text.

**Tests** on small trees: `two_texts_on_one_place_overlap`, `text_that_goes_past_its_box_overlaps`,
`a_link_is_a_part_of_its_text`, `a_dialog_covers_the_page`, `text_out_of_the_scrolled_part_is_not_seen`,
`cut_text_is_found`, `a_warning_of_unseen_text_is_left_out`. `a_tree_without_text_fails` gets a tree without ink and
one without `warnings`. `the_app_tells_of_icons_and_cut_text` runs the app, so that a new name in Rune turns no check
off, also for the tag of a block.
**Run** `S`: `27 passed`, with no change to a scenario.
**Commit:** `test(desktop): find text that overlaps or is cut off`

## Task 8: more formulas

| Scenario | Before | Steps after `mode-edit` | After |
|---|---|---|---|
| `formula-emptied` | `$$⏎x⏎$$⏎` | tap `field-1`, `End`, `Backspace`, type `%` | `$$⏎\%⏎$$⏎` |
| `formula-tex-line` | `$$⏎x⏎$$⏎` | tap `field-1`, `End`, type `+\alpha`; allow `x+\alpha` | `$$⏎x+\alpha⏎$$⏎` |
| `formula-in-cell` | a table `a`, `b` with `1`, `$y$` | tap `cell-1-1-0`, `End`, type ` $z^2$ x` | the cell is `1 $z^2$ x` |
| `chemistry` | `A ⏎` | tap `field-1`, `End`, type `$\ce{H2O}$` | `A $\ce{H2O}$⏎` |

**Run** `S`: `31 passed`. **Commit:** `test(desktop): add scenarios for odd formulas and chemistry`

## Task 9: signs and spaces

| Scenario, and the fault it came from | Before | Steps after `mode-edit` | After |
|---|---|---|---|
| `backslash` (`cf5054d`) | `A ⏎` | tap `field-1`, `End`, type `C:\*dir`; allow `A C:\*dir` | `A C:\\*dir⏎` |
| `escape-deleted` (`8ce655e`) | `a\*x**b**c⏎` | tap `field-1`, `Home`, 3 times `ArrowRight`, `Backspace`, `Delete`, `Backspace` | `ac⏎` |
| `space-before-break` (`36fee6d`) | `one  ⏎two⏎` | tap `field-1`, `Home` with `cmd`, since the tap lands between two lines, 3 times `ArrowRight`, type a space, 2 times `Backspace` | `on  ⏎two⏎` |
| `bold-with-bom` | a BOM, `# A⏎⏎` with LF, `make bold` with CRLF | tap `field-2`, `End`, 4 times `ArrowLeft` with `shift`, tap `bold` | `make **bold**`, the BOM and both line breaks as before |

**Run** `S`: `35 passed`. **Commit:** `test(desktop): add scenarios for signs, spaces and bold text`

## Task 10: lists, tables, code and tasks

| Scenario | Before | Steps | After |
|---|---|---|---|
| `list-with-crlf` | `- a`, `- b`, CRLF | `mode-edit`, tap `field-2`, `End`, `Enter`, type `c`, `Tab` | a third line `  - c`, CRLF |
| `pipe-in-cell` | a table `a`, `b` with `1`, `2` | `mode-edit`, tap `cell-1-1-0`, `End`, type `\|3`; allow `1\|3` | the cell is `1\\|3` |
| `text-above-table` | `text`, a blank line, a table | `mode-edit`, tap `field-1`, `End`, 4 times `Backspace`, type `new` | `new` above the same table |
| `code-fence` | `Text⏎` | `mode-edit`, tap `field-1`, `End`, `Enter`, type three backticks and `rust`, `Enter`, type `let a = 1;` | `Text⏎⏎`, then the lines ` ```rust `, `let a = 1;` and ` ``` ` |
| `task-box` | `- [ ] one`, `- [ ] two` | tap `12`, the box in Read mode; ends `read` | `- [x] two` |
| `blocks-replaced` | `one⏎⏎**two** three⏎` | `mode-edit`, tap `field-1`, `Home`, `End` with `shift` and `cmd`, type `x` | `x⏎` |

In this table `\|` stands for `|`, so the cell is written with one backslash. The key `12` is the byte
where the box begins, as `tasks.rs` makes it.

**Run** `S`: `41 passed`. **Commit:** `test(desktop): add scenarios for lists, tables, code and tasks`

## Task 11: the rule, and the other systems

**Files:** `docs/coding-rules.md`, `docs/architecture.md`, the roadmap, the status of the spec and of this plan.

1. **Linux:** `S` in WSL, all of it, without `DISPLAY` and `WAYLAND_DISPLAY`, as in CI. **macOS:** nobody can
   try it here, so the first run of CI after the push is the check: Home, End, `End` with `cmd`, and the config folder.
   A step that differs there is written with other keys, not left out for one system. `ci.yml` and `macos.yml` stay as
   they are: their `cargo test --workspace` has the test, and `--tree` needs no graphics driver.
2. **The rule** in "Testing" of the coding rules: "**Scenarios.** Each feature that a user sees comes with its
   scenarios in `tests/fixtures/scenarios/`, in the same change, and so does each fixed bug that clicks and keys can
   show. They run after every task, also when only another crate changed: `cargo nextest run -p nagira-desktop`. An
   expected file or an `allow` changes only on purpose, and the commit says why." The line on fast tests
   gets one exception: a scenario waits for the app, but for no fixed time.
3. `architecture.md`: the scenarios under "Tests" and in the folders.

**Commit:** `docs: ask for scenarios with every feature`

## Task 12: pictures on the owner's PC

**Files:** `pictures.rs`, `main.rs`, `run.rs` (`run_with_picture`, with `--snap`), `docs/coding-rules.md` (how to run
it, and that a picture too changes only on purpose).

- One test, `pictures`, with `#[ignore = "graphics cards draw differently: only on the PC with the approved pictures"]`.
  `NAGIRA_PICTURES` names the folder with `<name>.png`. Without it, or if it is no folder, the test fails and says so.
- The bytes of both files are compared. Six runs gave the same bytes, also from other folders. If one differs or is not
  there yet, the new one is written as `<name>.new.png` beside it, all others are still compared, and the test fails
  with the list. It never writes `<name>.png`: that is a copy made by hand, once the owner has seen both. A `.new.png`
  of an earlier run goes when the picture is as approved again.
- A picture is taken 1 s after the save and not 0.5 s, when the caret, which blinks, is away.

**Tests:** `a_changed_picture_is_kept_beside_the_approved_one`, `an_approved_picture_is_never_written` and
`approved_pictures_need_a_folder_that_is_there`, with small files and no app.
**Run** `NAGIRA_PICTURES=<folder> cargo test -p nagira-desktop --test scenarios pictures -- --ignored`: the first time
it fails with all 20 names, after the copy it passes, in about 5 s.
**Commit:** `test(desktop): compare pictures with approved ones`

## What could go wrong

- **Another font on Linux or macOS** makes text overlap or cut that is right on Windows. Then the app has a fault there,
  or the rule of 1 point is too strict: look at a picture before changing either.
- **The time grows with each scenario.** At 100 of them, about 1 min on one PC. Then two runs become one where nothing
  is lost by it.
- **A new version of Rune names something in the tree in another way.** Then the checks and
  `the_app_tells_of_icons_and_cut_text` fail, and the new name goes into `screen.rs`.
- **A new layer over the page** without `-scrim` or `page-float-` in its key fails with overlaps. It joins the rule.

## Not included

Files that other programs change while they are open, links to other files, several files at once, phones, and input
methods beyond what a script can compose.
