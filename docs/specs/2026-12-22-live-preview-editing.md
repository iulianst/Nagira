# Spec: live-preview editing (M3)

Date: 2026-12-22. Status: **in progress**: stages 0 to 5 are done (2026-12-24).

## Intent

Edit a Markdown file on the formatted page, without giving up the rule that the file is only changed where the
person changed it ([round-trip-fidelity.md](../round-trip-fidelity.md)). It is the mode behind the Edit
button.

## What it looks like

- It is a rich text editor. The page reads like Read mode: headings, emphasis, lists, quotes, code and links are
  formatted, and their Markdown symbols are never shown, not at the caret either. Source Edit is where they are.
- Clicking puts the caret there, and nothing on the page moves.
- Typing, Enter, Backspace, paste, undo and Ctrl+S work as in an editor. Arrow keys move through the whole
  document, from one block into the next.
- A selection can start and end anywhere. Copying it gives the Markdown source.
- A toolbar and the right-click menu format the text, and undo and redo with a history of steps.
- Read stays as it is. Source Edit looks the same and shares the undo history.

## Goals

- Every editing command changes only the bytes it has to, and undo restores them.
- The budgets of [the large-documents spec](2026-12-21-large-documents.md) hold at 20k lines, the 250 MB working
  set included.

## Non-goals (M3)

- Editing images, math and diagrams (M4). Here images and math show as in Read mode, but an image in a line with other
  text shows its alt text. The caret goes past them, and they can be selected, copied and deleted whole. The content of
  an image is changed in Source Edit. Formulas came later, with [a spec of their own](2026-12-25-formula-editing.md). Diagrams show as code here until a later step, and Read mode draws them
  ([spec](2026-12-24-diagrams.md)). Tables came later, with [a spec of their own](2026-12-24-tables.md).
- Editing on Android and iOS. Phones stay read-only until M5 brings touch selection.
- A faster Source Edit. It keeps its single field, so it still takes about 3 s to show 20k lines
  ([known issue 1](../known-issues.md)). The fields built here can replace it after M3.
- Find and replace, spellcheck, accessibility work beyond labels (M5).
- Inserting images, math and diagrams from the toolbar or menu (M4).
- An undo history that outlives the session: kept versions belong to
  [version history](2026-12-22-nagira-version-history-and-device-sync.md).

## Anti-goals

- A save that rewrites, re-wraps or re-numbers text the person did not touch.
- An editor that loses typed text, including text being composed by an input method.

## Approaches

| Approach | For | Against |
|---|---|---|
| One field for the whole document | Selection and undo come with Rune | 3 s to first frame at 20k lines ([spike](../spikes/2026-12-21-live-preview-fit.md)) |
| A field per block, and only the edited block writable; selection stays Rune's | Less to build | A selection cannot start in the edited block and leave it |
| **A field per block, with a selection Nagira holds itself** (chosen) | Behaves like an editor; selection can outlive the block's field | Nagira builds the highlight, the keys and the editing of a selection |
| Nagira's own editor view | Full control | By far the most work: caret, shaping, input methods |

Chosen on 2026-12-22 after [the trials](../spikes/2026-12-21-block-fields.md).

## Design

### One copy of the text

The open document's text is the only copy, as [architecture.md](../architecture.md) requires. It is the text
Source Edit edits and saving writes, so dirty state, reload and conflict handling stay as they are.

An edit in a field is turned at once into one replacement of a byte range in the document, and the blocks are
split again around it. Nothing else writes the document, a save included. Every edit, in
Source Edit too, gives its new line breaks their style when it is made.

### Blocks

A block is a byte range of the text: the ranges are in order and cover the text exactly. They are the top-level
blocks. Text the parser reports no block for, such as a link definition, is a block of its own and shows as
source.

A block is cut into pieces, so that its fields stay small:

- A piece holds one leaf block: a paragraph, a heading, a code block and so on. So a list is cut at its items, at
  any depth, and two paragraphs in one item or quote are two pieces.
- Code, raw HTML and source are cut at line breaks too, after 64 lines or 16 KiB, whichever comes first. The fence
  lines do not count.
- A table is not cut. Each of its cells is a field of its own ([tables](2026-12-24-tables.md)).
- A paragraph is not cut, because it flows as one. One over 16 KiB shows as source and is cut at line
  breaks. A single line is never cut, so a very long line is the one case where a field can be large.
- A piece cannot be formatted from its own text: an indented item read alone is a code block. So each piece
  keeps its context: the kind of block it is in, the list levels and quotes around it, and its place in them
  (first, middle or last). Formatting takes the context together with the text.

Each block has a `BlockId` that keys its field. Splitting again keeps the id of every block it does not change,
and the block with the caret keeps its id and its field. Rune keeps the field with the focus
working when it is scrolled out of view, so typing, copying and a composition go on.

An item with only its marker on its first line, and a list or quote below it, has an empty piece, so that the caret
can be there. The content of open code, and of raw HTML at the end of the text, includes the empty line after its last
line break.

### Blank lines

Blank lines belong to the range of the block before them, or of the first block at the start of the text. They
are drawn as space, and the field's copy leaves them out. The arrow keys go past them, and a click on the space
goes to the nearest block.

Markdown has no empty paragraph, so a caret in blank lines has no block to be in. While it is there, that line is
drawn as an empty row with a field of its own. This happens after Enter on an empty item, which goes out of the list,
and in a document that is empty or has only blank lines. Typing there makes a block. When the caret leaves, the row
goes and the text stays as it is.

Enter at the start or the end of a block opens such a row above or below it, on the page only. **The document does not
change until text is typed there**, and then gets the text and the blank lines around it in one edit. When the caret
leaves first, or on Backspace, the row goes, and nothing has changed. A save in between writes nothing for it.

When the document ends in a table, a rule, an image, raw HTML or closed code, Down at its end, or a click below it,
puts the caret in such a row after it. Nothing is written until text is typed. After open code there is no such row,
since text there is code: typing the closing fence ends it.

### Wrapped lines

A paragraph written over several lines flows as one, as in Read mode. The field's copy has a space where the
document has a line break inside a paragraph, so offsets match byte for byte and the document keeps its breaks.
Everywhere else, and at a hard break, the copy has a `\n`. The `\r` of a CRLF is hidden, and a lone `\r` is a line
break like any other. The text is always parsed from the document, and copy takes its text from there, never from
a field. This works ([the trial](../spikes/2026-12-22-live-preview-trial.md)), with these rules:

- A line break shown as a space is one unit with its `\r` and with the quote markers or indent after it.
  Deleting any of it deletes all of it. Text typed beside it goes before or after all of it, on the side of the
  caret.
- The place of an edit is read from the caret after it, not only by comparing the texts: next to a shown line
  break, a comparison cannot tell a typed space from the one already there.
- The caret before the space is at the end of one line of the source, and the caret after it is at the start of
  the next. Text typed there can begin a list, a heading or a quote, and the block then changes as it does for
  any other edit.
- Text goes to the place in the document where the caret is, also when that place is not shown: after a rule, an image,
  the last line of a table, a closing fence or an underline just typed. So `***` can go on as `***bold***`, `![x](u)`
  as text, and the dashes of a new table can be finished. The caret is then in an empty row below the
  block, and Enter begins a paragraph there.

### Hidden syntax

What is hidden is still in the document, so each edit has a rule for it:

- **At the edge of formatted text** the caret has one stop, and new text takes the format of the character before
  it, as in other rich text editors. A link and inline code are the exceptions: text typed at their end is
  outside. At the start of a line, new text takes the format of the character after it.
- **Text command without a selection or a word:** the next typed text gets the format, or loses it. The marks are
  written with the first character, so no empty marks are left in the document.
- **Spaces at the edge** of bold, italic or strikethrough are written outside the marks, because `**word **` is
  not bold in Markdown. When a letter follows, the space moves inside with it.
- **Spaces that Markdown cannot hold** are not written: at the start of a block, after a shown line break, and a second
  one before a shown line break, which would make it a hard break. The space that completes a marker, as in `# ` and
  `- `, is written. One space before a shown line break is written but not seen, as in Read mode. Delete takes it as a
  character of its own, and so does Backspace if it was typed since the page was opened. Backspace goes past one that was
  in the file, to the last letter.
- **Deleting** removes the characters that can be seen, and keeps the marks in pairs. Marks with nothing left
  between them go too, and so does a space or line break left where it could not be typed. Text typed in the same
  place gets the format of the first character deleted, and that space or line break back.
- **Marks are never exchanged and nothing is escaped.** An edit does not write `*` for `_`, or a `\` the person did
  not type. So a few edits lose format: see below. The one exception: a typed `\` is always written `\\`, so that it is
  seen whatever comes behind it: `C:\new` is written `C:\\new`. So `\*` typed here shows both signs, and escaping by hand is
  for Source Edit. In code, in a formula, in a plain web address and in what shows as source, a typed `\` stays
  single. When a sign makes one of these of what was typed before it, the backslashes typed there become single in the same step: `$\\alpha` and
  a `$` give `$\alpha$`. When it is none any more, they are written twice again, so `$HOME\*:$PATH` keeps its `\`. That goes as long as
  the caret stays in the paragraph or cell and nothing but text is typed, pasted or deleted there. A `\` that is already in the
  file does not change. Pasted text is Markdown and stays as it is, but for a `\` at its end that would escape what comes
  after it: that one is written `\\` too.
- **Typing Markdown** works: `**word**` or `# ` formats as soon as it is complete, and its symbols are then
  hidden. Until then the characters show as typed. The fence of a code block makes code of all below it, up to the
  next fence, until Enter adds its end.
- **Links:** Ctrl+K on a link, or Edit link in its context menu, opens a small form with its text and address. An
  empty address takes the link off. Text with a single bracket cannot be written without a `\`, so it is not taken.
- **Code blocks:** the fence lines are hidden. A tag at the top of the block shows its language. A click on it, or the
  context menu, makes it a field with what follows the fence, and never the fence. Its keys are in
  [the spec of the tag](2026-12-26-code-block-header.md#changing-the-language-in-edit-mode).
- **Task boxes** are drawn, and a click changes `[ ]` to `[x]` and back.
- **Escapes and entities** (`\*`, `&amp;`) show the character they stand for, and are deleted whole.

Text that has no formatted form shows as it is written: link definitions, raw HTML and broken syntax. Hiding it
would let someone delete it without knowing.

### Edits that lose format

These have no form in Markdown that keeps the format. The characters are right in all but the last, and as little
format as possible is lost:

| Edit | Example | Result |
|---|---|---|
| Punctuation at the end of formatted text meets a letter or digit | `**x.** b`, the space deleted | `**x**.b`: the full stop is no longer bold |
| The same at the start | `b *"x"*`, the space deleted | `b"*x*"`: the quotes are no longer italic |
| Formatted inline code meets a letter | `` **`x`** b ``, the space deleted | `` `x`b ``: the code is no longer bold |
| Two formatted texts meet and their marks run together | `**a *b*** *"x"*`, the space deleted | The format goes from one of the two, the second if that is enough |
| Text in `_` meets a letter | `_a_ b`, the space deleted | `ab`: `_` cannot close inside a word, and is not changed to `*` |
| A letter before formatted punctuation | `x` typed before `*"a"*` after a space | `*x"a"*`: the letter is italic too |
| Punctuation at the end of bold that a letter follows | `.` typed in `**a\|**b` | `**a**.b`: the full stop is not bold |
| Two pieces of inline code meet | `` `x` `y` ``, the space deleted | One piece of code: `` `xy` `` |
| A command takes a format in `_` off part of a word | `_abc_`, italic taken off the `b` | `abc`: the whole word loses it, for the same reason |
| A command formats text that has no form with it | `a"x"b`, bold on `"x"` | `a"**x**"b`: the quotes are not bold |
| A star that showed becomes a mark | `2 * 3*4`, the space after the first star deleted | `2 *3*4`: the 3 is italic and the stars are hidden |

Markdown reads `**x.**b` as plain text with four stars, so showing it as bold would not match the file.

### Editing

- Only the block or cell with the caret is writable. The others are read-only, and draw the same. They are not
  `selectable`: Rune would draw them as plain text, without tables and images.
- **Enter** by place:
  - In a paragraph or heading it writes two line breaks. What follows the caret becomes a paragraph.
  - At the start or the end of one it opens an empty row above or below it, with the caret in it. Another Enter does
    nothing there, except that in a quote it moves the row out one level.
  - Inside bold, italic or strikethrough it closes the marks before the break and opens them again after it.
  - In a list it starts the next item with the same marker, or the next number, and an empty box in a task list.
    Later items keep their numbers. A list with blank lines between its items gets one here too.
  - In a second paragraph of an item it starts the next item too, so that paragraph cannot be split in place.
  - In a quote it starts a new paragraph in the quote, or opens a row in it.
  - On an empty item or an empty row in a quote it goes out one level. What is nested in the item goes out with it. On
    any other empty row it does nothing.
  - In a code block, raw HTML and source it adds one line. In the tag of code it goes to the start of the code.
  - On the line of an opening fence that was just typed, it writes an empty line of code and the closing fence below it,
    in one step. So the text below is what it was before. The caret goes to the empty line. A fence is just typed as
    long as the caret has not left its line. One that is in the file, was pasted with other lines, or came back with an
    undo is not: it can have code below it. If the line right below is its end already, there is no second one.
    Shift+Enter does the same there.
  - A closing fence that is typed, composed or pasted on the last line of code that has an end already ends the code
    too. Its line goes, the end that was there stays as it is, and the caret is behind it. With both, the second one
    would make code of the text below. A paste can have a line break behind the fence. Undo brings the line back as it
    was before the last key. Backspace does not: it deletes from the end that is left, as in code that had none.
    Where that end was meant to open other code, both are wanted. A blank line of code between the two keeps both.
  - In a link or inline code it ends it before the break and starts it again after, as for bold.
  - In a heading an underline and closing `#`s stay with the heading.
  - At the end of an item with others nested in it, those go with the new item.
- **Shift+Enter** writes a hard break, since a plain line break would show as a space. It uses the form the
  document already uses nearby, two spaces or `\`, and otherwise `\`, which can be seen in the source. At the end of a
  paragraph it is always two spaces, since a `\` there would show. In a heading and in inline code it does nothing. In a
  code block it is the same as Enter.
- **Backspace at the start** of a list item removes its bullet, number or box, and the item becomes a paragraph. A
  second Backspace joins its text to the end of the item above, if there is one. An empty item is gone then. What is
  nested in the item goes out with it. In a nested item the paragraph belongs to the item it was nested in. On a
  heading it removes the marker, and in a quote it goes out one level. Blank lines are added where the text would
  otherwise run into its neighbour. At the start of any other paragraph it deletes the line breaks before it, which
  joins it to the block above. In a heading, which is one line, the line breaks of the joined text become spaces.
  Enter deletes the spaces where it splits text, and joining the same two parts again puts them back.
- **Backspace after a block without text** deletes a rule. After a table or code nothing is deleted: the caret goes to
  the end of the code. When it is a table, the caret goes to its last cell from an empty line, and stays at the start of
  text. At the start of code or HTML it goes to the end of the block above. In a code block without text it deletes the
  block.
- **Tab and Shift+Tab** change the indent and never move the focus. In a list, Tab nests the item under the one above
  it, with everything nested in it, and Shift+Tab takes it out one level. The first item of a list cannot be nested.
  An item that changes level takes the kind of the list it comes to: its bullet, or the next number. One that starts a
  numbered list has the number 1. An empty item gets a blank line above it, because `- a` over `  -` is a heading. It
  goes once the item has text, also when the caret was elsewhere in between. In a code block they add or remove one
  indent at the start of the line. Elsewhere they do nothing, since Markdown has no indent for a paragraph.
- **Delete at the end** of a block joins the text of the next one to it, without that block's marker.
- Enter and paste use the document's line ending. Dropped text does too, but text moved or copied within the
  document keeps its own line endings. Both are as in Source Edit.
- A click places the caret at the character under the pointer (`Tx::text_at_in`).
- The arrow keys go on into the next or previous block: Right and Down at the end or on the last line of a block,
  Left and Up at the start or on the first line. Up and Down keep the caret's place across the page. At the ends of the
  document they do nothing, but for the row after the last block. The field must not get them there: at the end of a
  quote or code block Rune adds a line to the text. No key that only moves the caret may change the document.

### Input methods

Text being composed stays in the block's field. The document takes it as one edit when it is committed. Until
then the blocks are not split again, and the field is not rebuilt or restyled. Anything that needs the document,
such as a save, a mode change or a click elsewhere, commits the text first.

A commit from code takes the focus off the field. Rune then writes the text into the field and resets the
platform's input method. When the field reports that it lost the focus, the save or mode change goes on, and a
field that stays gets the focus back. `TextEdit::finish_composition` is not used: it writes the text, but the
input method is not told and can write it a second time.

An input method can also keep a shortcut for itself while it composes, and then the app never gets the key. On Windows
the Japanese one moves its own caret with Ctrl+S, in Notepad too. The text has to be finished first, for example with
Enter.

With a selection across blocks, a composition first deletes the selection and then starts at the caret that is
left. The block where the selection was last extended is the writable one and has the focus, so the
composition reaches it. The selection is deleted when that field starts to compose, and what is left of the
two end blocks becomes that block. Deleting and committing are one undo step. When the composition is cancelled, the
deletion is a step alone.

### Selection

- A selection is two byte offsets in the document. Inside one block it is the field's own; when it leaves the
  block, Nagira holds it and paints it in each block it covers.
- It grows by dragging, Shift with a click or with the movement keys, and Select All. Two clicks select a word and three
  a block. Page Up and Page Down move the caret too.
- Tables, images, rules and empty items in it are marked whole. Inside one cell, a selection is the
  field's own. It opens no empty row, so nothing on the page moves.
- Left goes to its start and Right to its end. Esc ends it and leaves the caret.
- Copy and cut take the source of the range, as Markdown that reads the same when pasted. A block selected whole comes
  with its marker, marks are closed at a cut, the quotes and indent around the first block are taken off every line, and
  code that is cut gets its fences.
- Typing, paste, Enter and delete replace the range. Each is one edit.
  - When both ends are in running text (a paragraph, heading, item or quote), what is left of the last block joins the
    first, which keeps its type. If all the text of the first was selected, the last one keeps its own type.
  - Code, HTML, tables and source never join other text. What is left of them stays as it was, with its fences.
  - The blocks after the last one touched keep their type, level and text. Outside the range only this can change:
    marks that close or open again, a heading's underline, a blank line, a quote mark or an indent.
- Tab and Shift+Tab move each selected item one level. A nested item goes with the one around it, an item that cannot
  move stays, and other blocks are left alone.
- A change of mode keeps the selection.
- Dragging past the top or bottom of the page scrolls it, outside the window too.

### Commands

| Group | Commands |
|---|---|
| History | Undo (Ctrl+Z), Redo (Ctrl+Y, Ctrl+Shift+Z) |
| Text | Bold (Ctrl+B), italic (Ctrl+I), strikethrough, inline code, link (Ctrl+K) |
| Block | Paragraph, heading 1 to 6, bulleted list, numbered list, task list, quote, code block |
| Numbering | Restart at 1, Continue numbering |
| Clipboard | Cut, copy, paste, Select All (context menu only) |

Cmd replaces Ctrl on macOS. Edit mode has no shortcut there: Cmd+Shift+3 takes a screenshot, so the mode is chosen
with its button.

- **Toolbar:** in the document's toolbar, after the mode buttons. In Edit mode it has the history, text and block
  groups; the block commands other than the lists and quote sit in one drop-down that names the current type.
  Source Edit has the history group only.
- **Context menu:** right-click on the page in Edit mode gives the clipboard items, then the history, text and
  block commands. Stage 4 brings the clipboard and history items.
  - A right-click inside a selection keeps it. Beside it, the caret goes where a click would put it. It never checks
    a task box. The menu key opens the same menu at the block with the caret.
  - Cut and Copy are greyed without a selection, Paste when the clipboard has no text, and Undo and Redo without a
    step. The system says what kind of content the clipboard has without reading it, and the menu opens after that.
- **Linux** has no native menus, so there the mode menu, the drop-downs and the context menu are drawn in the
  window with `App::on_popup_menu` and `rune-kit`.
- A button or menu item is marked when the caret is in what it makes, and greyed when it cannot apply.
- A text command wraps the selection, or the word at the caret, and removes the marks when they are already
  there. Across blocks it marks the text of each block. No other format is lost: where marks would cross, the new
  ones are split, as in `**a** ***b** c* d`. Text that has no form with the format stays as it was, and the command
  then takes the format off the rest when it is given again. Inline code holds the characters that show, so an escape
  or entity in it is written as its character. Code whose text would be read as Markdown stays code.
- A block command changes only the markers of the blocks it applies to. Mostly these are at the starts of lines.
  The others are:
  - A heading underlined with `===` or `---` keeps that form for levels 1 and 2. For any other type the underline
    goes. The closing `#`s of a heading change with its level, if there are as many as its level.
  - A paragraph of several lines becomes a level 1 or 2 heading by adding an underline. Levels 3 to 6 have no such
    form, so its line breaks become spaces.
  - A code block gets two fence lines, longer than any fence in its text. Turning an indented code block into
    text removes its indent. Inside a quote, a line of the text without its `>` gets it, or the code would end
    there.
  - A blank line is added where a block would otherwise run into its neighbour.
  - A block stays as it is where the change would alter another block or a link, or hide some of its text. This is
    only found when the command is made, so its button can be enabled then
    ([known issue 44](../known-issues.md)).
- The numbering commands are in the context menu and the drop-down of block commands, for a numbered list. Nothing
  else renumbers a list: one cut in two by a paragraph keeps its numbers. Both change only the numbers of the
  items at the level of the caret, from the first item of the list to its last, counting up by one, and the indent of
  what is in an item whose marker gets longer or shorter. A list right under text gets a blank line above it when it no
  longer starts with 1, since it would be read as part of the text.
  - **Restart at 1** gives the first item the number 1.
  - **Continue numbering** gives the first item the number after the last one of the numbered list before it, at the
    same level and in the same quote or item. It is greyed when there is none.
- New marks follow the style already used nearby; otherwise they are `-`, `**`, `*` and three backticks.
- Each command is one edit and one undo step.

### Undo and redo

One history for each document, shared with Source Edit: one undo takes back the last edit wherever it was, and
moves the caret there. The history is in `nagira-core`, as the bytes that went and the bytes that came. After an
edit the text is compared with the copy last recorded, and the difference is the step. Undo puts back exact bytes,
also between a `\r` and a `\n`. The undo and redo keys and menu items go to this history in both modes, never to the
one Rune keeps in a field.

In Edit mode a step also restores what the caret was in, such as the row below a rule, so that typing after an undo
does what it did before. An empty row that is not written yet is closed by the first undo; the next one takes back
the last edit. Text being composed is written first and then undone, so redo brings it back. The keys take back
only that text; the Undo button takes back the typing before it too, because any press of the mouse writes it.

A drop-down beside Undo and Redo lists the recent steps by name ("Typing", "Paste", "Bold"), newest first;
picking one undoes or redoes everything up to it. A run of typing or of deletion is one step. It ends when the
caret goes elsewhere, after 2 seconds without an edit, and on a save or a change of mode. A new edit drops the redo
steps.

The history is kept in memory and belongs to its document: nothing in it is shared between files. It is cleared when
the document is closed or reloaded from disk. A save keeps it. For now showing another file clears it too, because
the app holds one document at a time. Once it holds several, each keeps its own history, and a limit for all of them
together is decided then. A history holds at most 1,000 steps and 16 MB of text, redo steps included, and drops the
oldest first. The last step is always kept.

### Parts

| Crate | Gets |
|---|---|
| `nagira-markdown` | Byte ranges for inline constructs; the block ranges of a document; the text and block commands as replacements |
| `nagira-render` | What a block hides, marks and styles, given its text, its context and the document's link definitions, without Rune |
| `nagira-core` | Replacements of byte ranges, moving offsets across them, the undo history |
| `nagira-ui` | The fields in the windowed viewport, input, the selection, its painting, toolbar and menu |
| `nagira-i18n` | The names of the commands and undo steps, in all four catalogs |

Overlay and windowing start from the spike code; the spikes themselves stay as they are.

### Large documents

Only blocks near the viewport are mounted. As in Read mode, Rune does it (`El::virtual_rows`): it measures each
block it lays out and keeps the content in place. A window of our own with estimated heights left the bottom of
the page blank ([the trial](../spikes/2026-12-22-live-preview-trial.md)). Only mounted blocks keep what is
derived from their text; the others keep a range.

After an edit, blocks are split again around it. A top-level block with a blank line before it, whose first line is
indented by less than four columns, is a place where splitting can start again. It starts at the one before the last
one at or before the edit, because an edit can join a block to the one above. It goes on, in growing windows, until such
a place is where one was before, moved by the edit. Front matter being typed, and a change to text that shows as
source, split the whole text: they can change everything.

Most edits stop at once: a letter at 20k lines takes about 0.3 ms. Some, such as typing a code fence, change
everything after them. Parsing the rest of the document then takes about 15 ms at 20k lines on the dev PC, too long
for the UI thread. In stage 2 all of it is still done there. A letter in a list of 20,000 items, which is one block,
takes at least 26 ms. Stage 6 adds what is needed to meet the budgets:

- The UI thread splits only as far as the end of the mounted blocks, and a worker does the rest. Until it is done, the
  blocks further down keep their old ranges, moved by the edit, and the ranges still cover the text.
- In a block that is cut into pieces, the start can be thousands of lines above the edit. There the UI thread splits
  only the mounted pieces, using their context, and the worker splits the whole block and corrects them if they
  differ.
- A worker's result for a text that has changed since is dropped.

Cuts are not kept. A line added at the top of long code moves the later cuts, and the focus follows the caret when
that puts it in another piece.

### What formats differently from Read mode

- A reference link formats when its definition is in the document; changing a definition refreshes the blocks
  that use it.
- Lists and quotes are indented at every level. Read mode stops at three, because Rune's block styles do.

### Errors

Editing has no new way to fail: text is always valid UTF-8, and offsets always fall between characters and
never between the `\r` and `\n` of a line break. Unknown or broken syntax shows as source.

## Stages

Each has its own plan. Stages 1 to 6 end with a working, tested app. Edit mode stays greyed out until stage 5 is
done, so nobody meets it without undo, input methods, a selection across blocks or the formatting commands.

0. **Trial**, throwaway code, for what the earlier trials did not cover:
   - a wrapped paragraph shown with spaces for its line breaks
   - whether a read-only field draws like a writable one, and what it costs in a frame
   - a composition in a field while the page around it changes, and committing it from code

   If any of these fails, the design comes back for a decision before stage 1.
   [Done](../spikes/2026-12-22-live-preview-trial.md). The check with a real input method on Windows moved to stage 4.
1. **Groundwork**, no change on screen: inline byte ranges, block ranges with their context, the overlay in
   `nagira-render`, and line endings set by each edit instead of on save.
   [Done](../plans/2026-12-22-live-preview-groundwork.md).
2. **Writing:** the formatted page, click to place the caret, typing, the rules for hidden syntax, input methods
   inside a block, Enter, Backspace, Tab, arrows from block to block, save.
   [Done](../plans/2026-12-22-live-preview-writing.md).
3. **Undo and redo** across the document, shared with Source Edit, with their buttons and step list.
   [Done](../plans/2026-12-23-undo-redo.md).
4. **Selection across blocks** and everything that acts on it, input methods included. Menus on Linux. The check
   by hand with a real input method on Windows. [Done](../plans/2026-12-23-selection.md).
5. **Commands:** formatting from the toolbar, the context menu and the shortcuts, the two numbering commands, and the
   link form. [Done](../plans/2026-12-23-commands.md). Edit mode can be chosen, but not on a phone.
6. **Finishing:** the budgets at 20k lines, the gaps found on the way.

## Acceptance

- The round-trip corpus, opened in Edit mode and written untouched, is byte-identical. The test makes the write
  happen, since a save skips a document without edits.
- For every editing command, a test that only the intended bytes change, also with CRLF, lone CR, mixed endings
  and a BOM.
- Undo after a save gives back the earlier bytes, in a file with mixed endings too.
- Property tests: random edits never touch bytes outside their ranges, and undoing them all gives the original.
  After each edit, once the worker is done, the blocks are the same as those of the whole text split afresh.
- No Markdown symbol of formatted text shows, wherever the caret is, and moving the caret moves nothing on the
  page. No key that moves the caret changes the document. Typing and deleting at each edge of each kind of
  formatted text leaves text that formats as before.
- Each piece of a cut block formats as it does in the whole block.
- Headless tests for click placement, moving between blocks, a selection across blocks, the toolbar, and undo
  to a step picked from the list.
- By hand on Windows: type with an input method (for example Japanese) without losing or doubling text, at the
  start of a block, in an empty row and over a selection across blocks.
- 20k lines, and a 20k-line single list: first frame under 500 ms, steady scroll under 8 ms at p95, idle frame
  under 1 ms, working set under 250 MB, a typed character on screen within 16 ms at p95. The character that
  completes a code fence at the top of the document meets the 16 ms too.

## Risks

- **Edits at hidden marks.** Markdown's rules for where `*` and `_` can open and close are intricate. Some edits have no
  form that keeps the format, and they are listed above.
- **The context menu.** The menus drawn in the window on Linux were tried by hand on X11, in a virtual screen and
  under WSL. They have not been tried on Wayland.
- **Rune surface.** The trials use fields Rune documents for its own tests, on a pinned commit. An upgrade can
  break them; the headless tests would show it.
