# Known issues

Bugs and problems found outside the scope of the work in progress, to be fixed later. Remove an entry when
it's fixed (reference it in the fix commit).

Each entry has a number that stays with it. A new entry takes the next one, and the numbers of removed
entries are not used again.

Next number: 94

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

- **Where:** upstream Rune at `8a0a7bd` (`rune-el` text input under a scroll viewport)
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** Plain `text` children of a scroll column are culled: 5,798 of them scroll at about 2 ms a
  frame. The same count of `text_input`s costs 250 to 320 ms a frame while scrolling, even though only
  about 30 are on screen. The idle frame costs 0.3 ms, so the cost is in scrolling. The cost is in the
  input itself: a bare input with no overlay, no handlers and no label is as slow.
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
  size, which virtualized scrolling (M2) is meant to remove. One worker does the jobs in order, so a
  network folder that stops answering holds back the saves and loads behind it.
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
  in the code.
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
  takes about 2 ms in a table of 20 rows and 5 columns, 15 ms in one of 200 rows and 195 ms in one of 1,000 rows. Nine
  tenths of that are in Rune. Leaving out the cells that did not change (`rune::memo`) saves only a quarter.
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
  what the line says is missing. Mermaid shows an error instead.
- **Reproduce:** open a closed `mermaid` fence with the lines `flowchart TD`, `A[One] --> B[Two]` and
  `this is not a line` in Read mode. The two boxes are drawn, and nothing tells of the last line.
- **Suggested fix:** ask Rune to report the lines that were left out. Then show them under the drawing, like the reason
  why a diagram is not drawn.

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
  Mermaid's drawing and none here, and so does `style A,B`, which is a style for both here. After `direction LR` or
  `accTitle:` Mermaid does not read the rest of the line.
  `A---oB` ends at the box `B` with a round head in Mermaid, and at the box `oB` here. The text of
  `A -- no--> B` is `n` there. An edit beside such a letter can leave a chart that Mermaid refuses. Behind an arrow
  named `e1`, all of `e1@{ label: "L" } & A` is a setting of that arrow here, and Mermaid also reads the box `A`. An
  empty subgraph `t` that a chain in the subgraph `s` names is in `s` for Mermaid, and here only if its lines are
  there. With a blank behind it, as in `subgraph s `, Mermaid takes the name only for a title.
- **Reproduce:** open a flowchart with the line `A&B --> C`, and compare it with the same one on mermaid.live.
- **Suggested fix:** report it to Rune.

## 75. In Edit mode, code by indent that opens an item can leave it when its first lines get blank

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

## 90. In Edit mode, the caret goes past the tab when a letter is typed before a definition in a quote in an item

- **Where:** `Spot::code_lines` in `crates/markdown/src/edit/code_line.rs`
- **Severity:** low: the letter is written in the right place, but the next key acts one character further on
- **Found:** 2026-12-26, by the random test `a_letter_typed_in_code_and_taken_back_changes_nothing`
- **Problem:** the column where the markers of the line end is taken from the line before the edit. A tab behind the `>`
  is partly in it. With the letter before that tab, the column is behind the letter, and the caret one character more.
- **Reproduce:** open the line `1. >`, a tab and `[a]: x` in Edit mode, put the caret before the tab, type `x` and press
  Backspace. The tab goes and the `x` stays.
- **Suggested fix:** for the caret, take the end of the markers from what is before the edit on the line.

## 91. Mermaid can leave out a `\` that is `#92;` in a box with a line break or a tag

- **Where:** `stays` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: mostly in version 11.12.2, and the bytes of the `#92;` are those of the user
- **Found:** 2026-12-26
- **Problem:** in a box with a `<br>` or a tag, Mermaid 11.12.2 reads `#92;` first, and then drops a `\` before a sign
  such as `.`. In a text with Markdown newer versions do so too. A `#92;` that stays keeps its bytes there, also when
  an edit brings the first line break or puts a sign behind it. Nagira shows the `\`.
- **Reproduce:** in `A["C:#92;.x y"]`, put a line break in place of the blank. The code is `A["C:#92;.x<br>y"]`, and
  Mermaid 11.12.2 shows `C:.x`.
- **Suggested fix:** none. With `#92;#8203;` in its place each version shows it, but an edit changes only the bytes
  that it has to, and a `#92;` that was there is not written anew only to be shown.

## 92. A `\\` in the quotes of `@{ }` shows as two signs in a flowchart

- **Where:** the flowchart reader of the pinned Mermaid engine, and `signs_of` in `crates/markdown/src/flowchart/label.rs`
- **Severity:** low: the text shows a `\` too many, and no byte changes unless that text is edited
- **Found:** 2026-12-26
- **Problem:** what is in `@{ }` is YAML, where `\\` in quotes is one `\`. Mermaid shows one, Nagira shows two. When the
  text is edited, each of them is written as `#92;`, and then Mermaid shows two as well.
- **Reproduce:** open a flowchart with `A@{ label: "C:\\dir" }`. The box shows `C:\\dir`, Mermaid shows `C:\dir`.
- **Suggested fix:** give the engine such a text with one `#92;` for each pair, and read a pair as one sign in `signs_of`.

## 93. A text with an `@` right before the dashes of an arrow can be written so that Mermaid refuses the chart

- **Where:** `written` in `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: it needs an arrow without blanks whose text ends in an `@`
- **Found:** 2026-12-26
- **Problem:** to Mermaid all before an `@` can be the name of an arrow. A text that was one before gets no quotes, since
  Mermaid did not read such a chart. It does read this one, as an arrow without a text.
- **Reproduce:** change the text of `A e1@--my@--> B` to `my@b`. The code is `A e1@--my@b--> B`, an error for Mermaid.
- **Suggested fix:** give the text quotes there, as for `A e1@--my a@b--> B`, where they come.

## 94. A typed tag can be missing in Mermaid if a part of it was in the old text

- **Where:** the `<` in `written`, `crates/markdown/src/flowchart/edit/text.rs`
- **Severity:** low: it needs a tag, or half of one, in a text that had something like it
- **Found:** 2026-12-26
- **Problem:** a tag that is typed is written as text, but one that was there keeps its bytes. If just the closing tag was
  there, it stays a tag without a start, and Mermaid leaves it out. A tag without an end is kept too.
- **Reproduce:** change the text of `C["<b y="a">z</b>"]` to `<b>k</b>`. The code is `C["&lt;b>k</b>"]`, and Mermaid shows
  `<b>k`. Or change the text of `A ---|x <b| B` to `<b`: the code is `|<b|`, and Mermaid shows nothing.
- **Suggested fix:** keep a closing tag only if the tag that it ends is kept too, and no tag without an end at the start.

## 95. A second arrow from a box to itself hides the text of the first one in Mermaid 11

- **Where:** Mermaid 11.12.2 and 11.17.2. In Nagira: `Action::Connect` in `crates/markdown/src/flowchart/edit/insert.rs`
- **Severity:** low: the code is right, and Nagira, Mermaid 10.9.8 and 12.2.0 show both arrows with their texts
- **Found:** 2026-12-27
- **Problem:** Mermaid 11 gives all arrows from one box to itself the same number inside, so the last one takes the place
  of the others. The editor lets a box have several.
- **Reproduce:** draw an arrow from A to A in `A -->|x| A`. The code is `A -->|x| A` and `A --> A`, and Mermaid 11 shows
  no `x`.
- **Suggested fix:** none in the code. The editor could refuse the second one, or say that some versions do not show it.

## 130. In a chart with a box named `constructor`, an arrow can still be added that Mermaid 10 and 11 cannot draw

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

## 131. A comment behind a `;` can make Mermaid refuse a flowchart once a `style` before it is deleted

- **Where:** `cuts_of_line` in `crates/markdown/src/flowchart/edit/delete.rs`
- **Severity:** low: it needs more than one statement and a comment on the same line
- **Found:** 2026-12-27
- **Problem:** Mermaid knows a comment only at the start of a line, and refuses most others. Behind `style C fill:#eee;` it
  reads one as a part of the color. If that `style` goes with its box, the comment is behind something else.
- **Reproduce:** delete C in a chart with the line `B[One]; C; style C fill:#eee; %% note`. What is left is
  `B[One]; %% note`.
- **Suggested fix:** put the comment on a line of its own then, or refuse the edit.

## 132. In a code block with mixed line endings, a line can get the ending of a deleted one

- **Where:** `Fenced::joined` in `crates/markdown/src/edit/fenced.rs`
- **Severity:** low: it needs more than one kind of line ending in a block, and undo gives the first bytes
- **Found:** 2026-12-27
- **Problem:** two changes that touch are made one. If the end of a line goes and all of the last line below it, the line
  break between them goes and the one behind the last line stays, though it should be the other way round.
- **Reproduce:** delete B in a chart with the lines `C --> B` with LF and `B` with CR. What is left is `C` with CR.
- **Suggested fix:** do not join a change with one behind it that takes only whole lines.

## 133. Nothing can be deleted in a flowchart where a box and an arrow have the same name

- **Where:** `has_unclear_name` in `crates/markdown/src/flowchart/edit/delete.rs`
- **Severity:** low: names of arrows are rare, and few give one that a box has
- **Found:** 2026-12-27
- **Problem:** Mermaid takes some places of such a box for the arrow: its marks do not count there, or its class is that of the
  arrow too. So the delete is refused in the whole chart, and also if the last box before a named arrow is in its list
  twice.
- **Reproduce:** delete B in a chart with the lines `e1[One]` and `A e1@--> B`.
- **Suggested fix:** refuse only what has to do with the name, if such charts turn out to be written.

## 134. A text cannot mend an arrow with empty bars and two blanks

- **Where:** `with_text` in `crates/markdown/src/flowchart/edit/arrow.rs`
- **Severity:** low: Mermaid refuses such a chart before the edit too, and Nagira draws it before and after
- **Found:** 2026-12-27
- **Problem:** Mermaid refuses empty bars, and up to version 11 also more than one blank behind bars. A new text goes between
  the bars, but the blanks behind them stay, since they are no part of it. Mermaid 12.2.0 reads the chart then, and 10.9.8,
  11.12.2 and 11.17.2 do not.
- **Reproduce:** give the arrow in `A -->||  B` the text `x`. The code is `A -->|x|  B`.
- **Suggested fix:** take the blanks but the last one along where the bars were empty, as for an arrow without bars.

## 135. A flowchart where a subgraph has an arrow to itself cannot be edited

- **Where:** `has_loop` in `crates/markdown/src/flowchart/edit/faults.rs`
- **Severity:** low: such arrows are very rare, and nothing is lost
- **Found:** 2026-12-27
- **Problem:** Mermaid 11 cannot draw an arrow from a subgraph to itself if the subgraph is empty. Its rules for when one is
  empty are not those of this reader, and each rule that let some edits through also let one through that made a chart
  which cannot be drawn. So each edit of such a chart is refused, also one that would take the arrow away.
- **Reproduce:** change the text of A in a chart with the lines `s --> s`, `subgraph s`, `A` and `end`.
- **Suggested fix:** allow the edits after which the chart has no such arrow any more, if such charts turn out to be written.

## 136. Some arrows whose text has a tag with quote marks get no other line

- **Where:** `with_kind` in `crates/markdown/src/flowchart/edit/arrow.rs`
- **Severity:** low: the edit is refused, and nothing is changed
- **Found:** 2026-12-27
- **Problem:** a text with a tag such as `<b class="k">` cannot be put in quotes, so it has to be safe without them between
  the new marks. It is not for a thick line, since Mermaid cannot read the `=` there, nor for a long dotted arrow, nor
  between a solid and a dotted line if the text has a `.` too.
- **Reproduce:** make the arrow in `A -- <b class="k">x</b> --> B` thick.
- **Suggested fix:** put the text in bars behind the arrow, if Mermaid reads it the same there.
