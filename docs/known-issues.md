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
