# Spec: opening a document on Android

The second half of M2 item 6 of the [roadmap](../plans/2026-12-19-development-roadmap.md), on Android. iOS has no
app yet.

## Goal

A person can open a Markdown file from their phone, or from a cloud folder the phone offers, and read it.

## Behavior

- On a phone the top toolbar has an open button. It shows the system's document picker.
- The picked document is shown read-only, from its top, with its name in the document's toolbar. Cancelling
  keeps the shown document.
- Until a document is picked, the bundled test document is shown.
- The file panel and its toggle are not shown on a phone: a picked document has no path to list, and the panel
  leaves the text a sliver.
- The document is read on the file worker, not on the UI thread. Its bytes are only read, never written.
- A file that is not UTF-8, is larger than 64 MiB or cannot be read gives the usual "cannot open" message and
  keeps the shown document. The limit keeps a wrongly picked video from using up the memory.
- The picker offers every file: Android reports Markdown files under several types, and a filter would grey some
  of them out.

## How

Rune shows the picker (`Tx::pick_file`) and hands back a handle that reads the document. Only `nagira-ui` talks to
Rune, so the picker lives there and not in `nagira-platform`. `nagira-core` checks the bytes as it does for a file.
The desktop keeps its path-based dialog.

## Acceptance

1. Headless tests: picking shows the document and its name; cancelling, a file that is not UTF-8 and a file over
   the limit keep what was shown; the desktop toolbar has no open button.
2. On a phone: pick a `.md` file from Downloads and read it.
3. fmt, clippy and tests are clean on the workspace.

## Out of scope

- Editing and saving a picked document, and reloading it when it changes.
- A list of recent documents, and keeping the choice across restarts ([known issue 8](../known-issues.md)).
- Opening a file from another app ("Open with").
