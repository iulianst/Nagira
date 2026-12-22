# Known issues

Bugs and problems found outside the scope of the work in progress, to be fixed later. Remove an entry when
it's fixed (reference it in the fix commit).

Each entry has a number that stays with it. A new entry takes the next one, and the numbers of removed
entries are not used again.

Next number: 12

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
  measured in [docs/spikes/2026-12-21-block-fields.md](spikes/2026-12-21-block-fields.md). That is the M3
  editing model.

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

- **Where:** upstream `ratex-layout` 0.1.16 (math engine chosen in spike 3); Nagira's math renderer when it
  exists (M4)
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** `\tag{1}` is placed right after the formula, as `x(1)`, instead of right-aligned as an
  equation number. Formulas with `\tag` look wrong, and the rest of the formula renders correctly.
- **Reproduce:** render `x \tag{1}` with `ratex-layout` 0.1.16 (`spikes/math-render`, `--png`), see
  `43.png`.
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

## 6. Cmd+Shift+3 is the macOS screenshot shortcut

- **Where:** `crates/ui/src/mode.rs`, the Edit (WYSIWYG) mode shortcut
- **Severity:** low
- **Found:** 2026-12-21
- **Problem:** on macOS the mode shortcut for Edit (WYSIWYG) is Cmd+Shift+3, which the system uses for
  a full-screen screenshot. The system usually takes the key before the app sees it, so the shortcut does
  nothing there (the mode menu still works).
- **Reproduce:** on macOS, press Cmd+Shift+3 with a document open.
- **Suggested fix:** pick another chord for Edit (WYSIWYG) when that mode is built, or leave it on the
  menu only on macOS.

## 7. File reads, writes and parsing run on the UI thread

- **Where:** `crates/ui/src/files.rs` (`load_file`, also the reload on change) and `crates/ui/src/edits.rs`
  (`save`, `reload`); parsing in `crates/render`
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** opening, reloading and saving a file, and parsing it when leaving Source Edit, all run on
  the UI thread. On a 20,000-line file in a release build, opening takes about 25 ms, switching to Source
  Edit about 30 ms, a save about 2 ms, and the first Read frame about 250 ms. The first frame is the
  cost that virtualized scrolling (M2) is meant to remove; the others grow with file size. Since 2026-12-22 every write is synced to disk, the open-file
  list and the settings included. On a local Windows disk a save measured about 1 ms for 200 bytes and
  for 1 MB (release build, median of 50); network and roaming folders are not measured and can stall the
  window for longer.
- **Reproduce:** open a file of 20,000 lines or more, and switch between modes or save.
- **Suggested fix:** move file I/O and parsing to a worker thread and apply the result on the UI thread,
  with the M2 virtualization for the first-frame cost.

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

## 9. Saving does not keep hard links, ownership or extended attributes

- **Where:** `crates/core/src/save.rs`, `replace`
- **Severity:** low
- **Found:** 2026-12-22
- **Problem:** a save puts a new file in place of the old one, so another hard link to the old file keeps
  the old text, and the new file belongs to the user who saved, without the old file's ACLs or extended
  attributes. Writing in place would keep them but could leave a damaged file after a crash.
- **Reproduce:** `ln a.md b.md`, edit and save `a.md`, then read `b.md`.
- **Suggested fix:** copy ownership and attributes through the platform crate; leave hard links as they are.

## 10. Task list checkboxes are not drawn

- **Where:** `crates/markdown/src/lib.rs`, `parse` (`Event::TaskListMarker` is discarded)
- **Severity:** medium
- **Found:** 2026-12-22
- **Problem:** `- [x] done` shows as `• done`, so checked and unchecked tasks look the same in Read.
- **Reproduce:** open a file holding `- [ ] a` and `- [x] b`.
- **Suggested fix:** carry the state on the list item and draw it beside the marker.

## 11. Line breaks typed by a mobile keyboard may not take the document's style

- **Where:** `crates/ui/src/source.rs`
- **Severity:** medium
- **Found:** 2026-12-22
- **Problem:** Enter, paste and drop write the document's line ending. A line break that an on-screen
  keyboard or an input method commits as text, or a custom macOS key binding, does not pass through them
  and may add a bare LF to a CRLF file. Not observed; no mobile editor build has been tried.
- **Reproduce:** on Android or iOS, type a line break in a CRLF file in Source Edit and save.
- **Suggested fix:** repair inserted bare LFs after input of those causes, as `Document::repair_drop` does
  after a drop.

