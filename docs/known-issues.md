# Known issues

Bugs and problems found outside the scope of the work in progress, to be fixed later. Remove an entry when
it's fixed (reference it in the fix commit).

Each entry has a number that stays with it. A new entry takes the next one, and the numbers of removed
entries are not used again.

Next number: 253

Entry format:

```markdown
## <number>. <short title>

- **Where:** file and line, or area
- **Severity:** critical / high / medium / low
- **Found:** YYYY-MM-DD
- **Problem:** what's wrong
- **Reproduce:** steps or a failing input
- **Suggested fix:** if known
```

## 1. Source Edit takes about 3 s to show a 20k-line document

- **Where:** `crates/ui/src/source.rs`, `source::editor` (one `text_input` over the whole document)
- **Severity:** high
- **Found:** 2026-12-21
- **Problem:** Source Edit lays out the whole document as one field. The spike of the single field
  (`spikes/live-preview`) takes 2.7 s to its first frame at 20,026 lines, and the field has no scroll
  viewport of its own. Read mode does not have this cost.
- **Reproduce:** open a 20,026-line Markdown file (the sample fixture repeated) in Source Edit. Measured
  headless with `cargo run -p block-fields-spike --release -- --measure <file>`, single-field line.
- **Suggested fix:** replace the single field with one field per block in a windowed scroll viewport, as
  measured in [docs/spikes/2026-12-21-block-fields.md](spikes/2026-12-21-block-fields.md). M3 builds these
  fields for Edit mode only; Source Edit can take them over after it
  ([spec](specs/2026-12-22-live-preview-editing.md)).

## 2. Rune does not cull off-screen `text_input`s when scrolling

- **Where:** upstream Rune at `5f6a44b`, `classify_replaced_input` in `rune-runtime`
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** Plain `text` children of a scroll column are culled: 5,798 of them scroll at about 2 ms a
  frame. The same count of `text_input`s costs 250 to 320 ms a frame while scrolling, even though only
  about 30 are on screen. The idle frame costs 0.3 ms, so the cost is in scrolling. The cost is in the
  input itself: a bare input with no overlay, no handlers and no label is as slow. For each input of the frame
  before, Rune goes through all the inputs of the new one. The upgrade of January 2027 did not change it: 271 ms
  before and 273 ms after.
- **Reproduce:** `block-fields-spike --measure` on a 20k-line document: the "bare text input per block"
  row against "plain text per block".
- **Suggested fix:** report upstream with the repro. Until fixed, Nagira mounts only the fields near the
  viewport (the window in `spikes/block-fields`).

## 3. RaTeX draws `\tag` inline instead of as an equation number

- **Where:** upstream `ratex-layout` 0.1.16
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** the number of `\tag{1}` stands beside the formula, as `x (1)`, and not at the edge of the page.
- **Reproduce:** `$$x \tag{1}$$` in Read mode.
- **Suggested fix:** report upstream first. Until fixed, Nagira's pre-processing can move `\tag{n}` into the
  `gather`/`aligned` equation-number form before layout (an inline `\tag` in display math only).

## 4. FindWindowW misses a window whose title matches exactly

- **Where:** window-capture tooling (throwaway PowerShell scripts), Win32 `user32`
- **Severity:** low
- **Found:** 2026-12-20
- **Problem:** `FindWindowW(null, title)` returned NULL although a visible top-level window on the same
  desktop had exactly that title (checked code point by code point). .NET's `Process.MainWindowTitle`
  and `MainWindowHandle` see the same window without trouble. Cause unidentified.
- **Reproduce:** run `nagira-desktop.exe` with a file argument; call `FindWindowW` with the title it
  shows; NULL comes back.
- **Suggested fix:** capture scripts should take the handle from .NET `Process.MainWindowHandle` (or
  `EnumWindows`) instead of `FindWindowW`. The viewer itself is unaffected.

## 5. Android spike counter read 2 before any tap

- **Where:** `apps/android/src/lib.rs` (spike view), Rune's Android host (`dev.rune.RuneView`)
- **Severity:** low
- **Found:** 2026-12-21
- **Problem:** on the first launch after `adb install`, the emulator (API 35, x86_64) showed "Taps: 2" with no
  tap sent. A force-stop and relaunch showed "Taps: 0", and two real `adb shell input tap` gave 1 and 2. Not
  reproduced since. The cause is not known; it may be an event from the install or launch sequence.
- **Reproduce:** install the APK on a fresh emulator with `adb install -r`, launch it with `am start`, and read
  the counter before tapping.
- **Suggested fix:** capture `logcat -s Rune` and the touch events from the first launch to find the source.

## 7. Some parsing, startup reads and file checks run on the UI thread

- **Where:** `crates/ui/src/lib.rs` (`startup`, `set_mode`), `crates/ui/src/files.rs` (`State::restore`)
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** documents are read, parsed and written on a worker thread, but these are not: the reads at
  startup, which happen before the window opens and so delay it; parsing the text when leaving Source
  Edit, about 30 ms for 20,000 lines in a release build; and the first Read frame, about 250 ms at that
  size, which virtualized scrolling (M2) is meant to remove.
- **Reproduce:** open a file of 20,000 lines or more and leave Source Edit, or start with the file list on
  a slow network folder.
- **Suggested fix:** parse on the worker when leaving Source Edit, and open the window before reading the
  files at startup.

## 8. Settings and open files are not saved on Android and iOS

- **Where:** `crates/platform/src/lib.rs`, `config_dir`
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** the config folder is looked up from `APPDATA`, `HOME` or `XDG_CONFIG_HOME`. Android and iOS
  have no such variables set for the app, so `config_dir` returns `None`: the theme and accent choices and
  the list of open files last only until the app closes.
- **Reproduce:** on Android or iOS, pick a theme and open a file, close the app and open it again.
- **Suggested fix:** take the app's data folder from the platform (the Android app files directory, the iOS
  Application Support folder) and pass it in from the platform glue, instead of reading environment
  variables.

## 13. A save can still lose an access list on macOS, or the owner on Windows

- **Where:** `crates/platform/src/file.rs`, `carry_over` and `rename_over`
- **Severity:** low
- **Found:** 2026-12-22
- **Problem:** a save puts a new file in place of the old one and passes on what it can. On macOS an access
  control list is not an extended attribute, so it is not copied. On Windows the new file keeps the old
  access rules but belongs to the user who saved. Neither has been tried.
- **Reproduce:** on macOS, `chmod +a "everyone allow read" doc.md`, edit and save, then `ls -le`. On
  Windows, save a file owned by another account and check its owner.
- **Suggested fix:** copy the list with `acl_get_file` and `acl_set_file` on macOS; on Windows rewrite in
  place when the owner is not the current user.

## 14. The Android app crashes at launch on a Galaxy S8

- **Where:** the pinned Rune commit, its Vulkan renderer on Android (`crates/rune-gpu`)
- **Severity:** high
- **Found:** 2026-12-22
- **Problem:** on a Galaxy S8 (Mali-G71, Android 9) the app never shows its window: `libGLES_mali.so`
  dereferences null on a thread the driver starts while Rune sets up Vulkan. The emulator does not show it.
  Tried with patched copies of Rune on the phone:
  - Without the background GPU setup at launch, the same crash comes from the setup for the window.
  - Without Vulkan, the app stays up on Rune's CPU renderer. This Rune commit has no OpenGL renderer: its
    OpenGL fallback ends in "Vulkan loader unavailable".
  - With the unpatched Rune and `App::cpu_first(CpuFirst::Only)`, the app starts, draws and takes taps.
- **Cause, as far as traced (2026-12-22):** the driver's shader compiler crashes inside
  `vkCreateGraphicsPipelines`. The phone offers Vulkan 1.0.97.
  - The first pipeline to fail is one variant of `uber_vulkan.spv` (86212 bytes; the fourth of the five of that
    size). It passes `spirv-val` for Vulkan 1.1.
  - With its fragment function emptied that pipeline builds; with its vertex function emptied it still crashes.
    Inlining its functions or running `spirv-opt -O` does not help.
  - With the fragment emptied, a second crash follows in the same driver on the `rune-windfoil-w` thread, so
    more than one shader is affected.
  - Rune ships SPIR-V 1.3, which Vulkan 1.0 does not allow. This is not the cause: relabelled as 1.0 the shader
    passes `spirv-val` for Vulkan 1.0 and still crashes the driver.
  - Not checked: Rune's pipeline state and other Vulkan calls under the Khronos validation layer.
- **Reproduce:** `rune android build -p nagira-android --abi arm64-v8a --release`, install on the phone, launch,
  then `adb logcat -b crash`.
- **For now:** the Android app draws on the CPU on the Exynos 8895 only (`nagira_platform::gpu_crashes`). The
  viewer, the settings dialog, text selection and the file panel stayed up that way on the phone. Another chip
  with the same fault would still crash until it is added to the list.
- **Suggested fix:** report the crash to Rune with the phone's details, and drop the list once it is fixed.

## 15. A drawn idle frame misses its budget on a phone

- **Where:** `crates/ui`, measured with `nagira_ui::measure`
- **Severity:** low
- **Found:** 2026-12-22
- **Problem:** on a Galaxy S8 a drawn idle frame takes 1.37 to 1.40 ms at p95 with the 20k-line document; the
  budget is 1 ms. The median is 0.32 to 0.35 ms.
- **Reproduce:** see [performance.md](performance.md), "Android phone".
- **Suggested fix:** profile the slow idle frames on the phone before changing anything.

## 17. The mode menu does not open on Android

- **Where:** the pinned Rune commit, `crates/rune/src/platform/android/page.rs` (popup menus)
- **Severity:** low
- **Found:** 2026-12-22
- **Problem:** Rune on Android shows only the text toolbar (Copy and the like). Any other popup menu is not
  shown, so tapping the mode button does nothing.
- **Reproduce:** on the Android app, tap the book icon.
- **Suggested fix:** show the modes in a dialog the viewer draws itself on phones, before editing comes to them.

## 18. Scrolling on a Galaxy S8 is below the screen's rate

- **Where:** `apps/android`, CPU rendering on this chip
- **Severity:** medium
- **Found:** 2026-12-22
- **Problem:** with the 20k-line document, frames reach the 60 Hz screen at 30 to 60 per second while scrolling.
- **Reproduce:** see [performance.md](performance.md), "Scrolling on the phone".
- **Suggested fix:** try by hand first; then profile the CPU painter, or use the GPU once known issue 14 is fixed.

## 19. Links are barely readable in the light theme on the Android emulator

- **Where:** `crates/ui`, the link colour taken from the system accent
- **Severity:** medium
- **Found:** 2026-12-22
- **Problem:** on the Android 15 emulator in the light theme, link text is a very pale blue on an almost white
  page. The likely cause is that the system accent is used as it comes; this has not been checked.
- **Reproduce:** run the Android app on the emulator in light mode and scroll to a link.
- **Suggested fix:** darken or lighten the accent until it contrasts with the page, or use the app's own colour
  when it does not.

## 21. The text fields of the document have no name for a screen reader

- **Where:** `crates/ui/src/source.rs` and `crates/ui/src/page/draw.rs` (Source Edit and Edit mode)
- **Severity:** medium
- **Found:** 2026-12-23
- **Problem:** a screen reader reads the field without saying what it is. Debug builds of Rune print a warning
  about it.
- **Reproduce:** run a debug build, choose Source Edit and read what it prints.
- **Suggested fix:** give the fields a label with a translated name. In Edit mode each block is a field, so the
  label should not be read again for each one.

## 22. In Edit mode, text typed again right below open code in an item goes into the code

- **Where:** `Page::place_of` in `crates/ui/src/page.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** code in an item without a closing fence can have a line outside of the item right below. When all
  the text of that line is deleted, the empty line is part of the code, and so is what is typed there.
- **Reproduce:** open the lines `` - ``` ``, `  a` and `b` in Edit mode, delete the `b` and type `c`: the `c` is
  in the code. The same with `> b` in place of `b`, after Enter twice before the `b`: the row above the quote is in the
  code too.
- **Suggested fix:** remember that the line was outside of the code until the caret moves, as `Kept` does for
  the first text of an item, and put a blank line without the indent before the text.

## 23. In Edit mode, text typed again on a line with four spaces before it becomes code

- **Where:** `insert_on_row` in `crates/markdown/src/edit.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** a paragraph can start with four spaces right below a table in a list. Its text, typed again after
  all of it was deleted, gets a blank line above it, and then four spaces make it code.
  Enter below the table puts a blank line above that paragraph too.
- **Reproduce:** put `    b` right below a table in an item of an item, delete the `b` in Edit mode and type `c`.
- **Suggested fix:** leave out the indent of the row when it has four spaces or more.

## 24. In Edit mode, indented code that starts with a line of only `>` can join the text typed above it

- **Where:** `is_blank` in `crates/markdown/src/edit.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** a line with only spaces and `>` is taken for a blank line of a quote, also when it is code. Enter in
  the block right above then adds no blank line, and the code is read as more of the new text.
  Text typed below a document that ends in raw HTML with such a line goes into the HTML for the same reason.
- **Reproduce:** open the lines `> # a` and `    >` in Edit mode, press Enter after the `a` and type `b`.
- **Suggested fix:** ask the pieces whether the line is code before taking it for a blank one.

## 25. In Edit mode, an underlined heading typed again in a quote can take in a numbered line below it

- **Where:** `emptied` in `crates/markdown/src/edit.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** the underline of a heading keeps its text apart from the line below. When all the text is deleted the
  underline goes too, and a numbered line right below the quote that does not start with 1 then joins what is typed.
  An empty item written as only `-` there makes what is typed a heading again.
- **Reproduce:** open the lines `> a`, `> > b`, `> > ---` and `123. c` in Edit mode, delete the `b` and type `d`.
- **Suggested fix:** put a blank line below the emptied heading, as is done for a heading in an item.

## 26. In Edit mode, deleting the only struck letter of a line can leave its marks

- **Where:** `delete` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** in an item that starts with a quote, a line of the item after the quote kept the `~~` on both sides of
  the deleted letter. The line then starts with `~~~~`, which begins a code block, so the text after it shows as code.
- **Reproduce:** delete the `d` in the lines `-`, ``  > `a``, ``> b` `` and ``  ~~d~~ `code` ``.
- **Suggested fix:** leave the marks out of such a deletion, as is done in a paragraph without that quote.

## 27. In Edit mode, text typed after a table with uneven indents can go astray

- **Where:** `new_row` in `crates/markdown/src/edit/enter.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** a row of what looks like one table can have less indent than the item it is in, which ends the item. A
  row opened above it then does not get the text that is typed: it changes how the lines below are read.
- **Reproduce:** put the caret after the second row of a table in nested items in a quote, where the third row is
  indented less, press Enter and type.
- **Suggested fix:** check the blocks after the edit, as `indent_item` does.

## 28. The system's own undo gestures do nothing on iOS

- **Where:** `perform_edit_action_impl` in Rune, `crates/rune-runtime/src/runtime/input/field_menu/edit_action.rs`
- **Severity:** low, there is no iOS app yet
- **Found:** 2026-12-23
- **Problem:** shaking the phone, a three-finger swipe and Undo in the edit menu ask the field for its own history.
  Nagira keeps that empty, because the document has the history, so nothing is undone. The text is not harmed. Read in
  the source, not tried on a phone. The keys and the buttons work through the document.
- **Suggested fix:** ask Rune for a hook that gives these actions to the app, or handle them in the iOS shell.

## 29. Composing text right after the first letter of a new script in long code can crash the app

- **Where:** Rune, `old_mid_end - before` in `crates/rune-text/src/paragraphs/fallback_retain.rs`, line 775
- **Severity:** medium: the app closes, but it takes three inputs within one frame
- **Found:** 2026-12-23
- **Problem:** in a code block of about 40 lines, a letter of a script that is not in the document yet, such as `א`,
  then an `a`, and the start of a composition, all before the next frame, make Rune subtract past zero. With a frame
  between them nothing happens.
- **Reproduce:** in Edit mode, in a headless test, send those two keys and a `Preedit` to a code block of 40 lines
  without a frame between them.
- **Suggested fix:** report it to Rune, and take the fix with the next update of the pinned commit.

## 30. Two key bindings of Source Edit on macOS are probably never used

- **Where:** `editor_key` in `crates/ui/src/source.rs`, the cases `o` and `y`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** `control_binding_on` in the pinned Rune answers for `a b e f p n d h k` only, so the code for Ctrl+O
  (open a line) and Ctrl+Y (put back killed text) does not run. The keys then reach Rune's own field, which drops the
  `\r` of killed text with a CRLF. Read in the source, not tried on a Mac.
- **Suggested fix:** on a Mac, see what the two keys do in a CRLF file; then read the keys here directly, or remove the
  two cases.

## 31. Text typed after an HTML comment that is never closed, in a quote at the end, joins the comment

- **Where:** `Page::has_row_after` in `crates/ui/src/page.rs`, and `insert_on_row` for `Where::End`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-23
- **Problem:** the row after the last block is offered because the end of the quote ends the HTML in it. But when the
  file ends with a `> ` line, the text is written on that line, which is still in the quote and so in the comment.
- **Reproduce:** in Edit mode, open `> <!-- a\n> `, click below the last block and type `a`. The random test
  `random_keys_and_clicks_keep_the_page_and_the_document_together` finds it about once in some hundred cases.
- **Suggested fix:** write that text as `row_below` does, which goes out of the quote for such HTML.

## 32. In Edit mode, more of an item becomes code when the text on the line below its marker is deleted

- **Where:** `emptied` in `crates/markdown/src/edit.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** an item can have its text on the line below its marker. Without that text the line is blank, and a
  blank line below a bare marker ends the item. What comes after it in the item is then read as a block of its own,
  and with four spaces before it as code. Its bytes stay as they are, and typing in the empty item brings it back.
  Enter at the end of the first text of an item does the same to what is below a blank line in it: that goes with the
  new item, which is empty. In a task, the box is a part of the text below it then, which shows it as text.
- **Reproduce:** open the lines `123.`, `     a`, an empty one and `     > b` in Edit mode and delete the `a`.
- **Suggested fix:** take the line of the text out too, and keep it in `Above` as the blank line below is.

## 33. In Edit mode, text in a nested item can become code when all before that item in the outer one is deleted

- **Where:** `Marker::after_marker` in `crates/markdown/src/edit/levels.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** the nested item then starts on the line of the outer marker, and the spaces before its marker come
  after it. With more than four there, or before code, they would change what the text is, so they go, and the text of
  the item starts further left. A paragraph below in that item with some more indent of its own is then far enough to
  the right to be code.
- **Reproduce:** a nested item with three spaces before its marker and two after it, and a second paragraph with two
  more spaces than it needs; select from the start of the outer item to the start of the nested one and delete.
- **Suggested fix:** take the same number of columns from the other lines of the nested item.

## 34. In Edit mode, Tab can take an indented block below a list into the list

- **Where:** `shows_the_same` in `crates/markdown/src/edit/lists.rs`
- **Severity:** low: the text and its type stay, and an undo takes it back
- **Found:** 2026-12-23
- **Problem:** a block below a list can have some spaces before it. When an item above it moves and gets narrower, those
  spaces can be enough for the block to be in the item. The check after the move compares what the blocks show, not
  how deep they are.
- **Reproduce:** open the lines `- - a`, `-   b`, an empty one and two spaces with `p` in Edit mode, and press Tab on
  the `b`.
- **Suggested fix:** compare the levels too, for the blocks outside of the items that move, and do not move the item if
  they change.

## 35. The toolbar, the file panel and the dialogs ignore the text size of the system

- **Where:** `crates/ui/src/style.rs` and the views that use it
- **Severity:** medium for people who set a larger text
- **Found:** 2026-12-23
- **Problem:** the sizes there are fixed, and nothing reads `Cx::system_text_scale`. The document has its own zoom.
- **Reproduce:** in the settings of Windows, set Accessibility > Text size to 200 % and open the app.
- **Suggested fix:** multiply the text sizes of the window's own parts by the scale, and let their heights follow.

## 36. In Read mode, a second quick click on a task box does nothing

- **Where:** `crates/ui/src/tasks.rs`
- **Severity:** low
- **Found:** 2026-12-23
- **Problem:** two clicks on the same box within the system's double-click time check it, and do not clear it again.
  The second one selects the box as a word does. The boxes are links in the text of their row, and Rune follows a
  link only on the first click of a run.
- **Reproduce:** in Read mode, double-click the box of a task.
- **Suggested fix:** draw the box as an element of its own beside the text, as Edit mode does, if it can stay part of
  what is copied.

## 37. In Edit mode, Tab over several selected lines of one code block indents only one of them

- **Where:** `Page::press` in `crates/ui/src/page/keys.rs`, `indent_code` in `crates/markdown/src/edit/lists.rs`
- **Severity:** low: an undo takes it back
- **Found:** 2026-12-23
- **Problem:** with a selection inside one code block, Tab and Shift+Tab change only the line with the caret, and the
  selection ends. In a list, all that is selected moves and stays selected.
- **Reproduce:** open a code block with the lines `a` and `b` in Edit mode, select both and press Tab.
- **Suggested fix:** indent every line that the selection touches as one edit, and move the selection with it.

## 38. In Edit mode, lines pasted into a heading take its closing `#`s and marks along

- **Where:** `Paragraph::insert_lines` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-23
- **Problem:** only the first pasted line stays in the heading. The closing `#`s come after the last one, where they are
  text and show. The marks around the place also end there, so bold text or a link is cut in two and its marks show.
- **Reproduce:** open `## a ##` or `# **a** b` in Edit mode, put the caret after the `a` and paste two lines.
- **Suggested fix:** end the marks and the heading after the first line and start the marks again, as Enter does.

## 39. In Edit mode, a line break pasted at the end of bold text keeps the marks from ending there

- **Where:** `Paragraph::plain` in `crates/markdown/src/edit/paragraph/ways.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-23
- **Problem:** pasted text that ends with a line break goes in before the closing marks, and marks right after a line
  break cannot close anything. They show as text then, also those of italic and struck text.
- **Reproduce:** open `**a** b` in Edit mode, put the caret after the `a` and paste a word with a line break after it.
- **Suggested fix:** put a line break at the end of the pasted text after the closing marks, as Shift+Enter does.

## 40. In Edit mode, text typed over a selection from an empty line of indented code goes out of the code

- **Where:** `Own::of` in `crates/markdown/src/edit/delete_between/own.rs`, `insert_on_row` in
  `crates/markdown/src/edit.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-24
- **Problem:** when all below an empty line of indented code goes, that line is in no block, and the edit does not say
  that it was in the code. The text typed there is a paragraph without an indent. In an item it ends the item, and with
  a wide marker what was below in the item can be read as code.
- **Reproduce:** open `-     code`, an empty line, `      more`, an empty line and `  c` in Edit mode, select from the
  empty line of the code to the end of the `c` and type a letter.
- **Suggested fix:** keep `Kept::is_in_block` for such a line, and give the line its indent when it gets text.

## 41. In Edit mode, text in an item with a wide marker can become code when its first text is deleted

- **Where:** `emptied` in `crates/markdown/src/edit.rs`
- **Severity:** low: no text is lost, and typing in the empty item brings it back
- **Found:** 2026-12-24
- **Problem:** the text of an item starts after all the spaces behind its marker, but without that text only one of them
  counts. What is below in the item is then further in than it was, and with one to three more spaces than it needs that
  can be enough for code. An item in it becomes code in the same way.
  Code by indent that comes up to the marker, when all before it goes, takes the same spaces along.
- **Reproduce:** open the lines `-   a`, an empty one and `       b` in Edit mode, select the `a` and press Delete. Or
  select from the `p` to the start of the code in `-   p`, an empty line and `        x`, and press Delete.
- **Suggested fix:** take the spaces that do not count out of the lines below too, and keep them in `Above`.

## 42. In Edit mode, a line break pasted above an indented line of a paragraph makes code of that line

- **Where:** `Paragraph::insert_lines` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-24
- **Problem:** the spaces before a line in a paragraph do not count, but the pasted line break and the one after it
  are a blank line, and after that four spaces are code.
- **Reproduce:** open the lines `a` and `     b` in Edit mode, put the caret after the `a` and paste a word with a line
  break after it.
- **Suggested fix:** leave the pasted line break out when the text after it already starts on a line of its own.

## 43. In Edit mode, deleting from an item's first text into code with an indented fence can end the item early

- **Where:** `Cut::code_of_last` in `crates/markdown/src/edit/delete_between.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-24
- **Problem:** the fence comes right after the marker, and the spaces before it are then the gap of that marker. The
  item is wider with them, so a paragraph further down that had just enough indent is no longer in it. Behind a marker
  with a wide gap, there can be five spaces then, and the fence is code by indent.
- **Reproduce:** open the lines `1. a`, an empty one, `    ~~~`, `    code`, `    ~~~`, an empty one and `   more` in
  Edit mode, select from the `a` to the start of the code and press Delete. `more` is below the list.
- **Suggested fix:** take the indent of the fence off all lines of its code, as an indented code block after a marker
  already gets another indent.

## 44. In Edit mode, a few buttons can be pressed but do nothing

- **Where:** `block_state` in `crates/markdown/src/edit/block.rs` and `Page::state_in_row` in
  `crates/ui/src/page/commands.rs`
- **Severity:** low: the document stays as it was
- **Found:** 2026-12-24
- **Problem:** whether a command would harm the blocks around it is only found when it is made, because that reads them
  again. Of 12,312 commands on the blocks of the test documents, 18 do nothing with their button enabled: a list right
  above indented code, which would be in the item then, and code of link definitions or of an item with a tab. So do the
  block commands in an empty row with four or more spaces, and "Restart numbering" in an item on the line below a `- >`.
- **Reproduce:** open a paragraph, an empty line and `    code` in Edit mode, put the caret in the paragraph and choose
  "Bulleted list".
- **Suggested fix:** make the command on a copy of the blocks around the caret when only one is selected, or say why
  nothing happened.

## 45. In Edit mode, what is typed in the link form is lost when the file changes on disk

- **Where:** `raise` in `crates/ui/src/edits.rs`
- **Severity:** low: the address has to be typed again
- **Found:** 2026-12-24
- **Problem:** when a document with unsaved changes changes on disk, the question about it takes the place of the form.
  The form does not come back when the document is kept.
- **Reproduce:** change a document in Edit mode, open the link form and type an address, save the same file in another
  editor and choose to keep yours.
- **Suggested fix:** put the form behind the question, as an error is, and close it only on a reload.

## 46. In Edit mode, a selection made with Shift and a key can be wrong after an undo

- **Where:** `crates/ui/src/page/keys.rs` or `Page::select` in `crates/ui/src/page/selected.rs`; not found yet
- **Severity:** low: only a selection is wrong
- **Found:** 2026-12-24
- **Problem:** with the caret at the end of a word, after a command over that word was undone and made again,
  Ctrl+Shift+Right selected back to the start of the word. A command over that selection and an undo then left nothing
  selected. In plain text the same steps work. The same test once saw a `[` that was selected with Shift+End and
  deleted come back with an undo, but not selected.
- **Reproduce:** only seen in a long run of the random test `commands_and_edits_go_with_each_other`, with the lines
  `123. * ***` and `       *aж*b> *a* q`: bold over `*aж*b` from its end to its start, undo, redo and undo, the
  same with the caret after the `b`, then Ctrl+Shift+Right.
- **Suggested fix:** replay these steps through `make_and_check` in `crates/ui/src/page/selection_tests.rs`, and compare
  the selection of the field with that of the page after each.

## 48. Some text in SVG images differs from what a browser draws

- **Where:** Rune's `rune-svg` crate (`src/text`)
- **Severity:** low: most badges and diagrams look right
- **Found:** 2026-12-24
- **Problem:** Rune draws each piece of text with one font, so letters which that font does not have, such as Chinese
  ones or emoji in Arial, show as boxes. It leaves out the short CSS form `font: 12px Arial`, fonts that
  are inside the SVG, `textLength`, and line breaks in `foreignObject`. An SVG that uses both `sans-serif` and
  `monospace` gets one font for both.
- **Reproduce:** show an SVG with `<text y="20" font-family="Arial">漢字</text>`.
- **Suggested fix:** report it to Rune. For the missing letters, Nagira could also look for a font that has them and
  hand it over as the first one.

## 49. In Edit mode, a table of many hundred rows is slow to type in

- **Where:** `Drawn::table` in `crates/ui/src/page/draw.rs`, and Rune's layout of a grid
- **Severity:** medium, only for very large tables
- **Found:** 2026-12-24
- **Problem:** each key lays out all of the table again, because its columns are as wide as their widest cell. A key
  takes about 2 ms in a table of 20 rows and 5 columns, 15 ms in one of 200 rows and 195 ms in one of 1,000 rows, where
  it was 251 ms before and 314 ms after the upgrade of Rune of January 2027. Nine tenths of that are in Rune, and two
  thirds are the loop over all fields of issue 2. Leaving out the cells that did not change (`rune::memo`) saves only a
  quarter.
- **Reproduce:** type in a table of 1,000 rows in Edit mode. Source Edit is not affected.
- **Suggested fix:** keep the widths of the columns while the caret is in the table, and make each of its rows a row of
  the page, so that only those in view are laid out.

## 50. In Edit mode, text in an empty item can take in the code below it

- **Where:** `insert_first` in `crates/markdown/src/edit.rs` and `Page::new_table` in
  `crates/ui/src/page/commands/table.rs`
- **Severity:** low: only for indented code right below an empty item, and no bytes of it change
- **Found:** 2026-12-24
- **Problem:** an empty item ends at the first blank line, so indented code after it is a block of its own. Once the
  item has text or a table, that code is read as a paragraph in the item.
- **Reproduce:** open `- `, an empty line and `    code` in Edit mode, put the caret in the item and type `x`, or choose
  "Insert table".
- **Suggested fix:** compare the blocks below before and after, and grey "Insert table" when they would change. For typed
  text, decide what should happen first.

## 51. In Edit mode, text typed below HTML that ends in a line of only `>` can join the HTML

- **Where:** `insert_on_row` in `crates/markdown/src/edit`, for the row after the last block
- **Severity:** low: the text is saved where it was typed, but it is shown as part of the HTML
- **Found:** 2026-12-24, by the random test `random_keys_and_clicks_keep_the_page_and_the_document_together`
- **Problem:** `</div>` without a `>` before it ends a quote, so the HTML is only in the item around the quote. A line
  `>` below it is then text of the HTML and not a blank line of the quote. The row below takes it for one, and writes
  `>` and the text after it, which goes on with the HTML.
- **Reproduce:** open these lines in Edit mode, click below the last block and type `a`: `- > b`, `  >`, `  > <div>`,
  `  </div>` and `  > `.
- **Suggested fix:** write the line break and the start of the row for the levels that the HTML is in, and not from the
  last line.

## 52. In Edit mode, deleting from the start of code in an inner quote can take the next line into that quote

- **Where:** `delete_between` in `crates/markdown/src/edit/delete_between.rs`
- **Severity:** low: only for indented code that is deleted from its start up to the end of a block outside the quote
- **Found:** 2026-12-24, by the random test `deleting_keeps_all_the_rest`
- **Problem:** the code is left empty, so its line goes, and with it the line break before the next block. What is below
  then follows the `> >` of the code and is in the inner quote, when it was in the outer one.
- **Reproduce:** open these lines in Edit mode, select from the start of `code` to the end of `a`, and press Delete:
  `> >     code`, an empty line, `a`, and `>x`. That gives `> > x`.
  The same comes with one quote in an item, from the start of its code to the end of a heading in it: with `- a`,
  `  >     code`, `  > Title`, `  > ===` and `  b`, the `b` can go into the quote.
- **Suggested fix:** keep the line break when the block below has other levels than the line that is left.

## 53. In Edit mode, only dashes typed in the header of a table in an item can make another table

- **Where:** `CellSpot::stands` in `crates/markdown/src/edit/cell.rs`, and `with_columns` in
  `crates/markdown/src/edit/table.rs`
- **Severity:** low: it needs a line with as many cells right above the item, and no text is lost
- **Found:** 2026-12-24
- **Problem:** `- |-|` is read as the dashes of a table whose header is the line above. So the item and its table are gone
  from the page. Markdown has no other way to write such a header.
- **Reproduce:** open the lines `x | y`, `- |a|` and `  |-|` in Edit mode, and type `-` in place of `a`. The same
  comes with `:-`.
- **Suggested fix:** none is good. To refuse the dash would also keep `-5` from being typed there.

## 54. In Edit mode, text typed between two lines of `---` at the start of a file can become front matter

- **Where:** `insert` in `crates/markdown/src/edit.rs` and `CellSpot::written` in `crates/markdown/src/edit/cell.rs`
- **Severity:** low: it needs a file that starts with a line across the page and has another one, and no text is lost
- **Found:** 2026-12-25
- **Problem:** `---`, `a: b` and `---` at the start of a file are front matter. So text such as `a: b` that is typed or
  pasted between the two lines leaves the page with all that is there. A `---` typed in code further down does the same
  if the file starts with `---` and a key. Changes on a diagram are refused then (`Fenced::write`).
- **Reproduce:** open the lines `---`, `a` and `---` in Edit mode, and paste `a: b` over `a`.
- **Suggested fix:** for a table, give the header a `|` at both ends then. A paragraph has no such form without a
  backslash.

## 56. In Edit mode, text typed below a paragraph in an inner quote can join the paragraph

- **Where:** `insert_on_row` in `crates/markdown/src/edit.rs`, for the row after the last block
- **Severity:** low: no text is lost, but it is shown as part of the paragraph
- **Found:** 2026-12-25, by the random test `random_keys_and_clicks_keep_the_page_and_the_document_together`
- **Problem:** the last line of the file is `> `, below a paragraph in a quote within that quote. The text is written on
  that line. Markdown takes a line with fewer `>` than the paragraph above it for the next line of that paragraph.
- **Reproduce:** put the caret in the row below the last block of the lines `> x`, `> > ![d](y)  ` and `> ` in Edit mode,
  and type `a`. The image and the `a` are one paragraph then.
- **Suggested fix:** keep a blank line of the outer quote between the two.

## 57. A line that a diagram has wrong is left out without a word

- **Where:** Rune's `rune-mermaid` crate (`src/parser.rs`), and `draw` in `crates/ui/src/diagrams/engine.rs`
- **Severity:** low: the rest is drawn, and Source Edit shows the line
- **Found:** 2026-12-24
- **Problem:** the engine leaves out a line that it cannot read, and does not say so. The drawing looks complete, but
  what the line says is missing. Mermaid shows an error instead. In Edit mode a note under a flowchart tells how many
  lines are not shown, and leads to the first. Read mode and the other types of diagrams still say nothing.
- **Reproduce:** open a closed `mermaid` fence with the lines `flowchart TD`, `A[One] --> B[Two]` and
  `this is not a line` in Read mode. The two boxes are drawn, and nothing tells of the last line.
- **Suggested fix:** show the lines that the engine left out under the drawing, like the reason why a diagram is not
  drawn. Since the last upgrade Rune can name them (`rune_mermaid::skipped_statements`).

## 58. Inline code in the labels of a diagram has no tint behind it

- **Where:** Rune's `rune-mermaid` crate (`src/canvas/svg.rs`)
- **Severity:** low: the code is still in the monospaced font
- **Found:** 2026-12-24
- **Problem:** the engine's own drawing has a tint behind inline code in a label, but the SVG that it writes does not.
  Nagira reads the SVG, so it cannot draw the tint.
- **Reproduce:** open a closed `mermaid` fence with the lines `graph LR` and ``A["call `run` now"]`` in Read mode, and
  compare `run` with inline code in a paragraph.
- **Suggested fix:** ask Rune to write the tint into the SVG, as a shape that `crates/ui/src/diagrams/picture.rs` reads
  already.

## 59. In Read mode, a long formula in a table can be smaller than it has to be

- **Where:** `table_grid` and `cell_el` in `crates/ui/src/view/items.rs`
- **Severity:** low: the formula is all there, and the zoom makes it larger
- **Found:** 2026-12-25
- **Problem:** a formula in a cell is made smaller to fit an equal share of the width for each column. The columns are not
  equally wide, so a long formula beside short cells is smaller than the room there is. Images in tables use the same
  share.
- **Reproduce:** in Read mode, open a table with four columns, the digits `1`, `2` and `3` in three cells, and
  `$x+x+x+x+x+x+x+x+x+x+x+x+x+x$` in the last.
- **Suggested fix:** measure the texts of the table first, and give each column the room that it gets on the page.

## 61. In Read mode, End can stop before the end of a document with diagrams or images

- **Where:** the heights of rows that were not shown yet, in `crates/ui/src/view.rs`
- **Severity:** low: End again, or the wheel, reaches the end
- **Found:** 2026-12-25
- **Problem:** End goes to the end as it is known then. The diagrams and images there are drawn after it and are taller
  than the room they had. What is at the top of the window stays where it is, so the end moves down, out of view.
- **Reproduce:** open `tests/fixtures/markdown/diagrams.md` in Read mode and press End once.
- **Suggested fix:** as long as nobody scrolls after End, stay at the end when what is above it grows.

## 62. The sign of a root is too short for tall content

- **Where:** upstream `ratex-layout` 0.1.16
- **Severity:** medium: such a root looks wrong, though all of its content is there
- **Found:** 2026-12-24
- **Problem:** the sign grows to about two and a half lines and no further. Over a matrix of three rows or more it ends
  beside the second one.
- **Reproduce:** `$$\sqrt{\begin{matrix}a\\b\\c\\d\end{matrix}}$$` in Read mode.
- **Suggested fix:** report upstream. KaTeX puts the sign together from pieces when it has to be taller.

## 63. Some letters in a formula are not drawn, or never bold

- **Where:** `crates/ui/src/math/engine/borrowed.rs`
- **Severity:** low: the source shows in place of the formula
- **Found:** 2026-12-24
- **Problem:** letters that the KaTeX fonts lack come from the fonts of the system, one by one. So a formula with Arabic,
  Hebrew, Hindi, Thai or emoji in it is not drawn. The others are upright and not bold, also in a `\textbf`, since the
  engine does not say which style they have.
- **Reproduce:** `$\text{שלום}$` and `$\textbf{și}$` in Read mode.
- **Suggested fix:** report the style upstream (`layout_symbol` in `ratex-layout`). For the scripts, let Rune shape the
  whole text.

## 64. `multline` is drawn with all lines centred

- **Where:** upstream `ratex-layout` 0.1.16
- **Severity:** low
- **Found:** 2026-12-24
- **Problem:** in LaTeX the first line of a `multline` stands at the left and the last one at the right.
- **Reproduce:** `$$\begin{multline} a + b \\ + c \end{multline}$$` in Read mode.
- **Suggested fix:** report upstream.

## 65. On a screen at 100 %, formulas are a little softer than the text around them

- **Where:** the pictures of formulas in `crates/ui/src/math`
- **Severity:** low: on a screen at 150 % or more, and zoomed in, they are sharp
- **Found:** 2026-12-25
- **Problem:** a picture has two pixels for each one of such a screen and is made smaller when it is drawn, and its place
  need not be a whole pixel. So thin lines can be spread over two pixels.
- **Reproduce:** open `tests/fixtures/markdown/math.md` on a screen at 100 %.
- **Suggested fix:** draw one pixel for each of the screen, and move the picture to a whole pixel. Rune would have to say
  where in a line of text the picture goes.

## 66. A full stop or comma after a formula can go to the next line alone

- **Where:** formulas and images in a text, which Rune breaks lines around
- **Severity:** low
- **Found:** 2026-12-25
- **Problem:** Rune allows a line break on both sides of a picture in a text. If only the sign after it does not fit, the
  sign goes to the next line without the formula. A word would take it along.
- **Reproduce:** make the window as wide that a line ends right after a formula with a full stop.
- **Suggested fix:** ask Rune for the rule of Unicode, which has no break before such a sign.

## 67. In Edit mode, a space or an Enter beside an indent can take text into the block above it

- **Where:** `insert` in `crates/markdown/src/edit.rs`, and `crates/markdown/src/edit/enter.rs`
- **Severity:** low: only for text that stands left of its item, or that has a tab beside the caret
- **Found:** 2026-12-25
- **Problem:** Markdown takes some of the blanks at the start of a line for a part of the block around it. Two cases do
  not make up for that. A space before text that stands left of its item takes the text into the item. A paragraph that
  is cut before a tab makes code of the text behind it.
- **Reproduce:** in Edit mode, type a space before `w` in `0.   ~~~` and `    w`. Press Enter before the tab in `> > y`,
  a tab, `x`.
- **Suggested fix:** refuse the space that moves the text, and take away the tab.

## 69. In Edit mode, several lines pasted behind inline code or a link go into it

- **Where:** `insert_lines` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** medium: the text is there, but it is code, or part of the link
- **Found:** 2026-12-25
- **Problem:** text that is typed at the end of inline code or of a link goes behind it. Text with a line break that is
  pasted there goes into it.
- **Reproduce:** open `` `c` `` in Edit mode and paste the two lines `p` and `q` at its end. The file has `` `cp ``
  and `` q` ``, and not `` `c`p `` and `q`.
- **Suggested fix:** choose the place by `code_and_link_for` and `formats_for`, as for text without a line break.

## 70. In Edit mode, a space at the end of bold text before a hard line break shows the stars

- **Where:** `insert` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low: the next letter makes it bold again
- **Found:** 2026-12-25
- **Problem:** a space at the end of bold text is written behind the marks, where Markdown needs it. Before a line break
  that is made of two spaces it goes within them, and `**z **` is not bold.
- **Reproduce:** open `**z**` with two spaces at its end and a second line `x` in Edit mode, and type a space behind `z`.
- **Suggested fix:** write it behind the marks here too, or keep it back until a letter follows.

## 71. Some lines of a flowchart are read differently than by Mermaid

- **Where:** `rune-mermaid`, which draws the diagrams
- **Severity:** low: the usual ways to write a flowchart are read alike
- **Found:** 2026-12-25
- **Problem:** `A&B` without spaces is one box in Mermaid and two here. A box that is named in two subgraphs is in the
  first of them here, and in the one that ends first in Mermaid. `style X` for a box that does not exist makes one in
  Mermaid's drawing and none here, and so does `style A,B`, which is a style for both here. When B is deleted in Edit
  mode, `style A` is left, and A has the color in Mermaid too. After `direction LR` or `accTitle:` Mermaid does not read
  the rest of the line.
  `A---oB` ends at the box `B` with a round head in Mermaid, and at the box `oB` here. The text of
  `A -- no--> B` is `n` there. An edit beside such a letter can leave a chart that Mermaid refuses. Behind an arrow
  named `e1`, all of `e1@{ label: "L" } & A` is a setting of that arrow here, and Mermaid also reads the box `A`. An
  empty subgraph `t` that a chain in the subgraph `s` names is in `s` for Mermaid, and here only if its lines are
  there. With a blank behind it, as in `subgraph s `, Mermaid takes the name only for a title.
- **Reproduce:** open a flowchart with the line `A&B --> C`, and compare it with the same one on mermaid.live.
- **Suggested fix:** report it to Rune.

## 73. An image from a site with an umlaut in its name is not loaded

- **Where:** `encoded` in `crates/core/src/images.rs`
- **Severity:** low: such sites are rare, and most write their name without it
- **Found:** 2026-12-25, by reading the code
- **Problem:** the name of the site is encoded like the rest of the address, so `münchen.de` becomes `m%C3%BCnchen.de`.
  Leaving it as it is would not help: the downloader takes only ASCII there.
- **Reproduce:** switch on images from the web and open a document with an image from such a site.
- **Suggested fix:** write the name in its `xn--` form, which takes a new dependency. Links have no such problem: the
  browser does it.

## 75. A test of the letters in formulas fails when chemistry is not built

- **Where:** `letters_of_other_fonts_are_drawn` in `crates/ui/src/math/engine/borrowed/tests.rs`
- **Severity:** low: only a test, and only with the feature `math` without `mhchem`
- **Found:** 2026-12-26
- **Problem:** one of its formulas is `\ce{ș}`, which only the feature `mhchem` can read.
- **Reproduce:** `cargo nextest run -p nagira-ui --features math letters_of_other_fonts_are_drawn`
- **Suggested fix:** draw that formula only with `mhchem`.

## 76. `what_is_done_with_a_selection_changes_nothing_else` rarely fails on HTML in a quote

- **Where:** the random test in `crates/ui/src/page/selection_tests.rs`, and `hard_break` in
  `crates/markdown/src/edit/enter.rs`
- **Severity:** low: a new line of HTML in a quote can be another block than the test expects
- **Found:** 2026-12-26
- **Problem:** with other seeds than those of the suite, Shift+Enter in HTML that is in a quote now and then gives other
  blocks than before. It was not looked into further.
- **Reproduce:** run the test with some ten thousand cases.
- **Suggested fix:** find the smallest document first. The cause can be the same as in issue 51.

## 77. Blank lines of fenced code in an item are read with the indent of the item

- **Where:** upstream `rune-markdown`
- **Severity:** low: only blanks at the end of a line are more than they should be, and the file is not changed
- **Found:** 2026-12-26
- **Problem:** a blank line of the code that has the indent of the item keeps these spaces in what the parser gives. The
  other lines lose them, and CommonMark takes them from blank lines too.
- **Reproduce:** read the lines `` - ``` ``, `  a`, one of two spaces, `  b` and ```   ``` ```. The code has two spaces
  between the `a` and the `b`.
- **Suggested fix:** report upstream.

## 78. In Edit mode, deleting the only letter of struck text can leave a `~~~~` that starts code

- **Where:** `Paragraph::delete` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low: it needs a paragraph in an item with a line that stands left of the item, and an undo takes it back
- **Found:** 2026-12-26, by the random test `keys_keep_the_text_of_a_nested_document` with 100,000 cases
- **Problem:** the marks of struck text go with its last letter. In such a paragraph they stay, and at the start of a line
  they are a fence. What is below is code then.
- **Reproduce:** open `` - > `a ``, `` > b` `` and `` > ~~d~~ `code` `` in Edit mode, the last one with two spaces before
  it, and delete the `d`.
- **Suggested fix:** none yet. Find out first why the marks stay.

## 79. In Edit mode, lines pasted in place of the text of an indented line of code repeat its indent

- **Where:** `insert_on_row` in `crates/markdown/src/edit.rs`
- **Severity:** low: only spaces are more than they should be, and an undo takes them back
- **Found:** 2026-12-26
- **Problem:** without its text, the last line of code by indent is in no block. Each line that is pasted there starts
  with all that is on it, so also with the spaces that the line has more than the code. Right behind the marker of an
  item it is the other way round: the lines get only the indent of the item.
- **Reproduce:** open the lines `    a` and `      b` in Edit mode, delete the `b` and paste `x` and `y` on two lines.
  The `y` is two spaces further in than it should be.
- **Suggested fix:** start the lines with the prefix of the code above or below (`Piece::prefix`).

## 80. In Edit mode, an item right below text can make a heading of it when its code goes

- **Where:** `delete` and `enter` for code in `crates/markdown/src/edit.rs` and `crates/markdown/src/edit/enter.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-26
- **Problem:** a `-` with nothing behind it right below text underlines it. For an item with a paragraph, a blank line
  goes above the marker when the text goes (`Spot::line_above_empty`), but not for one with code by indent.
- **Reproduce:** open the lines `p` and `-     x` in Edit mode and delete the `x`.
- **Suggested fix:** use `line_above_empty` for code too.

## 81. Code by indent below a table in an item can be copied as one block with the text above it

- **Where:** `source_between` in `crates/markdown/src/edit/between.rs`
- **Severity:** low: it needs a line of text that is not indented enough for its item
- **Found:** 2026-12-26, by the random test `whole_blocks_read_the_same` with 60,000 cases
- **Problem:** such a line has four spaces in the document and is no code there. Copied without the table above it, it
  is.
- **Reproduce:** make the item `123. ` with a table of three lines, then `    code` right below it, an empty line and
  `      more`. Copy the last two blocks and paste them into an empty document.
- **Suggested fix:** take the spaces before the first line of a paragraph off when it is copied.

## 82. In Edit mode, a quote with uneven spaces can move into the item above it when its first text goes

- **Where:** `delete_between` in `crates/markdown/src/edit/delete_between.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-26
- **Problem:** a later line of a quote can have more spaces before its `>` than the first one. When all above that line
  goes, the quote starts with it, and right below an item two spaces are enough to be in that item.
- **Reproduce:** open `- i`, an empty line, `> p`, `>`, `  >     x` and `>     x` in Edit mode, select from the start of
  the `p` to the start of the first `x` and press Delete.
- **Suggested fix:** start the line that comes first with the markers of the first line of the quote.

## 84. In Edit mode, code with few spaces can move into the item above when the rule between them goes

- **Where:** `delete_between` in `crates/markdown/src/edit/delete_between.rs`
- **Severity:** medium: the last fence of the code opens another block then, and an undo takes it back
- **Found:** 2026-12-26
- **Problem:** the opening fence can have the spaces of the item while the lines below it have none. The rule above it
  keeps it out of the item. Without the rule, the fence is in the item, and the first line of the code ends both.
- **Reproduce:** open `- a`, an empty line, `***`, an empty line, `  ~~~`, `x` and `~~~` in Edit mode and delete the
  rule.
- **Suggested fix:** take the spaces before the fence off, as is done for a paragraph.

## 85. In Edit mode, a fence mark typed or deleted at the start of the language breaks the code block

- **Where:** the field of the language in `crates/ui/src/page/input.rs`, and `delete` in `crates/markdown/src/edit`
- **Severity:** medium: the closing fence no longer fits, so the text below becomes code, and an undo takes it back
- **Found:** 2026-12-26
- **Problem:** Backspace before the first letter of the language deletes a mark of the fence, and a mark that is typed
  there makes only the opening fence longer.
- **Reproduce:** open code with the language `rust` in Edit mode, put the caret before the `r` and type a backtick.
- **Suggested fix:** change both fences, or take neither key there.

## 87. In Edit mode, a deleted block with a tab as its indent in an item can take the blocks below out of the item

- **Where:** `text_start` in `crates/markdown/src/edit/join.rs` and `Own::of` in `crates/markdown/src/edit/delete_between/own.rs`
- **Severity:** medium: a fence right below loses its tab and is open then, so the text after it becomes code. An undo
  takes it back.
- **Found:** 2026-12-26
- **Problem:** the item needs only a part of the tab. `text_start` leaves such a tab out, so the empty row that stays for
  the text typed next is at the left edge, outside the item. What is below follows it.
- **Reproduce:** open `- a`, an empty line, and two `math` blocks right below each other, each of their lines with a tab
  before it. Delete the first one. A rule in place of the first block does the same.
- **Suggested fix:** let the empty row keep the tab, or write the spaces of the item in its place.

## 89. In Edit mode, HTML that comes out of an item goes on in the block below it

- **Where:** `leave_item` in `crates/markdown/src/edit`
- **Severity:** low: it needs HTML as the last block of the item, right above another block, and an undo takes it back
- **Found:** 2026-12-26
- **Problem:** HTML such as `</div>` ends at a blank line only. In the item, the end of the item ends it too. When
  Backspace takes the marker off, it takes in the block below.
- **Reproduce:** open an item with an empty text above code, `</div>` right below that in the item, and code right below
  the item. Press Backspace in the item.
- **Suggested fix:** write a blank line below the HTML.

## 90. In Edit mode, Enter before text like a marker makes a list or a heading of it

- **Where:** `crates/markdown/src/edit/enter.rs`
- **Severity:** low: the text stays in the file, but its number or sign shows as a marker. An undo takes it back
- **Found:** 2026-12-26
- **Problem:** `23.`, `-` or `#` in the middle of a paragraph is text. At the start of the new paragraph it is a marker.
- **Reproduce:** open `m23. a` or `m# a` in Edit mode and press Enter behind the `m`.
- **Suggested fix:** write a backslash before the sign, or before the point of the number.

## 91. A heading over two lines has another name than on GitHub

- **Where:** `Event::SoftBreak` in `crates/markdown/src/lib.rs`, and `own_name` in `crates/render/src/headings.rs`
- **Severity:** low: only for a heading that is underlined with `===` or `---` and has more than one line
- **Found:** 2026-12-26
- **Problem:** a line break within a text is a space in the tree, which becomes `-` in the name. GitHub leaves it out. So
  a link that was made there does not find the heading.
- **Reproduce:** open a document with `[x](#ab)` and the heading `a`, `b`, `===`, each on its own line, and click the
  link.
- **Suggested fix:** let the tree tell a line break from a space, and leave it out of the name.

## 92. In Edit mode, indented code that is copied with a list above it can be pasted as text of the list

- **Where:** `source_between` in `crates/markdown/src/edit/between.rs`
- **Severity:** low: no letter is lost, and it needs indented code right below a nested list
- **Found:** 2026-12-26, by the random test `a_cut_block_keeps_its_letters`
- **Problem:** what is copied from within an outer item starts without its indent, so the inner list comes to the left. The
  code below keeps its four or more spaces, which are now enough to be in the item of that list.
- **Reproduce:** open the lines `100. abc`, an empty one, `     + de`, an empty one and `    *f*` in Edit mode, copy from
  the `b` to the end, and paste into an empty document. `f` is slanted text in the item, and was code.
- **Suggested fix:** write code as a fenced block when it comes below a list.

## 93. The space around code in a link cannot be clicked

- **Where:** Rune, which gives a link the places of its letters, without the padding of code
- **Severity:** low: 4 points on each side of the code
- **Found:** 2026-12-26
- **Problem:** between a word and code in the same link, the mouse shows the cursor for text, and a click there does not
  follow the link.
- **Reproduce:** open ``[see `code` here](https://example.com)`` in Read mode and point at the edge of the code.
- **Suggested fix:** in Rune: count the padding within a link as a part of it.

## 94. Enter does not press the focused button of a dialog

- **Where:** `choice` in `crates/ui/src/style.rs`, for the buttons of prompts and messages, and its other uses
- **Severity:** low: the space bar presses the button, and Escape closes the dialog
- **Found:** 2026-12-26
- **Problem:** Rune presses a focused element with Enter only if it has `press_on_return()`, and these buttons do not. So
  Enter does nothing in the prompt about unsaved edits, also when Save has the focus.
- **Reproduce:** type a letter in an open file, choose another file in the list, go to Save with Tab and press Enter.
- **Suggested fix:** add `press_on_return()` to the buttons, and decide which button Enter presses when none has the
  focus.

## 95. In Edit mode, text put on the empty line of an item can end the item

- **Where:** `insert_on_row` in `crates/markdown/src/edit.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-27. Not new with the editing of formulas: also in ea3cf72
- **Problem:** the text is written without the indent of the item. It ends the item, and a paragraph below it that
  belongs to the item can be read as code. Whether the caret can get to such a line in the app was not checked.
- **Reproduce:** put text with `insert_on_row` on the empty line of `- a`, an empty line and `    $x$`.
- **Suggested fix:** give the line the indent of the item that goes on below it.

## 96. A block of the file gets a second closing line after its opening line was damaged and typed again

- **Where:** `see_line` in `crates/ui/src/page/fence.rs`
- **Severity:** medium: the text below the first closing line changes what it is, but it can be seen at once, and Undo
  takes the second one back
- **Found:** 2026-12-26
- **Problem:** the page knows what a line was only while the caret is on it. A fence that lost a mark is text, or gone.
  When the caret leaves that line and comes back, or an empty row was opened above it, the fence that is typed there
  again counts as just typed. So Enter ends its code at once, above the code that is there. While the caret stays on the
  line, the fence stays an old one.
- **Reproduce:** open a block whose first line of code is empty, with the caret behind the three opening backticks.
  Press Backspace, Down, Up, End, backtick and Enter. Or press Backspace, Home, Enter, Backspace, End, backtick and
  Enter. Or delete all three, leave the line, come back and type them again.
- **Suggested fix:** follow the marks that were typed, not the line. A fence is new only if each of its marks was typed
  since the caret came there, so one old mark makes it an old one. That does not help where all marks were deleted.

## 97. In Edit mode, Backspace does not delete a code block without text in an item or quote

- **Where:** `leave_code` in `crates/markdown/src/edit/join.rs`
- **Severity:** low: nothing is lost, and the block can be selected and deleted
- **Found:** 2026-12-25
- **Problem:** in a code block without text, Backspace deletes the block. In an item or quote the empty line has the
  indent or the `>` of what is around it. That counts as text, so the caret goes to the block above and the code stays.
- **Reproduce:** open `- a` in Edit mode, press Enter, type three backticks, and press Enter and Backspace.
- **Suggested fix:** take the block for empty also when its one line has only that prefix (`Piece::line_prefix`), and
  check what the item needs then without a first block.

## 98. In Edit mode, a second `~` typed behind text between single ones deletes the first

- **Where:** `insert` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** medium: a character that was typed is gone, but it can be seen, and Undo brings it back
- **Found:** 2026-12-26
- **Problem:** `~a~` is struck text. A `~` typed behind it gives `a~`, where `~a~~` is wanted. So the edit takes a `~`
  away in front of the text, which it does not have to. `*a*` with another `*` stays as it is typed.
- **Reproduce:** in Edit mode, type `~a~~` in an empty document.
- **Suggested fix:** where the typed mark cannot be written inside the marks, write it behind them.

## 100. Screen readers read the TeX of a formula, not the formula

- **Where:** `picture` in `crates/ui/src/view/formulas.rs`, which gives the TeX as the label. The field for editing a
  formula on its drawing, which is not merged yet, has its TeX as text too
- **Severity:** medium: nothing is lost, but a formula is hard to understand when it is heard
- **Found:** 2026-12-26, by hand with Narrator in the trial of the field
- **Problem:** Narrator says "backslash frac" where it reads a fraction in Word. The [design](specs/2026-12-24-math.md)
  left speech in words for later.
- **Reproduce:** turn Narrator on, open a document with `$\frac{a}{b}$` in Read mode and go to the formula. This was
  heard in the trial. In Read mode it follows from the label and was not tried.
- **Suggested fix:** two ways, which can go together. Neither was tried.
  - Give the formula in words as its label, for every screen reader and system. The library
    [MathCAT](https://github.com/daisy/MathCAT) (Rust, MIT) makes them from MathML. To find out: its size and speed, and
    how to get MathML from the TeX.
  - Give Windows the MathML, as Word does with a
    [property of its own](https://learn.microsoft.com/en-us/office/uia/word/wordcustomproperties). Then the keys of
    Narrator for moving within a formula could work too. `accesskit_windows` 0.35.3 does not pass MathML on, so it needs
    a change there or in Rune. To find out first: whether Narrator reads the property from other apps than Office.
  - While a formula is edited its field has to keep the TeX, since the caret moves in it. There the place of the caret
    could be said, such as "numerator".

## 110. A paragraph with four spaces before it, right below a table in a quote, is copied as code

- **Where:** `source_between` in `crates/markdown/src/edit/between.rs`
- **Severity:** low: only the copy reads differently, and the document stays as it is
- **Found:** 2026-12-26
- **Problem:** the parser reads an indented line without a `>` below a table in a quote as a paragraph. Copied together
  with an indented block below it, it keeps its four spaces, and without the table above it that is code.
- **Reproduce:** run `whole_blocks_read_the_same` in `crates/markdown/tests/between.rs` with some thousand cases. One
  that fails: `> | a | b |`, `> |---|---|`, `> | c | d |`, `    code`, a blank line, `      more`, with the last two
  blocks copied.
- **Suggested fix:** leave the spaces before the first line of a paragraph out of the copy.

## 111. In Edit mode, what is below code in an item becomes code when the code is deleted

- **Where:** `delete` in `crates/markdown/src/edit.rs`, which `delete_between` calls too
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-26, by the random test `deleting_keeps_all_the_rest`, which rarely comes upon it
- **Problem:** without its indented code, the item is only its marker, and the blank line below it ends it. A paragraph
  or a line across the page below, with four spaces before it, was in the item and is code of its own then. For a
  paragraph in the place of the code, the blank line goes too, and all is well.
- **Reproduce:** open the lines `-     code`, an empty one and `    b` in Edit mode, select all of `code` and press
  Delete.
- **Suggested fix:** take the blank line below the marker out for code as well, as for a paragraph.

## 120. A save that is still under way is forgotten when the edits are thrown away

- **Where:** `answer` and `saved` in `crates/ui/src/edits.rs`
- **Severity:** low: only with Ctrl+S and then Discard while a slow save is under way
- **Found:** 2026-12-26
- **Problem:** Ctrl+S, another edit, then closing the file or the app and Discard. If another program changed the file
  meanwhile, the save does nothing, and nobody is told. And a second Ctrl+S that waited for the first is dropped, so the
  file has the text of the first. Also, a save that waits writes the text of the moment when its turn comes, not that
  of the second Ctrl+S.
- **Reproduce:** the steps above on a slow drive.
- **Suggested fix:** let a save that waits keep its text, let Discard drop only what was typed after it, and report a
  save that found another text after its document is gone.

## 121. A change to a file between reading and watching it is not shown

- **Where:** `show_opened` in `crates/ui/src/files.rs`, which starts the watch after the file was read. A change that
  the watch sees comes in its order with the reads and saves of the file.
- **Severity:** low: a window of milliseconds, and a save still asks before it writes over the change
- **Found:** 2026-12-26
- **Problem:** the page shows the text that was read, until the file changes once more.
- **Reproduce:** found by a random test that writes a file right after it was read.
- **Suggested fix:** compare the file once when its watch starts.

## 122. Tab goes to links out of view in a paragraph that is taller than the window

- **Where:** the texts with links of Read mode, `crates/ui/src/view/items.rs`; Rune scrolls to the text, not to its link
- **Severity:** low: only in paragraphs of more than a window's height
- **Found:** 2026-12-26
- **Problem:** Tab moves the focus to the next link of the paragraph, but the page does not follow, so the focused link
  can be above or below what is seen. Enter opens it.
- **Reproduce:** open a paragraph of 200 lines with links in Read mode and press Tab several times.
- **Suggested fix:** scroll to the rectangle that `on_link_focus` gives.

## 125. No text is selected by pulling the mouse from a picture that is a link

- **Where:** `picture_link` in `crates/ui/src/links.rs`
- **Severity:** low: the same text can be selected from its other end
- **Found:** 2026-12-27
- **Problem:** a picture that is a link takes the press of the mouse, so a selection cannot begin there. From a picture
  without a link it can, and one that ends on a linked picture works too.
- **Reproduce:** in Read mode press on a badge that is a link and pull the mouse down over the text below it.
- **Suggested fix:** Rune needs a way to pass a pull on an element that can be pressed to the selection of the text
  around it.

## 126. No message about a file that is locked and written again and again

- **Where:** `run` in `crates/ui/src/watch.rs`
- **Severity:** low: no text is lost, and a save still asks
- **Found:** 2026-12-27
- **Problem:** each change begins the looks at a file that cannot be read anew, and only the last look tells of it. If
  a program keeps the file locked and writes into it every few seconds, that look never comes, so the page shows the
  old text without a word. It is the same for something that is no text and changes all the time, but then the page
  counts as unsaved.
- **Reproduce:** open a file, lock it for reading with another program and write into it every 3 seconds.
- **Suggested fix:** count the time since the first look that failed, also across changes.

## 127. A page stays unsaved after a save that met a locked file

- **Where:** `saved` in `crates/ui/src/edits.rs`
- **Severity:** low: no text is lost, and the next save or change of the file ends it
- **Found:** 2026-12-27
- **Problem:** a save that cannot read the file notes that it has something else, and nothing looks at the file again when
  the lock goes. With the edits undone the page then counts as unsaved although the file has its text.
- **Reproduce:** type, lock the file with another program, press Ctrl+S, answer Cancel, undo and end the lock.
- **Suggested fix:** look at the file again a few times after such a save, as after a change.

## 128. A page stays unsaved when another program writes the same text as the page has

- **Where:** `found_own` in `crates/ui/src/document.rs`
- **Severity:** low: no text is lost, and a save or a reload ends it
- **Found:** 2026-12-27
- **Problem:** the app asks about a change of the file although the page has the same text by then. After Cancel the page
  counts as unsaved, although the file has its text.
- **Reproduce:** type a letter, write exactly the text of the page into the file with another program, and answer Cancel.
- **Suggested fix:** let the text of the page count as one of the document's own when a look at the file finds it.

## 140. In Edit mode, text in quotes below a link definition can vanish when its format is taken off

- **Where:** `set_format` in `crates/markdown/src/edit/format.rs`
- **Severity:** low: it needs a paragraph of only text in quotes right below a definition, and Undo brings it back
- **Found:** 2026-12-26
- **Problem:** `*"x"*` right below `[a]: u` is a paragraph. Without the stars, `"x"` is the title of the definition, so
  the line leaves the page. Its bytes stay in the file.
- **Reproduce:** open the lines `[a]: u` and `*"x"*` in Edit mode, select `"x"` and press Ctrl+I.
- **Suggested fix:** compare the definitions before and after, as the commands for links and blocks do, and refuse the
  change or put a blank line below the definition.

## 141. In Edit mode, a command on a block can add more blank lines below it than it needs

- **Where:** `make` in `crates/markdown/src/edit/block/draft.rs`
- **Severity:** low: only blank lines are added, but the file changes in more places than it has to
- **Found:** 2026-12-26
- **Problem:** when a block takes in several blocks below it, each of these gets a blank line above it. Often the first
  one is enough, because the others are apart from each other then.
- **Reproduce:** open `> # T`, `    code` and `text` in Edit mode and make the heading a paragraph. A blank line comes
  above the code, which it needs, and one above `text`, which it does not.
- **Suggested fix:** when all is right, take the added blank lines out again from the last one up, as long as the result
  stays right, or add only the first of a row of joined blocks in each round.

## 142. In Edit mode, a letter typed in and deleted from an open HTML comment right below a table makes a row of it

- **Where:** `delete` in `crates/markdown/src/edit/cell.rs`
- **Severity:** low: it needs an HTML comment whose end is not on its first line, right below a table. Undo brings the
  line back
- **Found:** 2026-12-26, by the random test `a_letter_typed_in_code_and_taken_back_changes_nothing`
- **Problem:** `<x!-- b` is a row of the table above it. Without the `x` it would start a comment, so Backspace writes
  `| <!-- b |` to keep it a row. The line was a comment before, and is a row of the table now. The same happens to
  `<pre>` and other HTML that can go on over blank lines.
- **Reproduce:** open the lines `| a |`, `|---|` and `<!-- b` in Edit mode, type `x` behind the `<` and press Backspace.
- **Suggested fix:** let the row become what it is without the letter, as it does when the comment ends on the same line.

## 143. In Edit mode, text typed in a new row between open HTML in an item and the block below goes into the HTML

- **Where:** the row of `Where::New`, in `crates/ui/src/page/row.rs`
- **Severity:** low: no text is lost, but it is shown as part of the HTML
- **Found:** 2026-12-26, by the random test `random_keys_and_clicks_keep_the_page_and_the_document_together`
- **Problem:** the end of the item ends an HTML comment without an end. The new row is written with the indent of the
  item, so it goes on with the comment.
- **Reproduce:** open the lines `- <!-- a` and `b` in Edit mode, press Enter at the start of `b` and type `c`.
- **Suggested fix:** write the row outside of the item then.

## 144. In Edit mode, the first click after text of an input method was written or given up can land late

- **Where:** `drag` in `crates/ui/src/page/mouse.rs`
- **Severity:** low: only the first click after such text, and the next thing that draws two frames brings the caret
- **Found:** 2026-12-26, by the random test `random_acts_in_a_table_change_only_what_they_name`
- **Problem:** after text was composed, the press asks a second time what is under the pointer, because the text that
  the press wrote is not drawn yet. The answer comes with a later frame, and only a change of the page brings one. When
  the text was written or given up before the press, nothing changes. A key that is pressed first still goes to the old
  place, and the click moves the caret after it.
- **Reproduce:** in a test of Edit mode, send an `Ime::Preedit` with text, and an `Ime::Commit` or a `Preedit` without
  text. Draw until nothing moves, click in another block, and draw until `frame` returns `false`. The caret is where it
  was. Not tried in the app itself.
- **Suggested fix:** ask again only if the press wrote text, or ask for a frame with the second question.

## 154. In Edit mode, a backslash at the end of a block hides the sign that a join puts behind it

- **Where:** `join` in `crates/markdown/src/edit/join.rs`
- **Severity:** low: a format goes and a backslash is not seen any more, and an undo takes it back
- **Found:** 2026-12-27
- **Problem:** a single backslash that ends a block is text. When the next block is joined to it and starts with a sign, it
  escapes that. One typed in Edit mode is written twice and stays, so this is only for those that were in the file or were
  pasted.
  A deletion inside a paragraph does the same: of `\`, a space and `\\*x`, Backspace on the space leaves `\\\*x`, where only
  one backslash is seen before the `*`, and the next Backspace takes a half of each pair.
- **Reproduce:** open `# a\` with `*b*` as the next paragraph, and press Delete at the end of the heading.
- **Suggested fix:** write the backslash twice then, as for a typed one.

## 155. In Edit mode, the form for links refuses a text that ends with a backslash

- **Where:** `set_link` in `crates/markdown/src/edit/link.rs`
- **Severity:** low: nothing is written
- **Found:** 2026-12-27
- **Problem:** the text goes between the brackets as it is, so the backslash escapes the closing one. In the middle of the
  text, one before a sign is not seen.
- **Reproduce:** make a link with the text `b\`.
- **Suggested fix:** write the backslash twice, as for a typed one.

## 160. In Edit mode, a sign typed behind a backslash of the file hides the backslash

- **Where:** `insert_typed` in `crates/markdown/src/edit/typed.rs` changes only what is typed
- **Severity:** low: no other text changes, and an undo takes it back
- **Found:** 2026-12-27
- **Problem:** a backslash typed in Edit mode is written twice, so it is always seen. One that was in the file before, or came
  with pasted text, can be single. When a sign is typed right behind it, the backslash escapes that and is not seen any more.
  This was decided so: the backslashes of the file stay as they are.
- **Reproduce:** open a file with `a\`, go to the end of the line in Edit mode and type `*`: only `a*` is seen.
  The same goes when a backslash is selected and typed again over itself: that changes nothing, so it stays single.
  A backslash typed behind it and deleted again leaves two: in `C:\new`, Markdown reads the one of the file and the first
  typed one as a pair, and Backspace takes the other. What is seen stays right, and an undo brings the bytes back.
- **Suggested fix:** none for now. The backslash can be deleted and typed again.

## 162. In Edit mode, a typed backslash does not always follow when its text becomes a formula or code

- **Where:** `follow` in `crates/markdown/src/edit/typed.rs`
- **Severity:** low: a formula or code shows one backslash too many, no text is lost, and Source Edit puts it right
- **Found:** 2026-12-27
- **Problem:** a typed backslash is written twice in text and once in a formula or code, and changes when a sign makes one of
  the other. It stays as it was in these cases:
  - A `$` right behind it: in `$a\$b$` the second `$` ends the formula, and written once the backslash would escape it.
  - Nagira no longer knows that it was typed, and takes it for one of the file, which stay as they are. It knows this only while
    the caret stays in the paragraph or cell, and only text typed, pasted or deleted there goes on with it. It is forgotten when
    the caret goes to another block or cell, or with an undo or redo, a command such as bold, Enter, a cut, a click on a task
    box, text set by an assistive tool, a change of the mode, or a change of the file from outside. So `$\pi$`, an undo and a `$` give a formula with two
    backslashes. The same goes when more than 64 were typed, and for a backslash typed or deleted where the marks of a format
    move with it.
  - It is the other way round when a formula or code is broken after its backslashes were forgotten, or by Enter, a deletion
    over several blocks or a paste: a typed backslash that became single stays so, and a sign behind it hides it, as in
    issue 160.
  - Runs of two and more ticks right beside each other, such as `` `\``\`` ``.
  - The text becomes a link definition or a block of HTML, as when `[a\b]` gets a `:` behind it.
- **Reproduce:** type `$a\$b$` in Edit mode and look at it in Read mode.
- **Suggested fix:** none for the `$`, for which Markdown with formulas has no other form. The editor for formulas on their
  drawing will not have it.

## 163. In Edit mode, the backslash before a sign in a plain web address is not seen

- **Where:** `read` in `crates/markdown/src/edit/shown.rs`, which knows nothing of web addresses
- **Severity:** low: the file and Read mode are right
- **Found:** 2026-12-27
- **Problem:** Edit mode shows a plain web address as text, where a backslash before a sign is an escape. So `https://a.b/\{c`
  shows without its backslash. While it is typed, two are written, and one of them goes when the address goes on.
- **Reproduce:** type `https://a.b/\{c` in Edit mode.
- **Suggested fix:** show the address as it is written, as code is.

## 164. The task list command does nothing on many copies of an item with code by indent

- **Where:** `set_block` in `crates/markdown/src/edit/block.rs`
- **Severity:** low: nothing is written
- **Found:** 2026-12-27
- **Problem:** the command changes one such item, but not a selection over 50 of them. The random test
  `a_block_above_many_others_changes` in `crates/markdown/tests/block/random.rs` fails on it now and then.
- **Reproduce:** select all of a `# first` heading and 50 copies of `123.`, a line break, two tabs, `#` and a blank line, and
  make a task list of it. With one copy it works.
- **Suggested fix:** 47 copies work and 48 do not, which is `ROUNDS` in `crates/markdown/src/edit/block/draft.rs`: each
  item seems to need a round of its own. Let one round mend all that are alike.

## 167. A word that an input method takes back can get another backslash or space

- **Where:** `take_edit` in `crates/ui/src/page/input.rs`
- **Severity:** low
- **Found:** 2026-12-27
- **Problem:** in Edit mode an input method can take back a word that is written already and write it again with other letters.
  Then all of the word counts as typed: a `\` of the file in it is written twice. The input method also gets the text of the
  field, where an escape is one sign with a space behind it, and that space comes into the document.
- **Reproduce:** open `x\y`, let an input method take back all of it and write `z\w`: the file has `z\\w`. With `x\\y` it has
  `z\\ w`.
- **Suggested fix:** compare the new word with the old one, and write only what is different.

## 168. In Edit mode, a space typed before an unseen one makes a hard break

- **Where:** `can_hold_space` in `crates/markdown/src/edit/paragraph.rs`
- **Severity:** low
- **Found:** 2026-12-27
- **Problem:** a line of the file can end with a space, which is not seen. A space typed before it makes two, and that is a hard
  break. The letter typed next comes to the start of the next line.
- **Reproduce:** open `a ` and `b` on two lines of one paragraph, put the caret behind `a`, and type a space and an `x`: `xb` is
  on the second line. In the same way, Backspace behind the `x` of `a x ` leaves a hard break.
- **Suggested fix:** put the caret behind the space that is there and write none, as for a second typed one.

## 169. In Edit mode, Backspace in an item deletes an empty item inside it too

- **Where:** `settle` or the rules for items in `crates/markdown/src/edit`
- **Severity:** low: an undo brings it back
- **Found:** 2026-12-27
- **Problem:** Backspace on the only letter of an item also deletes an item without text that is the first one inside it.
- **Reproduce:** open `1. a`, `   -   ` and `     q` on three lines, put the caret behind `a` and press Backspace: `1. ` and
  `     q` are left.
- **Suggested fix:** delete only the letter.

## 170. In Edit mode, Backspace can take a letter for a space of a text composed as a whole

- **Where:** `add_spaces` in `crates/ui/src/page/left.rs`
- **Severity:** low: an undo brings it back
- **Found:** 2026-12-27
- **Problem:** Backspace takes an unseen space before a shown line break only if it was typed. A text of several words that an
  input method writes at once into formatted text is compared with what the document got. Where a sign in it looks like a mark,
  its last space is not found, and Backspace takes the last letter. The same goes for a text with more than 64 spaces, since
  the last ones are forgotten then and not the first.
- **Reproduce:** open `**one**` and `two` on two lines of one paragraph, compose `y * x ` behind `one` at once, and press
  Backspace.
- **Suggested fix:** let the edit itself say where each typed character went. For the number of spaces, add them in the order of
  the text.

## 171. In Edit mode, Ctrl+Delete between the spaces of a hard break also joins the lines

- **Where:** `taken_by_rune` in `crates/ui/src/page/input/beside.rs`
- **Severity:** low: an undo brings it back
- **Found:** 2026-12-30
- **Problem:** the caret can be between the spaces that make a hard break, after a switch from Source Edit or after a space typed
  before one that was there. It is drawn at the start of the next line. Ctrl+Delete takes the next word, and the break too.
- **Reproduce:** in Source Edit put the caret behind the three spaces of `a   `, with `b c` on the next line, switch to Edit and
  press Ctrl+Delete.
- **Suggested fix:** put the caret behind the break when it comes there.

## 172. On a Mac, Ctrl+Backspace in Edit mode can take an unseen space and seem to do nothing

- **Where:** `is_word` in `crates/ui/src/page/input/beside.rs`
- **Severity:** low: nothing that is seen goes
- **Found:** 2026-12-30
- **Problem:** Backspace with a whole word takes the unseen space before a line break too. On a Mac only Option deletes a word, but
  Ctrl counts as well, so Ctrl+Backspace takes the space alone, and not the last letter.
- **Reproduce:** on a Mac open `one ` and `two` on two lines of one paragraph, put the caret behind the space and press
  Ctrl+Backspace.
- **Suggested fix:** ask for the keys of the platform, as Rune does.

## 173. In Edit mode, the caret before a formula in right-to-left text is too far to the left

- **Where:** Rune, for a picture in place of a mark in a field
- **Severity:** low: only the place is wrong where the caret is drawn
- **Found:** 2026-12-25
- **Problem:** in text that runs from right to left, the caret before a drawn formula is one width of the picture too far
  to the left. The picture is right, and so is what is typed.
- **Reproduce:** put the caret before the formula of a Hebrew paragraph.
- **Suggested fix:** in Rune.

## 174. In Edit mode, an undo can select something else in a quote that starts with a formula block

- **Where:** `restore` in `crates/ui/src/page/held.rs`
- **Severity:** low: the text is as it was, only what is selected is not
- **Found:** 2026-12-27, by the random test `what_is_done_with_a_selection_changes_nothing_else`, seed 374197 with 400
  cases. Also without the drawn formulas.
- **Problem:** after text was composed over a selection from the code of a `math` block on, an undo brings the text back, but
  the selection starts at the block and the caret is there too.
- **Reproduce:** in the document `` > ```math ``, `> code`, `> я`, an empty line, `` > ``` `` and `>`, select from the `o` of
  the code to the end, compose a letter with an input method and undo.
- **Suggested fix:** not looked into yet.

## 175. In Edit mode, text typed after a space over the only text above a table in an item goes into the table

- **Where:** `insert` in `crates/markdown/src/edit.rs`, and `update_by` in `crates/ui/src/page.rs`
- **Severity:** low: no text is lost, and the caret shows where the text goes
- **Found:** 2026-12-27. Older than that
- **Problem:** the space leaves an empty line in the item, so the lines below are a table, and the caret goes to its first
  cell. After the text was deleted, a space is refused.
- **Reproduce:** in an item `- a` with a table on the next line, select the `a` and type a space and a letter.
- **Suggested fix:** delete the text and leave the space out, as for a space typed after a deletion.

## 176. In Edit mode, an assistive tool cannot change text on both sides of a formula or a mark at once

- **Where:** `set_text` in `crates/ui/src/page/reading.rs`
- **Severity:** low: the edit is refused, nothing in the document changes, and the tool reads the old text back
- **Found:** 2026-12-27
- **Problem:** a tool that sets all of the text of a paragraph knows nothing of the hidden marks, and only the TeX of the
  formulas. A change that reaches over one of these is refused, and so is one between a mark and a formula or picture right
  beside it. Each other change by itself is taken. Before formulas were shown,
  such a change was taken with format marks too, but the bold text, the link or the code in it was lost, even where only one
  word was changed. Where all of the paragraph is selected, the text still takes the place of what is selected then.
- **Reproduce:** in `a **b** c`, have a tool set the text to `x b y`.
- **Suggested fix:** split what the tool set into the changes between these places, and make each as an edit of its own, in
  one step of the undo.

## 177. In Edit mode, deleting the last text between two formulas can take a displayed formula into the line

- **Where:** `delete` in `crates/markdown/src/edit/`, where the signs of the formulas beside a deletion are chosen
- **Severity:** low: the TeX stays, only the signs of a formula change
- **Found:** 2026-12-27. Older than that
- **Problem:** the formula behind the deleted text gets the signs that work right behind another formula, and those are the
  signs of one in the line.
- **Reproduce:** in ``$`A`$h$$B$$i``, delete the `h` with Backspace. The document has ``$`A`$$`B`$i``.
- **Suggested fix:** refuse the deletion, or keep a displayed formula apart.

## 178. In Edit mode, code by indent that opens an item can leave it when its first lines get blank

- **Where:** `Spot::write_code` in `crates/markdown/src/edit/code_line.rs`, called by `enter`, `insert` and `delete`
- **Severity:** low: no text is lost, and an undo takes it back. Code by indent right behind a marker is rare
- **Found:** 2026-12-26
- **Problem:** an item can begin with one blank line, but not with two. When the first line of its code gets blank and
  the next one is blank too, the item ends there, and the rest of the code is below the list. If only text was deleted,
  the code comes back into the item with the first letter that is typed there.
- **Reproduce:** open the line `-     x` in Edit mode, put the caret before the `x` and paste two line breaks. Or open
  `-     x`, an empty line and `      y`, and delete the `x`.
- **Suggested fix:** refuse a second blank line there. For the deletion, keep the blank lines in `Above`, as is done for
  an item with other blocks below its first text.

## 179. In Edit mode, a comment in a formula takes the rest of it along when its lines become one

- **Where:** `lines_of` in `crates/markdown/src/edit/join.rs`
- **Severity:** medium: no byte of the TeX is lost but the line break, and an undo brings that back
- **Found:** 2026-12-26. Not new with the editing of formulas: also in ea3cf72
- **Problem:** a heading has one line, so a text that is joined to one gets spaces for its line breaks. In TeX, a comment
  ends at the line break. What comes after it is in the comment then, and the formula shows less.
- **Reproduce:** open `# h`, an empty line and `$a % c`, `b$` below each other. Press Backspace before the formula.
- **Suggested fix:** do not join them, as the command for headings does nothing there.

## 180. In Edit mode, a link joined to text that ends with an exclamation mark becomes an image

- **Where:** `joined` in `crates/markdown/src/edit/join.rs`
- **Severity:** low: only the line break goes, and an undo brings it back
- **Found:** 2026-12-26. Not new with the editing of formulas: also in ea3cf72
- **Problem:** `!` right before a link makes an image of it.
- **Reproduce:** open `Wow!`, an empty line and `[a](u)`. Press Backspace before the link: `Wow![a](u)`.
- **Suggested fix:** write a backslash before the `!`, if the reading shows an image that was none.

## 181. In Edit mode, joining a text that ends with a lone backtick to one that starts with one deletes both

- **Where:** `joined` in `crates/markdown/src/edit/join.rs`
- **Severity:** medium: two signs of the text are lost, and an undo brings them back
- **Found:** 2026-12-26. Not new with the editing of formulas: also in ea3cf72
- **Problem:** together, the two are taken for the marks of inline code with nothing in it, and go as empty marks do.
- **Reproduce:** open `` a ` ``, an empty line and `` ` b ``. Press Backspace before the second text: `a  b`.
- **Suggested fix:** take away only marks that were marks before.

## 182. In Edit mode, taking a format off can make a list of a line

- **Where:** `set_format` in `crates/markdown/src/edit/format.rs`
- **Severity:** low: only the marks go, and an undo brings them back
- **Found:** 2026-12-27. Not new with the editing of formulas: also in ea3cf72
- **Problem:** without the marks before it, a line of a paragraph can start with what reads as the marker of an item.
- **Reproduce:** open `- ]` with `*1)*` in the line below. Select the `1)` and take italic off: `1)` is an item then.
- **Suggested fix:** write a backslash before the point or the bracket of the number, or before the sign.

## 183. In Edit mode, text put at the end of a link before a web address and a formula goes into the link

- **Where:** `insert` in `crates/markdown/src/edit.rs`, which keeps formulas
- **Severity:** low: no text is lost, but it is in the link and not behind it
- **Found:** 2026-12-27
- **Problem:** behind the link, the text makes a web address that takes in the `$` of the formula. Within the link the
  formula stays one, so the text goes there.
- **Reproduce:** open `[ab](u)$x$` in Edit mode, delete the `b` with the caret before it and paste `https://x.yz`.
- **Suggested fix:** put the text behind the link, also where the formula becomes text then.

## 184. In Edit mode, new numbers of a list can take a quote below into an item

- **Where:** `crates/markdown/src/edit/numbers.rs`
- **Severity:** low: no text is lost, and an undo takes it back
- **Found:** 2026-12-27, by the random test `a_nested_document_keeps_its_text`, which rarely comes upon it
- **Problem:** a shorter number makes the item narrower. A line below that had too little indent for the item then has
  enough.
- **Reproduce:** in an item, start the list of `123.` again at 1, with a line of five spaces and a `>` below its quote.
- **Suggested fix:** keep the width of the marker, or refuse the change, if a line below would come into the item.

## 185. In a root such as `\sqrt[{a}^2]{x}`, no key works in the small 2

- **Where:** `in_braces` in `crates/markdown/src/tex/edit/attempt.rs`
- **Severity:** low: only where what is in the `[..]` starts with a `{` and ends with a power, an index or a fraction
  without braces
- **Found:** 2026-12-26
- **Problem:** a second sign in the power needs braces around it. Then the `[..]` starts with a `{` and ends with the `}`
  of another pair. The engine takes both off as if they were one pair, so the edit is refused. The same holds for a
  sign that stands between two such pairs and is deleted.
- **Reproduce:** put the caret behind the 2 in `\sqrt[{a}^2]{x}` and type `c`, or press Backspace.
- **Suggested fix:** when an edit in a `[..]` is refused, try it again with braces around all that is in it:
  `\sqrt[{{a}^{2c}}]{x}`. All boxes in it get another number then, and the edit is no longer only in the box of the caret.

## 186. In Edit mode, Up and Down can skip a line beside an image whose text wraps

- **Where:** `go_vertically` and `past_image` in `crates/ui/src/page/vertical.rs`
- **Severity:** low: only while an image shows its text and not its picture, and that text takes more than one line. No
  text changes
- **Found:** 2026-12-26
- **Problem:** the caret has no place in an image. Where the next line begins with words and goes on with the start of the
  image, a point in the image gives its nearer end, which can be on the line after that. The words of the line between
  are passed over.
- **Reproduce:** a paragraph of nine times `text `, then `![alt alt alt alt](u) `, then twelve times `word `, in a window
  420 wide. Put the caret at the end of the first line and press Down: it goes to the end of the image on the third line.
- **Suggested fix:** don't ask what is at a point. Go through the places that the caret can have, with the line of each,
  and take the one on the next line that is nearest to the column.

## 187. In Edit mode, Up and Down go wrong from the end of a wrapped line that ends right behind a formula

- **Where:** `byte_on_line` in `crates/ui/src/page/vertical.rs`, used by `go_vertically`
- **Severity:** low: only where a line breaks right behind a formula without a space, as in Chinese or Japanese text. No
  text changes
- **Found:** 2026-12-27
- **Problem:** for a caret at the end of a line, the character before it tells the line. That of a drawn formula is
  hidden and counts as behind the picture, which is the start of the next line. So Down goes a line too far, and Up stays
  on the line, at its start.
- **Reproduce:** a paragraph of sixty times `公式$x$是這$y+z$`, in a window 900 wide. From the start, press Down, Down and
  End, then Down: the caret goes to the start of the line after the next one.
- **Suggested fix:** take the start of a drawn formula that ends at the caret. One in `$$` with a line of its own needs
  care, because its start can be on the line above.

## 188. In Edit mode, a new line of a formula in a quote or an item can begin with other blanks than its neighbours

- **Where:** `FormulaSpot::write` in `crates/markdown/src/edit/formula.rs`, which takes the prefix from `Around::prefix`
- **Severity:** low: only with a tab behind the sign of the item or quote, or without a space behind `>`. The formula is
  read as it was typed
- **Found:** 2026-12-30
- **Problem:** the start of a new line is made from the blocks that the formula is in, and not taken from the lines
  beside it. So if such a formula of several lines is emptied and typed again, its lines can begin with other blanks.
- **Reproduce:** `>$$`, `>a`, `>$$` on three lines. Open the formula, press Enter at its end and type `b`: the new line is
  `> b`.
- **Suggested fix:** take the prefix of a line of the formula, if it has more than one.

## 189. In Edit mode, a formula with the same broken TeX as the open one shows the drawing of that one

- **Where:** `Formulas::is_own` in `crates/ui/src/math/cache.rs`
- **Severity:** low: two formulas have the same TeX, which cannot be drawn, and one of them is open. It ends when that is
  closed or changed. No text changes
- **Found:** 2026-12-30
- **Problem:** the last good drawing of the open formula stands for its TeX wherever that is on the page, because the cache
  knows only the TeX and not the place.
- **Reproduce:** `a $x$ b` and, in another paragraph, `c $x\foo$ d`. Open the first formula and type `\foo`: the second one
  shows a picture of `x`.
- **Suggested fix:** let the row say which formula it asks for, by its block and its number in that.

## 191. In Edit mode, the TeX of a formula in the label of a link cannot be changed

- **Where:** `FormulaSpot::write` in `crates/markdown/src/edit/formula.rs`
- **Severity:** low: nothing is changed, and a note says so
- **Found:** 2026-12-27
- **Problem:** in `[$x$]` with the definition `[$x$]: u`, the text of the link is its label too. With another TeX it
  would be another label, and the link would be gone. So the edit is refused, also from `x` to `X`, which is the same
  label.
- **Reproduce:** write another TeX for the formula in `[$x$]`.
- **Suggested fix:** write the old label behind the text, `[$y$][$x$]`, as the form for links does.

## 192. In Edit mode, a deletion between a lone CR and an LF makes one line break of them

- **Where:** `delete_between` and `delete_at_end` in `crates/markdown/src/edit/`
- **Severity:** low: only a blank line goes, in a file with mixed line endings, and an undo brings it back
- **Found:** 2026-12-27
- **Problem:** where all between the two goes, they are beside each other, which is one line break.
- **Reproduce:** delete the code in a CR, `` `d` `` and an LF.
- **Suggested fix:** write another line break between them, as for typed ones.

## 193. A formula wider than the page does not scroll to its caret

- **Where:** `alone_in` in `crates/ui/src/page/draw.rs` and `with_over` in `crates/ui/src/page/formula/drawing.rs`
- **Severity:** low: nothing is lost, and it scrolls with the wheel
- **Found:** 2026-12-30
- **Problem:** a formula on a line of its own that is wider than the page scrolls sideways. When it is edited in its
  drawing, the arrows and typed signs can take the caret out of what is seen.
- **Reproduce:** make the window narrow, click at the start of a wide `$$` formula, and hold Right.
- **Suggested fix:** scroll the row to the rectangle of the caret after each step.

## 194. In a long formula in a line of text, the caret drifts from the signs

- **Where:** `rasterise` in `crates/ui/src/math/engine.rs`
- **Severity:** low: only where the caret is seen, and by 2 to 3 points at both ends of a formula 540 to 760 points wide
- **Found:** 2026-12-30
- **Problem:** the picture is painted about 1% narrower than the formula is, in the middle of its place. The likely cause
  is that the height of the picture is rounded to whole pixels, which changes its proportions. A `math` block is right.
- **Reproduce:** in Edit mode, open a formula in a line of text that is almost as wide as the page, and press End.
- **Suggested fix:** measure the picture by its pixels, or give it as many pixels as keep its proportions.

## 195. A click in the very frame in which a formula's new drawing arrives can land beside its place

- **Where:** `em` and `take_places` in `crates/ui/src/page/formula/drawing.rs`
- **Severity:** low: for one frame, about 8 ms, and only the caret is elsewhere
- **Found:** 2026-12-30
- **Problem:** the size of the new drawing is known one frame before its rectangle on the page. In that frame, a place
  worked out from both is up to 30 points off in a short formula.
- **Reproduce:** in `$x$`, type `/` and click in the frame in which the fraction appears. Seen in a test by its numbers
  only.
- **Suggested fix:** keep the width in em that the rectangle was measured with, and divide by that one.

## 196. In Edit mode, an empty quote line right below an HTML comment joins the comment when its quote is taken off

- **Where:** `set_block` in `crates/markdown/src/edit/block.rs`
- **Severity:** low: only blanks are written below the comment, and an undo takes them back
- **Found:** 2026-12-30, by the random test `a_nested_document_keeps_its_text`, which can fail for it
- **Problem:** the line without its `>` has two spaces, and a line of blanks right below the comment is a part of the
  HTML. So the comment is another block than before, and the empty line is gone.
- **Reproduce:** a quoted rule, then a comment outside of the quote that ends in a line with a `>`, then an empty quote
  line: `>⇥***`, `<!-- a`, `>⇥`, `>⇥b -->`, `>⇥`, with a tab for each `⇥`. Take the quote off the last line.
- **Suggested fix:** write a blank line between them, as for text.

## 197. In Edit mode, a backslash typed in a drawn formula and deleted again leaves a space

- **Where:** `begin_name` in `crates/markdown/src/tex/edit.rs`
- **Severity:** low: a space is not seen in a formula, and an undo takes it back
- **Found:** 2026-12-30
- **Problem:** a `\` typed before something opens the line with the TeX, and a space keeps it apart from what follows.
  Backspace takes only the `\`. In a power without braces, such as `x^2`, the braces stay too: `x^{2 }`.
- **Reproduce:** click behind the `a` of `$\frac{a}{b}$`, type `\` and press Backspace: `$\frac{a }{b}$`.
- **Suggested fix:** let Backspace take the space along as long as nothing else was typed. It goes away with the field for
  names in the drawing.

## 198. In Edit mode, text typed after a new `$` and Tab goes in front of the `$`

- **Where:** the edits of Tab in `crates/ui/src/page/keys.rs`, which do not keep `Kept::new_formula`
- **Severity:** low: rare, no text is lost, and an undo brings the text back
- **Found:** 2026-12-30
- **Problem:** a `$` typed before text that ends with a `$` makes a formula, and what is typed next goes into it. After a
  Tab that indents the item, the formula counts as one that was there before, so the text goes in front of it.
- **Reproduce:** in the item `b w$ x` below another item, put the caret before the `w`, type `$`, press Tab and type `5`:
  ``b 5$`w`$ x``.
- **Suggested fix:** keep `new_formula` over the indent, moved with the edit.

## 199. In Edit mode, a backslash typed in code counts as one of the file after an undo

- **Where:** `Left::backslashes` in `crates/ui/src/page/input.rs`, which an undo empties
- **Severity:** low: rare, and one more `\` is seen
- **Found:** 2026-12-31, by the random test `every_edit_is_undone_and_made_again`. Also without formulas.
- **Problem:** a `\` typed in text is written twice. When a `` ` `` makes code of the text, one of the two goes again. If
  that `` ` `` is undone and typed again, both stay, and the code shows two.
- **Reproduce:** behind `` `aaa `` type `\`, begin a new step of the undo, type `` ` ``, undo and type `` ` `` again.
- **Suggested fix:** keep the typed backslashes in the history, as what is selected is kept.

## 200. In Edit mode, Enter over all the text of a numbered item right below text shows its number

- **Where:** `crates/markdown/src/edit/enter.rs`
- **Severity:** low: only the selected text goes, and an undo brings it back
- **Found:** 2026-12-31, by the random test `commands_and_edits_go_with_each_other`. Also without formulas.
- **Problem:** a number without text is no item right below a paragraph, so it becomes text of that paragraph.
- **Reproduce:** in `` > `code` a ``, `> 1.     re`, select `    re` and press Enter: the line `> 1.     ` shows its `1.`.
- **Suggested fix:** as for a text that is only deleted there, write a blank line above the item or refuse.

## 201. In Edit mode, a line break typed over the start of HTML takes the space before it

- **Where:** the edit of Shift+Enter over a selection
- **Severity:** low: a space at the end of a line is not seen
- **Found:** 2026-12-31, by the random test `what_is_done_with_a_selection_changes_nothing_else`. Also without formulas.
- **Problem:** below a line that ends with a space, a selection at the start of the next line becomes a line break. It is
  written as a `\` at the end of the line above, in place of the space.
- **Reproduce:** in `b ` and `<!A b>` in the line below, select `<!` and press Shift+Enter: `b\` and `A b>`.
- **Suggested fix:** none needed, unless the space matters to someone.

## 202. In a window of the first size, "Unsaved changes" in the toolbar of Edit mode is cut off

- **Where:** `doc_toolbar` in `crates/ui/src/view.rs`
- **Severity:** low: the note is still seen, with an ellipsis
- **Found:** 2026-12-30, while the scenario tests were planned
- **Problem:** in a window 900 points wide with the panel of files, the buttons leave 45 points for the note, and it
  needs 92. The tree of a headless run has `textCut` there. No scenario meets it, since each ends saved.
- **Reproduce:** start the app with a file, choose Edit and type.
- **Suggested fix:** none for now. Once documents open in tabs, a dot in place of the close icon takes over from the
  text.

## 203. On a Mac, a right click beside a line of a selection selects the last word of that line

- **Where:** `selection_menu_impl` in Rune's `selection/selectable.rs`, for the text of Read mode
- **Severity:** low: only the selection changes, and "Select all" is in the same menu
- **Found:** 2026-12-31, by a test that failed only on a Mac
- **Problem:** Rune selects the word under a right click outside of the selection, as other apps of a Mac do. It takes the
  empty room behind the text of a line as outside, also where all of that line is selected. So "Copy" copies one word.
- **Reproduce:** on a Mac, select all in Read mode, click with the right button to the right of a short line, and copy.
- **Suggested fix:** in Rune: leave the selection as it is if it goes on over the end of that line.

## 204. On a Mac, Command and Backspace in Edit mode delete more than the line that is seen

- **Where:** `key_inner_on` in Rune's `rune-edit/src/input.rs`, which does not know where a line wraps for this key
- **Severity:** low: the key deletes on purpose, and an undo brings the text back
- **Found:** 2026-12-31
- **Problem:** the text goes back to the start of the paragraph, or to the last hard line break in it. Command and Left go
  only to the start of the line on the page, and so far should this key delete.
- **Reproduce:** on a Mac, put the caret in the third line of a paragraph that wraps, and press Command and Backspace.
- **Suggested fix:** ask Rune for the start of the line that is drawn, as for Up and Down, and delete to there.

## 205. A line without the `>` of its quote can stop a format or a link in the paragraph

- **Where:** `alone` in `crates/markdown/src/edit/alone.rs`
- **Severity:** low: nothing changes, and the line has to be only `=`, one `-`, or a row of dashes with `|`
- **Found:** 2026-12-31, by review
- **Problem:** the check of what an edit makes reads the lines of the paragraph without the quotes and items around them.
  A `===` that lacks its `>` is only text in the document, but there it makes a heading. So the edit is refused.
  Lines of words are no problem. Behind spaces this is old. Behind a tab, in a quote inside a list or another quote, it
  came with the fix of 190.
- **Reproduce:** make `a` bold in `- > ab`, with `  ===` or a tab and `===` in the next line.
- **Suggested fix:** read such a line as text that goes on, but still see a list or heading that the edit starts in it.

## 206. In Edit mode, a link whose text has a `|` can make a table of its line and the item below

- **Where:** `is_same_block` in `crates/markdown/src/edit/alone.rs`, which reads only the lines of the paragraph
- **Severity:** low: it needs an item that begins with a row of dashes, no text is lost, and an undo takes it back
- **Found:** 2026-12-31, by review. Not new: also in e84b821
- **Problem:** as in 53, `- |---|` is read as the dashes of a table whose header is the line above. A link gives that line
  the number of cells that it needs.
- **Reproduce:** open the lines `a` and `- |---|`, and make `a` a link with the text `x | y`: both are a table then.
- **Suggested fix:** write the `|` of a text as `\|` if the block is another one without that, or refuse the link.

## 207. In Edit mode, `*` as the new text of a link in italics shows as `***`

- **Where:** `relabel` in `crates/markdown/src/edit/link/block.rs`
- **Severity:** low: the wrong text is seen at once, and an undo takes it back
- **Found:** 2026-12-31, by review. Not new: also in e84b821
- **Problem:** the text is written between the marks around the old one, and `*` with them is no italic text. The
  only other way leaves out the link too. A backtick for the text of a link in code does the same.
- **Reproduce:** open `p [*a*](u) q`, and give the link the text `*`.
- **Suggested fix:** try one more way in `relabel`, which leaves out the marks inside the link but not the link.

## 208. In Edit mode, a click that opens a very wide formula can scroll it and put the caret at another sign

- **Where:** the click that waits in `crates/ui/src/page/formula/drawing.rs` (`Click::Window`)
- **Severity:** low: no text changes, and a second click is right
- **Found:** 2026-12-31, while the ground of an open formula was changed. Not new with that.
- **Problem:** the formula scrolls to its end before the places of its signs are there. The click then counts from where
  the formula is after that.
- **Reproduce:** write `$$\frac{x}{2}` with 60 times `+a` and `$$`, a line of its own that is wider than the page, choose
  Edit and click at its start: its end shows, with the caret in the middle.
- **Suggested fix:** keep the click as a place in the drawing, as for one that is open, or do not scroll while it waits.

## 209. The bullet of an item that begins with a quote is right of the bar of the quote

- **Where:** `mark_item` in `crates/render/src/lib.rs` for Read mode, `piece_el` in `crates/ui/src/page/draw.rs` for Edit mode
- **Severity:** low: only the look, and only of a quote right behind a bullet or a number
- **Found:** 2026-12-31
- **Problem:** both modes put the bullet in front of the text of the quote, at its indent. So the bar and then the bullet are
  seen, and the bullet is gray, as in a list in a quote. It belongs left of the bar.
- **Reproduce:** open a file with the line `- > a`.
- **Suggested fix:** draw the bullet at the indent of its item, in a place of its own beside the quote.

## 210. In Edit mode, the bar beside a new empty row can reach a little into another quote below it

- **Where:** `row_quotes` in `crates/ui/src/page/quotes.rs`
- **Severity:** low: only the look, about 7 points of a bar, until text is typed in the row
- **Found:** 2026-12-31
- **Problem:** for an empty row that is not written yet, the quotes around it are compared with those of the block below by
  their level only. If that block is in another quote of the same level, the bar goes on through the space between the two.
- **Reproduce:** open a file with the three lines `>> # b`, `>>> # b` and `- >a`, set the caret at the end of the second, and
  press Enter twice.
- **Suggested fix:** ask the text with the row written which quotes the block below shares with it, not only the row's own piece.

## 220. Mermaid can leave out a `\` that is `#92;` in a box with a line break or a tag

- **Where:** `stays` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: mostly in version 11.12.2, no text is lost, and the `#92;` is right for newer versions
- **Found:** 2026-12-26
- **Problem:** in a box with a `<br>` or a tag, Mermaid 11.12.2 reads `#92;` first, and then drops a `\` before a sign
  such as `.`. In a text with Markdown, and in `@{ }`, newer versions do so too. A `#92;` that stays keeps its bytes
  there, also when an edit brings the first line break or puts a sign behind it. Nagira shows the `\`.
- **Reproduce:** in `A["C:#92;.x y"]`, put a line break in place of the blank. The code is `A["C:#92;.x<br>y"]`, and
  Mermaid 11.12.2 shows `C:.x`. Or type a `\` at the end of `A[C:]`, then a line break and an `x`.
- **Suggested fix:** none. With `#92;#8203;` in its place each version shows it, but an edit changes only the bytes
  that it has to, and a `#92;` that was there is not written anew only to be shown.

## 221. A `\\` in the quotes of `@{ }` shows as two signs in a flowchart

- **Where:** the flowchart reader of the pinned Mermaid engine, and `signs_of` in `crates/markdown/src/flowchart/label.rs`
- **Severity:** low: the text shows a `\` too many, and no byte changes unless that text is edited
- **Found:** 2026-12-26
- **Problem:** what is in `@{ }` is YAML, where `\\` in quotes is one `\`. Mermaid shows one, Nagira shows two. When the
  text is edited, each of them is written as `#92;`, and then Mermaid shows two as well.
- **Reproduce:** open a flowchart with `A@{ label: "C:\\dir" }`. The box shows `C:\\dir`, Mermaid shows `C:\dir`.
- **Suggested fix:** give the engine such a text with one `#92;` for each pair, and read a pair as one sign in `signs_of`.

## 222. A text with an `@` right before the dashes of an arrow can be written so that Mermaid refuses the chart

- **Where:** `written` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: it needs an arrow without blanks whose text ends in an `@`
- **Found:** 2026-12-26
- **Problem:** to Mermaid all before an `@` can be the name of an arrow. A text that was one before gets no quotes, since
  Mermaid did not read such a chart. It does read this one, as an arrow without a text.
- **Reproduce:** change the text of `A e1@--my@--> B` to `my@b`. The code is `A e1@--my@b--> B`, an error for Mermaid.
- **Suggested fix:** give the text quotes there, as for `A e1@--my a@b--> B`, where they come.

## 223. A typed tag can be missing in Mermaid if a part of it was in the old text

- **Where:** the `<` in `written`, `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: it needs a tag, or half of one, in a text that had something like it
- **Found:** 2026-12-26
- **Problem:** a tag that is typed is written as text, but one that was there keeps its bytes. If just the closing tag was
  there, it stays a tag without a start, and Mermaid leaves it out. A tag without an end is kept too.
- **Reproduce:** change the text of `C["<b y="a">z</b>"]` to `<b>k</b>`. The code is `C["&lt;b>k</b>"]`, and Mermaid shows
  `<b>k`. Or change the text of `A ---|x <b| B` to `<b`: the code is `|<b|`, and Mermaid shows nothing.
- **Suggested fix:** keep a closing tag only if the tag that it ends is kept too, and no tag without an end at the start.

## 224. A second arrow from a box to itself hides the text of the first one in Mermaid 11

- **Where:** Mermaid 11.12.2 and 11.17.2. In Nagira: `Action::Connect` in `crates/markdown/src/flowchart/edit/insert.rs`
- **Severity:** low: the code is right, and Nagira, Mermaid 10.9.8 and 12.2.0 show both arrows with their texts
- **Found:** 2026-12-27
- **Problem:** Mermaid 11 gives all arrows from one box to itself the same number inside, so the last one takes the place
  of the others. The editor lets a box have several.
- **Reproduce:** draw an arrow from A to A in `A -->|x| A`. The code is `A -->|x| A` and `A --> A`, and Mermaid 11 shows
  no `x`.
- **Suggested fix:** none in the code. The editor could refuse the second one, or say that some versions do not show it.

## 225. In a chart with a box named `constructor`, an arrow can still be added that Mermaid 10 and 11 cannot draw

- **Where:** `has_taken_name` in `crates/markdown/src/flowchart/edit/faults.rs`
- **Severity:** low: it needs a box or a subgraph with a name that each JavaScript object has, and an arrow already
- **Found:** 2026-12-27
- **Problem:** Mermaid 11 draws nearly no chart with such a box and an arrow, so the first arrow is refused. It does draw
  where all arrows are within a subgraph, or where no arrow is at a box named `__proto__`. Then an arrow outside the
  subgraph, or at that box, is not refused. Mermaid 10.9.8 has the same fault, but draws more of these charts as long as
  no arrow is at such a box, so there are more arrows that it cannot draw. Mermaid 12.2.0 draws all of them that have no
  subgraph with such a name.
- **Reproduce:** add an arrow from A to `valueOf` in a chart with the lines `valueOf`, `subgraph s`, `A --> B` and `end`.
  In Mermaid 10.9.8: add one from `toString` to itself in a chart with the lines `toString` and `A --> B`.
- **Suggested fix:** count such arrows too, if such charts turn out to be written.

## 226. A comment behind a `;` can make Mermaid refuse a flowchart once a `style` before it is deleted

- **Where:** `cuts_of_line` in `crates/markdown/src/flowchart/edit/delete.rs`
- **Severity:** low: it needs more than one statement and a comment on the same line
- **Found:** 2026-12-27
- **Problem:** Mermaid knows a comment only at the start of a line, and refuses most others. Behind `style C fill:#eee;` it
  reads one as a part of the color. If that `style` goes with its box, the comment is behind something else.
- **Reproduce:** delete C in a chart with the line `B[One]; C; style C fill:#eee; %% note`. What is left is
  `B[One]; %% note`.
- **Suggested fix:** put the comment on a line of its own then, or refuse the edit.

## 227. In a code block with mixed line endings, a line can get the ending of a deleted one

- **Where:** `Fenced::joined` in `crates/markdown/src/edit/fenced.rs`
- **Severity:** low: it needs more than one kind of line ending in a block, and undo gives the first bytes
- **Found:** 2026-12-27
- **Problem:** two changes that touch are made one. If the end of a line goes and all of the last line below it, the line
  break between them goes and the one behind the last line stays, though it should be the other way round.
- **Reproduce:** delete B in a chart with the lines `C --> B` with LF and `B` with CR. What is left is `C` with CR.
- **Suggested fix:** do not join a change with one behind it that takes only whole lines.

## 228. Nothing can be deleted in a flowchart where a box and an arrow have the same name

- **Where:** `has_unclear_name` in `crates/markdown/src/flowchart/edit/delete.rs`
- **Severity:** low: names of arrows are rare, and few give one that a box has
- **Found:** 2026-12-27
- **Problem:** Mermaid takes some places of such a box for the arrow: its marks do not count there, or its class is that of the
  arrow too. So the delete is refused in the whole chart, and also if the last box before a named arrow is in its list
  twice.
- **Reproduce:** delete B in a chart with the lines `e1[One]` and `A e1@--> B`.
- **Suggested fix:** refuse only what has to do with the name, if such charts turn out to be written.

## 229. A text cannot mend an arrow with empty bars and two blanks

- **Where:** `with_text` in `crates/markdown/src/flowchart/edit/arrow.rs`
- **Severity:** low: Mermaid refuses such a chart before the edit too, and Nagira draws it before and after
- **Found:** 2026-12-27
- **Problem:** Mermaid refuses empty bars, and up to version 11 also more than one blank behind bars. A new text goes between
  the bars, but the blanks behind them stay, since they are no part of it. Mermaid 12.2.0 reads the chart then, and 10.9.8,
  11.12.2 and 11.17.2 do not.
- **Reproduce:** give the arrow in `A -->||  B` the text `x`. The code is `A -->|x|  B`.
- **Suggested fix:** take the blanks but the last one along where the bars were empty, as for an arrow without bars.

## 230. A flowchart where a subgraph has an arrow to itself cannot be edited

- **Where:** `has_loop` in `crates/markdown/src/flowchart/edit/faults.rs`
- **Severity:** low: such arrows are very rare, and nothing is lost
- **Found:** 2026-12-27
- **Problem:** Mermaid 11 cannot draw an arrow from a subgraph to itself if the subgraph is empty. Its rules for when one is
  empty are not those of this reader, and each rule that let some edits through also let one through that made a chart
  which cannot be drawn. So each edit of such a chart is refused, also one that would take the arrow away.
- **Reproduce:** change the text of A in a chart with the lines `s --> s`, `subgraph s`, `A` and `end`.
- **Suggested fix:** allow the edits after which the chart has no such arrow any more, if such charts turn out to be written.

## 231. Some arrows whose text has a tag with quote marks get no other line

- **Where:** `with_kind` in `crates/markdown/src/flowchart/edit/arrow.rs`
- **Severity:** low: the edit is refused, and nothing is changed
- **Found:** 2026-12-27
- **Problem:** a text without quotes that has a tag such as `<b class="k">` cannot be put in quotes, so it has to be safe without them between
  the new marks. It is not for a thick line, since Mermaid cannot read the `=` there, nor for a long dotted arrow, nor
  between a solid and a dotted line if the text has a `.` too.
- **Reproduce:** make the arrow in `A -- <b class="k">x</b> --> B` thick.
- **Suggested fix:** put the text in bars behind the arrow, if Mermaid reads it the same there.

## 232. A text of a flowchart that begins with `%%` and has a tag with quote marks gets no other shape or line

- **Where:** `lost_quotes` in `crates/markdown/src/flowchart/edit/faults.rs`
- **Severity:** low: it needs both in one text, the edit is refused, and nothing is changed
- **Found:** 2026-12-31
- **Problem:** the text is looked at without what is before it, so its `%%` is taken for the start of a comment line.
- **Reproduce:** make the arrow in `A -- %% <b k="1">x</b> --> B` dotted.
- **Suggested fix:** tell `lost_quotes` whether the text starts a line.

## 233. Quote marks and backticks in odd places of a flowchart text can show or hide in Mermaid after a new shape or line

- **Where:** `crates/markdown/src/flowchart/edit/marks.rs` and `arrow.rs` beside it
- **Severity:** low: such texts are rare, and Nagira shows the same before and after
- **Found:** 2026-12-31
- **Problem:** Mermaid shows `ab` for `D{"a"b}`. As a slanted box it is `D[/"#quot;a#quot;b"/]`, and Mermaid shows `"a"b`, as
  Nagira does. Empty quotes for Markdown, as in ``[/ "``"/]``, show as two backticks in slanted marks and as nothing in
  others. An arrow with these, ``A -->|"``"| B``, takes no new text.
- **Reproduce:** make D in `D{"a"b}` slanted, and compare it on mermaid.live.
- **Suggested fix:** none. Such texts are typing mistakes.

## 234. Blanks beside an `&` are written anew when a list of a flowchart is split

- **Where:** the split of a list for one arrow, `crates/markdown/src/flowchart/edit/arrow.rs`
- **Severity:** low: only blanks between the names of a list change, and only when that list is taken apart
- **Found:** 2026-12-31
- **Problem:** a list whose arrows need lines of their own is written with one blank on each side of its `&`.
- **Reproduce:** change the kind of one arrow in `B  &  A --> C` in a chart with a subgraph.
- **Suggested fix:** take the bytes between two names along where both stay side by side.

## 235. A box whose text is only quoted around a tag with quote marks can only become a rectangle

- **Where:** the reader, `crates/markdown/src/flowchart/statement.rs`: such a box is `Shape::Loose`
- **Severity:** low: the edit is refused, and nothing is changed
- **Found:** 2026-12-31
- **Problem:** in `A["<b k="1">x</b>"]` the reader ends the text at the second quote mark, and Mermaid does not.
- **Reproduce:** make A in that chart round.
- **Suggested fix:** let the reader leave out the quote marks of a tag, as `with_single_quotes` does.

## 236. In a flowchart with a lone CR, a deletion can write the line break of a blank line anew

- **Where:** the split of a replacement into lines, `crates/markdown/src/edit/fenced.rs`
- **Severity:** low: no line is lost or joined, it needs a lone CR beside an LF in one chart, and an undo brings it back
- **Found:** 2026-12-31
- **Problem:** if the line before the deleted one ends with a lone CR, and a blank line that ends with an LF is behind it,
  that LF becomes a CR and an LF, so that the two line breaks stay two.
- **Reproduce:** delete the box A of a chart in Edit mode where a line that ends with a CR is before `A[One]`, and a blank
  line with an LF after it.
- **Suggested fix:** keep the line break of the deleted line in place of that of the line before.

## 237. In Edit mode, deleting a diagram or a `math` block in a quote can write a space or a line that is not needed

- **Where:** `delete` in `crates/markdown/src/edit.rs`
- **Severity:** low: the text reads the same, and an undo brings the first bytes back
- **Found:** 2026-12-31
- **Problem:** a quote mark without a space behind it, as in ```` >```mermaid ````, is written as `> ` on the line that is
  left. And if the block was all of an item right below a link definition, an empty quote line comes in above the item.
- **Reproduce:** open a file with the lines ```` >```mermaid ````, `>pie` and ```` >``` ````, and choose "Delete diagram" in the
  right-click menu. What is left is `> `, not `>`.
- **Suggested fix:** keep the quote marks of the first line as they are, and add the empty line only below a paragraph.

## 238. Older versions of Mermaid draw no flowchart with two formulas in one line of a box

- **Where:** `unclear` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: versions 11.17 and newer draw it, no text is lost, and undo takes it back
- **Found:** 2026-12-31
- **Problem:** Mermaid 10.9.8 and 11.12.2 read from the first `$$` of a line to its last. With a second formula in that
  line, they read text as TeX, and draw nothing. Nagira shows both formulas as they are typed, and writes them without a
  note.
- **Reproduce:** in the box `A["$$x$$ and $$y$"]`, type a `$` at the end.
- **Suggested fix:** none, as newer versions are right. A line break between the formulas helps in the older ones.

## 239. Backticks around the text of an arrow show in Mermaid, and not in Nagira

- **Where:** the text of a label in `crates/markdown/src/flowchart/label.rs`
- **Severity:** low: only what is seen differs, and an edit keeps the backticks
- **Found:** 2026-12-31
- **Problem:** Nagira takes a pair of backticks around a text without quotes for marks and hides them. Mermaid 11.12.2
  does so only within quotes, and draws them here.
- **Reproduce:** ``A -->|`m`| B``. Nagira shows `m`, Mermaid shows `` `m` ``.
- **Suggested fix:** show them if there are no quotes. What is typed then has to keep its meaning in each version.

## 240. Mermaid draws icons and Markdown in a text of a flowchart, which Nagira shows as typed

- **Where:** the pinned Mermaid engine, and `is_harmless` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: only what Mermaid shows differs, and the bytes are what was typed
- **Found:** 2026-12-31
- **Problem:** a text such as `fa:fa-car x` is an icon and `x` in Mermaid, and `**b**`, `*a*` or `_i_` can be bold or
  italic, which depends on its version and on the quotes. Nagira shows the letters and writes them as they are, also
  when they are typed or pasted.
- **Reproduce:** paste `fa:fa-car x` into a box, and open the file on GitHub.
- **Suggested fix:** decide whether typed marks should show as letters everywhere. Then write a sign of each as a code.

## 241. A wrong formula in a text of a flowchart leaves nothing of the chart in Mermaid

- **Where:** `can_be_tex` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: no text is lost, and undo takes it back
- **Found:** 2026-12-31
- **Problem:** Mermaid draws nothing of a chart if TeX cannot read one of its formulas. Nagira refuses the signs that
  Mermaid itself would change there, but does not look for errors in the TeX, such as a bare `#`.
- **Reproduce:** paste `#fff` into the formula of a box `A["$$x^2$$"]`.
- **Suggested fix:** refuse a formula that the TeX engine of Nagira cannot read.

## 242. Mermaid can show a code as letters when the same sign before it is deleted

- **Where:** `aligned` in `crates/markdown/src/flowchart/edit/text/old.rs`
- **Severity:** low: it needs a text that begins with such a sign alone, a line break, and a code with the same first
  sign
- **Found:** 2026-12-31
- **Problem:** the new text keeps the code of the deleted sign in place of the first sign of the code behind it. Nagira
  shows the same text either way, but Mermaid shows `#9829;` instead of the heart.
- **Reproduce:** in a box `A["#35;<br>#9829; a"]`, select the first `#` and type a space. The file gets
  `#35;9829; a` instead of `#9829; a`.
- **Suggested fix:** let `aligned` prefer a whole code to its first sign.

## 243. Mermaid refuses some code without boxes that counts as empty in Nagira

- **Where:** the comments and the front matter in `crates/markdown/src/flowchart/lines.rs`
- **Severity:** low: no text is lost, and Nagira draws the chart. Other apps show an error
- **Found:** 2027-01-01
- **Problem:** a line with only `%%` is no comment in Mermaid, and a blank behind it makes it one. Front matter is also
  not read by Mermaid if it is behind a blank line or a comment, has an indented end, or has nothing between its lines.
  A line with only U+0085 is not blank there. Nagira skips all of these. So it shows "Empty diagram", and the first box
  makes a chart that Mermaid does not read.
- **Reproduce:** make a `mermaid` block with the one line `%%`, click the plus in Edit mode, and open the file on
  GitHub.
- **Suggested fix:** read these lines as Mermaid does, and show the reason in place of the plus.

## 244. Typing at the end of a flowchart text that ends in two or more line breaks writes one more

- **Where:** `aligned` in `crates/markdown/src/flowchart/edit/text/old.rs`
- **Severity:** low
- **Found:** 2027-01-01
- **Problem:** the field shows all breaks but the last, and the code counts all of them as not seen. So a letter at the
  end of `a<br><br>` gives `a<br>x<br><br>`, with one break more than needed. No text is lost. The first Undo changes
  nothing, and the next ones bring the old code back.
- **Reproduce:** select the box of `A[a<br><br>]` in Edit mode and type `x`.
- **Suggested fix:** let `seen` and the text of a part agree on which breaks at the end show.

## 245. The plus on a selected box can cover its text or be cut off

- **Where:** `plus_size` in `crates/ui/src/page/diagram/find.rs` and `reveal_part` in
  `crates/ui/src/page/diagram/actions.rs`
- **Severity:** low: it only looks so, and a click on it works
- **Found:** 2027-01-01
- **Problem:** the plus keeps its size when the page is made smaller, so that it can be hit. At a zoom of 50 % it covers
  a part of a short text. And in a diagram that scrolls sideways, a key scrolls only to the box itself. At the edge the
  half of the plus and the side of the frame are cut off.
- **Reproduce:** select a box of `flowchart TD` at 50 %. For the other one, set 300 %, go to the last box of a chart
  that is wider than the page with Tab.
- **Suggested fix:** put the plus outside of a small box, and scroll to the box with room around it.

## 246. A click on the plus of a box right as an input method begins adds no box

- **Where:** `page/mouse.rs` and `page/diagram/actions.rs` in `crates/ui/src`
- **Severity:** low: the composed text is written, and a second click adds the box
- **Found:** 2027-01-01
- **Problem:** the plus goes away once a text is composed. A click in the moment before the next frame still hits it. It
  ends the composing, and then the press is no longer one on the plus.
- **Reproduce:** only in a test: select a box, begin to compose, and click where the plus was before the next frame.
- **Suggested fix:** remember the press on the plus until the composed text is written.

## 247. The text of an unseen arrow from a box to itself is not drawn

- **Where:** Rune's `rune-mermaid` crate, which draws the diagrams
- **Severity:** low: nothing else is missing, and the text stays in the file
- **Found:** 2027-01-01, with the upgrade of Rune
- **Problem:** the engine gives an arrow that is not seen no place if both of its ends are the same box, so its text has
  none either. Mermaid 11.12.2 draws the text. Between two boxes it is drawn here too.
- **Reproduce:** open a flowchart with the line `A ~~~|text| A`.
- **Suggested fix:** report it to Rune.

## 248. A subgraph without a direction can run to another side than in Mermaid

- **Where:** Rune's `rune-mermaid` crate, `src/layout/nested.rs`
- **Severity:** low: all is drawn, and the plus and the keys of Edit mode follow the drawing
- **Found:** 2027-01-01
- **Problem:** if no arrow goes from inside a subgraph to outside it, Mermaid 11.12.2 draws it by itself. Without a
  `direction` line it then runs down in a chart to the right, and to the right in some charts that run down. Here it
  runs as what is around it. One with a `direction` line is the same in both.
- **Reproduce:** open `flowchart LR` with a subgraph `s` that has `A --> B` in it, and an arrow `X --> s`. A and B are
  beside each other here, and below each other in Mermaid.
- **Suggested fix:** report it to Rune.

## 249. In a very wide flowchart with many dotted arrows, a click does not select the last of them

- **Where:** `ink` and `shaft` in `crates/ui/src/diagrams/places.rs`, and `MAX_SCENE_DASH_STEPS` in Rune's
  `rune-mermaid` crate, `src/canvas/builder.rs`
- **Severity:** low: all arrows are drawn, and no text changes by itself. A click on such an arrow can select another
  one that is within reach, which is seen before anything is done with it
- **Found:** 2027-01-01, with the upgrade of Rune
- **Problem:** the places of the arrows come from the elements of the engine, which have each dash as a line of its own.
  Since the upgrade all dashes of a drawing share one limit of 65,536 steps, where each line had 20,000. The arrows
  after it have no line there, and one has only the start of it. The SVG has all of them.
- **Reproduce:** open a flowchart that runs down, with the 100 arrows `A -.-> B0[Box 0]` to `A -.-> B99[Box 99]`. 19 of
  them have no line in `Places`, and with longer texts in the boxes 77.
- **Suggested fix:** take the lines of dotted arrows from the SVG, which has each as one line, or ask Rune for elements
  with dashed lines.

## 250. Line breaks become spaces in a link address or a code tag when they come in by other ways than a paste

- **Where:** the address in `crates/ui/src/form.rs` and the tag in `crates/ui/src/page/code.rs`, and `sanitize_with` in
  Rune's `rune-edit` crate, `src/replace.rs`
- **Severity:** low: the space is seen in the field, for an address before anything is written
- **Found:** 2027-01-01, with the upgrade of Rune
- **Problem:** Rune puts a space for line breaks in a field of one line, where it left them out before. A paste into the
  address takes them out. Text that is dropped there, or comes from an input method or an assistive tool, keeps the
  space. In the tag of a code block these give `a b` for two lines, and so does a paste while text is composed, where
  the first line alone should come in.
- **Reproduce:** drop `http://a.b/c`, a line break and `d` on the address in the form of a link.
- **Suggested fix:** ask Rune for a hook that sees all text before it goes into a field.

## 251. What a screen reader on Linux puts in or cuts exactly at the caret can take the selection along

- **Where:** `Page::take_set` and `Page::follow_caret` in `crates/ui/src/page/input.rs`, and `Page::follow_text` in
  `crates/ui/src/page/diagram/typing.rs`
- **Severity:** low: only with several blocks selected, an undo brings all back, and what was cut is on the clipboard
- **Found:** 2027-01-01, with the upgrade of Rune, which has these actions since then
- **Problem:** while several blocks are selected, text that a tool puts in exactly where the caret is takes the place of
  the selection, as typed text does, and a cut that starts exactly there takes all up to its end. To the app, these look
  the same as an action that replaces what is selected, and as Shift with an arrow key. At any other place they are
  right, unless only hidden text is between it and the caret.
  On a selected part of a flowchart whose text is not open, a paste goes to the end of the text, and a cut of a part of
  it does nothing.
- **Reproduce:** select all blocks in Edit mode, and insert a letter at the caret through AT-SPI's `EditableText`.
- **Suggested fix:** ask Rune to say which action an edit or a selection comes from.

## 252. A comment pasted on a line of its own into `\text{}` can take a space along

- **Where:** `as_one_line` in `crates/ui/src/page/formula/typing.rs`
- **Severity:** low: one space less in the drawing, only for a comment between two line breaks within `\text{}`
- **Found:** 2027-01-02, by `a_paste_in_one_line_draws_the_same`, which finds it once in many runs. It is older than
  that
- **Problem:** a paste into a formula leaves out its comments. In `\text{` the line break before the comment is a space,
  and it goes with the comment.
- **Reproduce:** paste a line break and `%` between `\text{a` and a line break with `b}`.
- **Suggested fix:** keep one space for the line break before a comment that is left out.
