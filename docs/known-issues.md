# Known issues

Bugs and problems found outside the scope of the work in progress, to be fixed later. Remove an entry when
it's fixed (reference it in the fix commit).

Entry format:

```markdown
## <short title>

- **Where:** file and line, or area
- **Severity:** critical / high / medium / low
- **Found:** YYYY-MM-DD
- **Problem:** what's wrong
- **Reproduce:** steps or a failing input
- **Suggested fix:** if known
```

## FindWindowW misses a window whose title matches exactly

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

## List marker is missing when a list item starts with a table

- **Where:** `crates/render/src/lib.rs`, list handling in `push_blocks`
- **Severity:** low
- **Found:** 2026-12-20
- **Problem:** List markers are prefixed onto the first display row of each list item. When that first
  block is a table, there is no row to prefix, so the bullet or number is not drawn (the table itself is
  indented correctly).
- **Reproduce:** render `- | a | b |\n  | --- | --- |\n  | 1 | 2 |\n`; the table shows without a bullet.
- **Suggested fix:** carry list markers as their own display metadata or item and draw them beside the
  first block of the item, instead of prepending text to a row.

## Settings and open files are not saved on Android and iOS

- **Where:** `crates/core/src/lib.rs`, `config_dir`
- **Severity:** medium
- **Found:** 2026-12-21
- **Problem:** the config folder is looked up from `APPDATA`, `HOME` or `XDG_CONFIG_HOME`. Android and iOS
  have no such variables set for the app, so `config_dir` returns `None`: the theme and accent choices and
  the list of open files last only until the app closes.
- **Reproduce:** on Android or iOS, pick a theme and open a file, close the app and open it again.
- **Suggested fix:** take the app's data folder from the platform (the Android app files directory, the iOS
  Application Support folder) and pass it in from the platform glue, instead of reading environment
  variables.
