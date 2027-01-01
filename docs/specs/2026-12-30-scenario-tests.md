# Scenario tests of the whole app

Date: 2026-12-30. Status: **built** (2026-12-31). Plan:
[the plan](../plans/2026-12-30-scenario-tests.md). It comes before flowcharts are edited.

## Intent

The app itself opens a file, gets clicks and keys, and saves. Then a test looks at the file and at what is on the
screen. So what was tried by hand once is tried again after every change.

## What is approved

- **A scenario is a small folder:** a Markdown file, the clicks and keys, and the exact file that is expected.
- **After every scenario:** the saved file matches byte for byte. Undoing everything gives the original back. Edit mode
  shows no Markdown, Mermaid or TeX code, except where the scenario allows it. Nothing overlaps or is cut off. There are
  no errors and no crash.
- **It runs with `cargo test`,** so after every task, before every merge and in CI. A new feature adds its scenarios.
- **Pictures** are compared only on the owner's PC, since graphics cards draw differently. A changed picture is shown to
  the owner and never accepted by itself.
- **The first 15 to 20** come from tests by hand and from bugs that the owner found, those of formulas among the first.

**Not a goal:** real input methods, screen readers, how the app feels, and whether it looks good. Reviews stay.

## What was tried

With the debug build of `math-edit` of 2026-12-30 on Windows, always without a window.

| Question | Result |
|---|---|
| Does the element tree of `--tree` have the text on the screen? | Yes: `text`, its color, size, place and what of it has ink, for each element. No hook is needed. A drawn formula is the one character U+001A in its text |
| Is text in the tree always seen? | No. The TeX of an open formula has a color with alpha 0, and that of a formula on its own line has size 0. Both mean unseen |
| Can overlaps and cut text be told? | Yes. Rune sets `textCut`, and lists in `warnings` what sticks out to the side. Overlaps follow from `inkBounds`. With the rules below, the four files in `tests/fixtures/markdown`, in Read and Edit mode, gave no false alarm |
| Is a run always the same? | Files and pictures: yes, if the save had time. The tree: not in full. In `math.md`, one run in three had other rows **below** the window, also with `--realtime` |
| Does a save always end before the app does? | No. Windows can hold a file for a moment, and the app tries again for about a second. A run without a window does not wait: in 4 of about 90 runs that saved twice, the second save was lost, with 1.5 s of its own clock left. With 16 runs at once, in 67 of 96 |
| Does `--settle` help? | Yes, once the app names with `App::settle_ready` what to wait for. The clock of the run then stands still at each time of `--tree-at` and at the end. In over 800 runs that saved twice, up to 24 at once, no save was lost, though Windows held the file in some. Without it, 4 of 292 were lost. A run takes 0.3 s |
| Does `--realtime` help? | Yes. No save was lost in some 80 runs, nor in 96 with 24 at once, but each takes 3 to 5 s instead of 0.2 s |
| Undo everything? | One Ctrl+Z for each key and one more save gave the original bytes in all 20 first scenarios. More undos than steps do no harm. Read mode has no undo, so the mode has to be Edit first |
| How are errors seen? | A wrong script or element: exit code 2, a message and no output files. A file that cannot be read: exit code 0 and a `WARN` line on stderr. Rune's own lines there begin with `rune:` |
| Is a graphics card needed? | Not for `--tree` alone: Rune starts none (`gpu init 0.0 ms`). `--snap` needs one |
| Does a picture have every image? | Yes, also large ones, which a window gets a moment later than the page. Rune starts the graphics card for the one frame of the picture, after the wait of `--settle`, and hands it all images at once. Pictures of a page with formulas and images up to 4000 pixels wide, and those of all scenarios, had the same bytes in every run, up to 20 at once |
| Do old settings leak in? | Not with a config folder of its own. The mode that a file was last shown in is kept there too, so each run needs a new one |
| Do the first 20 scenarios work? | Yes, all, with every check below. Eight at a time took about 1 min with `--realtime` |

**Linux and macOS:** all scenarios run there in CI. In Source Edit, Home and End go to the start and the end of the
document on a Mac, so a scenario presses the arrow keys there.
The jobs of CI use no `--snap` today, only a comment in `main.rs` says that they could.

## How it works

**One process for each run,** started by an integration test of `apps/desktop` through `CARGO_BIN_EXE_nagira-desktop`.
The other way is to drive Rune's `Runtime` in the test, as the tests of `nagira-ui` do. It is faster, but leaves out
`main.rs`, the start, the real threads and the config folder, it can take no pictures, and a crash ends all tests. Those
tests stay for the parts. No new dependency is needed: Rune gives its JSON reader.

**The folder** `tests/fixtures/scenarios/<name>/` has:

- `before.md` and `after.md`, byte for byte.
- `scenario.json` with `about` (what it guards and where it came from), `steps` and, if needed, `allow` and `ends`, the
  mode at the end if that is not Edit. A step is an event of a Rune script without its time. The test gives the times,
  and adds the save at the end.

`before.md` and `after.md` differ. Else a scenario whose steps do nothing would pass.

**Two runs:** the first does the steps and saves, and everything is checked. The second does the same, then undoes all
and saves again. Each has a new folder with the settings in it: English, dark, a fixed accent, no images from the web.

**A run waits until the app has nothing left to do,** before each step and at the end. For that the app tells Rune when
files, formulas, diagrams, images and the colors of code are done. The clock of the run stands still meanwhile.

**Debug builds only.** A release build without `tooling` takes no script and would open a window, so the tests are not
in it.

## The checks

Only what is on the screen counts: text with a color, a size and opacity above 0, inside the window and inside every
element around it that clips. So a document has to fit into the window, and trees are never compared with each other.

**A check that finds nothing to look at fails.** The tree has to show the mode that the scenario ends in, and text
with a color and ink, in Edit mode also on the page. Else a new name in the app or in Rune would turn a check off
without a word.

**No code in Edit mode.** The texts of the page and of the panel over it are looked through. Code is a text that

- has `*`, `_`, `` ` ``, `~`, `$`, `\`, `^`, `{`, `}`, `|`, `](` or `![`, or a line that begins with `#`, `>`, `- ` or
  `+ `, or
- is in a code block with the tag `mermaid` or `math`.

The text of any other code block, and HTML, which shows as its source, is left out. A sign can be real text, as in
`$5-$10`. Then `allow` has the whole text of that element, so that nothing else passes along. An `allow` that nothing
needs fails too. Read mode is not checked: the tree has the source of its formulas there.

**Nothing overlaps.** The ink of two texts, or the box of an icon, shares at most 1 point. A part of an element is
not compared with that element, nor something in a dialog or panel with the page below it.

**Nothing is cut off:** no seen text has `textCut`, and Rune warns of nothing that is seen. A text that is
shortened with `…` on purpose has `textCut` too, so no scenario may end with one.

Rune measures an element before it is scaled. So it warns of a diagram that is shrunk to fit the page, whose full size is
wider. Such a warning does not count if the element is scaled and, as drawn, neither it nor anything in it goes more than
1 point past the sides of the element around it. Whether a chart is shrunk can depend on the fonts of the system.

**No errors:** exit code 0, and no line on stderr but Rune's own. Exceptions: a wait of `--settle` that ran out and a
panic that Rune caught are errors, and `cannot replace yet` is none, since it only says that Windows holds the file and
the app tries again.

## Pictures

A test that runs only when it is asked for draws the end of every scenario, and compares each picture byte for byte with
an approved one. Those are in a folder outside the repository, which `NAGIRA_PICTURES` names. How to run it is in the
[coding rules](../coding-rules.md#testing).

- **A picture that differs or is not approved yet** is kept as `<name>.new.png` beside `<name>.png`, the others are
  still compared, and the test fails with the list. No test writes an approved picture: once someone has looked at both,
  the new one takes its place by hand.
- **The caret is in the pictures.** It blinks, so these runs end at a time when it is there.

## What a scenario cannot show

- Fonts differ between systems, so a click on the middle of a text can land elsewhere. After it, Home or End puts the
  caret at a known place. Formulas have their own font.
- A menu of the system, a browser and the clipboard of the computer. No step may click a link to the web.
- What is out of the window, and what is seen only while a step runs.
- A color that is hard to read, or a wrong drawing with the right text. That is for the pictures and for people.

## Done when

- About 20 scenarios pass on Windows, Linux and macOS, and 50 runs in a row on Windows have no failure.
- Each check has been seen to fail, on a small tree made for it and with one wrong byte in a scenario.
- All scenarios together take under 15 s on the owner's PC.
