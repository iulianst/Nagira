# The header of a code block

Date: 2026-12-26. Status: **built** (2026-12-26). The parts under [What is approved](#what-is-approved) are the owner's.
The rest settles what they leave open. It was looked at in pictures only. A phone, a screen reader and a real window are
left to a person.

## Intent

Each code block says its language, and one click copies its code. In Edit mode the language is changed right there.

## What is approved

- The tag with the language and the copy icon are on a thin line of their own at the top of the card, the tag left and
  the icon right. So they never cover code. Blocks get slightly taller.
- The tag has the language as it is written in the file (`rs` stays `rs`), or `<>` if there is none, in both modes.
- In Read mode the tag is only a label. In Edit mode the mouse is a hand over it, and a click makes it a small text
  field. Enter or a click elsewhere saves, Escape cancels, and clearing it removes the language. Only the language
  changes in the file.
- After a typed ` ``` `, the language that is typed next goes into the tag, not onto a line of its own as before.
- **Language of the code** in the menus opens the tag. The form that it opened goes away.
- The copy icon always shows, with a hand, in both modes. It copies the whole code without fences, `>` marks and the
  indents of items. Then it is a check mark for a moment.
- Code without a fence has only the icon: indented code, raw HTML and front matter. Drawn diagrams and formulas have
  neither.

## The line

- It is 28 points high, and higher with the zoom, never lower. The code starts right below it, with room for one line if
  it is empty. A block is about 20 points taller than before. One cut into pieces in Edit mode has one line, at its top.
- The tag has the font and size of the code, in the color of secondary text: a contrast of 6.0 on the light card and 6.8
  on the dark one. The icon has that color too, and the tint of the other icon buttons under the mouse.
- A name that has no room ends in `…`, as does one of more than 64 characters, of which the first 64 show. The icon
  always keeps its place.
- What is shown as code because it cannot be drawn, or is not drawn yet, has both. So have the `mermaid` and `math`
  blocks of Edit mode, as long as they are code there. The line comes and goes with the card. A selection of the code
  stays then, as before. The estimated height of rows that are not built stays.

## What the tag says

**The name** is in what follows the fence on its line, taken as it is written. Escapes and entities are not decoded:
`c\+\+` shows `c`. The parser decodes them, so Read mode has to take the line from the text. The name is the first word.
`{` and `.` at its start are left out, and it ends before the first character that is not a letter or digit of any
script or one of `+ # - _ .`. There is no name, and the tag is `<>`, if nothing is left, if a `=` with a quotation mark
comes right after it, as in `title="a"`, or if it was in `{` and does not start with a letter, as in `{1,3}` and
`{#id .python}`.

| After the fence | Tag |
|---|---|
| `rs`, `rust {1,3}`, `rust,ignore`, `rust title="a"` | `rs`, then `rust` |
| `{.python}`, `python=12`, `{r, echo=FALSE}`, `js:app.js`, `Objective-C` | `python` twice, `r`, `js`, `Objective-C` |
| nothing, only blanks, `{1,3}`, `title="a"`, `{#id .python}` | `<>` |

The colors use the same rule, so the tag is the name that they go by. Four odd cases lose the colors they had: a letter
outside ASCII right behind a name, a name with escapes, which counted in Read mode so far, `{1c}`, and `diff="a"`.

## Changing the language in Edit mode

**The open tag** is a field of one line, which scrolls sideways. It has all that follows the fence. A click on the
closed tag and the menu command select the name, all of it if it is long. Nothing else that opens the tag does. So
typing replaces the name, and the rest (`{1,3}`, `title="a"`, blanks) stays byte for byte and in sight. Without a name
the caret is at the start, and before `title="a"` a blank has to be typed too. A field with the name alone would hide
that clearing `rust` in `rust ignore` makes `ignore` the language.

It is the field that the line of a fence has had so far, at another place. Each key goes into the document at once. So
undo, input methods, the colors, the mark for unsaved changes, saving, going to another mode, closing, and a file that
changes on disk work as in other text, and none of them can lose what was typed.

**It opens** with any click on the tag, with the menu command, which scrolls to it, and with an edit that leaves
the caret on the line of a fence, such as typing or pasting one. The arrows go past it, as past the line so far. Only a
fence that is the last line of its block has no other place for the caret, so they and a click on the code go to its
tag, as before. When a page opens, a file is read again, or a step of Source Edit is undone or redone, the tag is open
if the caret is right behind a fence or further on that line. A caret further left, as at the start of a document,
goes to the start of the code, and what is selected stays. **It closes** when the caret goes anywhere else.

| In the open tag | |
|---|---|
| Enter, Shift+Enter, Tab | The caret goes to the start of the code |
| Escape | As Enter, and what followed the fence when the tag was opened is there again, as one step of undo |
| Home, End, Left, Right | Move in the field. Left and Right at its ends, Up and Down go on in the page, as before |
| Ctrl+A | Selects what is in the field, and not the document |
| Shift with a key, a drag | Select in the field, and over its ends the blocks beside it. Then all keys are as before |
| Shift+Tab, Backspace at the start, Delete at the end | Nothing |
| A click beside the tag on the line | The caret goes to the start of the code |

- Where there is no line of code, the first three keys make one, as Enter did. But they do not delete what is selected,
  which is the name after a click. If the fence is the last line of its block, Escape leaves the caret in the tag, and
  Backspace at the start deletes from the fence, as before.
- **Escape gives the document as it was when the tag was opened.** So the old name is known only as long as the caret
  stays in the tag and nothing outside of it changes. A box, number, list, quote or indent that changes around the code
  is no such change, and is kept. After anything else the tag is a new one, with what is there then: also when the caret
  went elsewhere and came back, and when the fence was text for a while or got another length.
- The commands for lists and quotes, and Paragraph, take the code with the caret in its tag, also with the name selected.
  Lists and quotes leave the tag open and the name selected.
- When an edit leaves an item without text right above code of the same item, the caret is in the tag. Until it
  moves, all keys and what is typed are for the item, as before.
- **After typing a fence** all keys do what they did on its line: Enter writes the end of the code, one more backtick
  makes the fence longer, a backtick after other text makes it text again, and Backspace in the empty tag takes the last
  backtick. Only Escape is new: what was behind the fence when it was typed is there again, and the caret stays. This
  ends when the caret leaves the line.
- **What a fence cannot have** is not taken, and the field stays as it is: a backtick after a fence of backticks, or an
  edit after which the fence would be longer, such as a `~` right behind `~~~`. Of pasted text with several lines the
  first line is taken, and nothing if that is empty. Right after typing a fence all are, as before: the first behind the
  fence, the rest as code. Blanks are taken: the name ends there. At the end they stay as typed.
- `mermaid` or `math` as the language makes the block a diagram or a formula in Read mode. In Edit mode it stays code
  while its tag is open.
- **Undo** has the typing in a tag as steps of typing. An undo opens it again with the caret and what was selected
  as they were. The step named after the language goes with the form.

## Copying

- The icon copies all of the code, without the line break that ends its last line. So a command that is pasted into a
  terminal does not run by itself. Lines end in `\n`, whatever the file has.
- In Read mode it is the text of the row, in which only front matter still has the line breaks of the file. In Edit mode
  it is read from the document when the icon is pressed, over all pieces of the block. Text that is still being composed
  in the block, or on a new line right below it that goes on with it, is written first. If HTML ends above that text, it
  is copied without it. Composed elsewhere, it stays as it is. A null character in code is `�` there too. Nothing is
  prepared while drawing.
- Both modes copy the same, but for blanks that they read differently: a line of only blanks at the end of HTML or in an
  item, and a tab that is partly an indent.
- In Edit mode the caret, the selection and the keyboard stay where they are. A drag from the icon or a closed tag
  selects nothing there. A right click on the line, but not in an open tag, opens the menu as on the start of the code.
  A layer over the page has the mouse in this mode, so it gives icon and tag their hand, tint and press, as it does for
  task boxes. The press of a screen reader comes to the icon itself.
- An empty block copies nothing: the clipboard stays, and there is no check mark.
- The check mark shows for 2 seconds, or until the next edit, on the block pressed last. It is a timed wake and one
  more frame. After that nothing runs. If the clipboard cannot be written, the icon stays as it is.
- A selection over blocks, Select all, a copy and a search never have the tag or the icon. A copy of a selection in Edit
  mode is Markdown, with the fence, as before.

## Access

- The icon is a button named "Copy code" for screen readers. "Copied" is announced. In Read mode Tab reaches it, and
  Enter or the space bar presses it. In Edit mode Tab is a key of the text, so there the keyboard has the copy of a
  selection.
- The tag is named "Language of the code" with the name as its value. `<>` is not read out.
- "Copy code" and "Copied" are new, in all catalogs. `<>` and names of languages are not translated.
- The icon is drawn 15 points large. What can be pressed is 44 points wide and as high as the line. WCAG 2.2 asks for
  24 points.

## Limits

- Only rows near the view are built, as before, and each builds one label and one button more. Finding the name looks at
  a bounded part of the line.
- No new dependency, no new setting, no `unsafe`.
- Not built: a list of languages to pick from, a guess of the language, tags for inline code, a copy with colors.

## Other documents

These sentences changed with it:

- [Live preview editing](2026-12-22-live-preview-editing.md): "**Code blocks:** the fence lines are hidden. The context
  menu of the block sets its language. It can be typed too: with the caret on the line of an opening fence, the field
  shows what follows the fence, and never the fence." and "On the line of an opening fence it goes to the code."
- [Code highlighting](2026-12-25-code-highlighting.md): "They follow the language too, while it is typed on the line of
  the fence.", the rule at the start of "Which language", "There is no setting and no new text for the user.", and under
  "Not now" the name of the language on the card and the button to copy.

These tests changed: that the language shows only with the caret there, the form and its step, and on the line
of a fence of the file Backspace at the start, a backtick, Tab, Shift+Enter and Ctrl+A.

## Done when

1. In both modes each fenced block shows its tag and icon as in the table above, also in quotes and items, with CRLF,
   and in a window 360 points wide with a name of 300 letters. Code without a fence has only the icon.
2. All that opens a tag, each row of the table of keys and each point below it has a test, with the exact bytes of the
   document after it, also with CRLF and in a quote.
3. For every file of the corpus, a language typed without a pause over the old one changes only bytes of that name, and
   one undo or Escape gives the original bytes.
4. For every code block of the corpus both modes copy the same text, but for the blanks named above.
5. Typing a fence, a language, Enter and code works without the mouse. The language never has a line of its own.
6. 2 seconds after a copy, no more frames are drawn and no wake is waiting.
7. Opening, scrolling and a key in the document of 20,000 lines stay within the limits of
   [performance](../performance.md).
