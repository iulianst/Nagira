# Diagrams in Edit mode

Date: 2026-12-25. Status: **first version built**. Edit mode shows diagrams as pictures, and one can delete, copy and
quote them. A box or an arrow of a flowchart can be selected with a click and deleted, and its text is typed on the
picture. Ctrl+Enter or a click on the plus of a selected box adds a box, and the plus of an empty flowchart makes its
first one. The right-click menu adds and deletes too, and a screen reader gets the names of the boxes and arrows.
Milestone M4 of [the roadmap](../plans/2026-12-19-development-roadmap.md). It builds on [diagrams](2026-12-24-diagrams.md) in Read
mode and on [Edit mode](2026-12-22-live-preview-editing.md).

## Intent

Someone who writes a document can add a diagram and change it on its picture: click a box and type, pull an arrow to
another box, delete. No knowledge of Mermaid is needed. The Mermaid code in the file stays as its writer wrote it.

## Goals

- A diagram shows in Edit mode as in Read mode. Its code and its fences never show there, not even at the caret.
- The boxes, arrows and labels of a flowchart are changed on the picture, with the mouse or the keys alone.
- An edit changes only the bytes it has to ([round-trip fidelity](../round-trip-fidelity.md)). What the editor does not
  understand stays byte for byte.
- Everything is in the document at once. There is one undo history, and nothing to apply or to lose.
- The box one works on stays in its place on the screen.
- It is built in stages, flowcharts first. A type that cannot be edited yet is drawn as in Read mode, and is changed in
  Source Edit.

**Not a goal:** placing boxes freely, since Mermaid lays them out. Colors and styles, links in a diagram, selecting
several boxes, names (ids) of boxes, repairing broken code, types that the engine does not draw, formulas (a spec of
their own).

**Anti-goals:** a model of the diagram that is written back as code. Tidying the code. Showing code in Edit mode as a
way out. Guessing: an edit that would come out wrong is not made.

## What was tried

**First trial,** outside the repository, without a window and without the page. It had a reader for flowcharts, edits as
small byte changes, and three ways to find the boxes. 43 usual charts were written from memory, not collected, so read
"40 of 43" as "most".

| Question | Result |
|---|---|
| Where is each box and arrow? | The engine's tree of elements has 39,320 of 39,320 boxes and all arrows that are drawn, in 6,002 drawings. Looking for labels or for colors misses some |
| Can a reader of our own cover the code? | In 7 sets of charts, most of 20,000, it never differed from the engine. 40 of 43 usual charts are understood whole, the others but for a line or two |
| Random edits | 437,109 on 100,000 charts: 0 wrong, 132 refused. The median edit changes 4 to 23 bytes |
| Times for 5, 25 and 150 boxes, release | Reader 0.004, 0.03 and 0.2 ms. Tree 0.01, 0.1 and 0.8 ms. Drawing 0.07, 1.3 and 40 ms |
| How much moves? | Typing and adding are calm. Deleting moves the median box by about 90 points |

**Second trial,** in the app's own page of Edit mode, in debug builds and without a window. The code was thrown away.

| Question | Result |
|---|---|
| Click on a box, an arrow, a label | Right at three zooms, in quotes, in items and in a narrow window. The page's own mouse layer lies over everything and takes all presses. It can stay: it asks Rune what is under the pointer and gets the point in the drawing. No second layer is needed |
| Drag from a handle | The line ends exactly at the pointer in each frame, 4 to 12 ms with the frame. Dropped on a box it connects, dropped beside it makes a new box |
| A handle at the edge of the drawing | Was outside it, and the press went to the text. The drawing needs 8 points of room around it |
| Text field over a box, a key at a time | At zooms of 70, 100 and 150 %, in quotes, in a wide diagram that scrolls: never more than 0.01 points off the middle of its box, with as many lines as the picture. 10 ms for a key with its frame in a chart of 4 boxes, 17 at most |
| Same text in the field and in the picture | 159 of 159 boxes |
| The keys alone | Next box, edit, connected box, delete and undo all work |
| Touch, as events and not on a device | A tap selects, a finger pulls an arrow |
| Screen reader, from Rune's tree | A text field with name, text, selection and focus, such as "Arrow Ready? to Wait" |
| Input method, as events | Composes in the field, also on a box that is only selected. Nothing is written before it is done. One undo takes it back |
| Keeping the box in its place | Works in height by scrolling. In width by scrolling the diagram, or by shifting it in its free room: see [below](#nothing-jumps) |
| 22,486 random edits in quotes, items, both, with CRLF, `~~~`, and no final line break | The diagram stays one block with the wanted code in all but 7, and turning an edit around gives the first bytes. In the 7, a line after a bare `>` lost its first space. The chart was the same. The [rule for prefixes](#quotes-items-line-endings) covers that |
| Buttons beside the selected box | They lay over other boxes and took their clicks: a click on a label deleted an arrow. So the bar is at the edge of the diagram |
| Rune's own anchoring for the bar | Changes sides by itself, but knows only the window. It can lie over the app's toolbar, and it stays when the diagram is scrolled away |

**Only read:** how a handle can take a finger at once. **Not tried:** a real window, input method, screen reader or
phone, and pictures that come from the thread for diagrams. The trial drew at once, on the UI thread.

## Ways to build it

| Way | For | Against |
|---|---|---|
| **A. The picture, with a reader of our own that keeps every byte** | One edits what one sees. The code in the file is the only copy. What is not understood stays | A reader and edit rules for each type. The places come from hidden parts of Rune |
| **B. A panel with the code and a live picture** | Works for all types, and needs no reader | One has to write code. Rejected by the owner |
| **C. A model of the chart, written back as code** | Simple to edit | Loses comments, order, spaces and all that it does not know. Breaks the fidelity rule |
| **D. Rune's node graph** | Has handles, lines and keys | Draws its own boxes at free places. The picture would not be the one of Read mode, and the places cannot be saved in Mermaid |

**Taken: A.** Only A meets both the wish of the owner and the fidelity rule. No new dependency is needed.

## What one sees and does

### On the page

A `mermaid` block with a closing fence is a diagram, as in Read mode, and looks the same. A `math` block that is not
open follows these rules too ([formulas](2026-12-25-formula-editing.md)).

- **The arrow keys** stop on a diagram. It then has a frame in the accent color, and no text caret shows. The next arrow
  goes on to the block after it. At the end of the document, Down opens the empty row below, as after a table. Tab does
  nothing.
- **Enter** goes into it and selects the first box. A **click** on a box, an arrow or a label selects that, and a click
  beside them puts the caret on the diagram.
- **Backspace and Delete** on the framed diagram delete the whole block, in one step. Backspace at the start of the text
  below goes onto the diagram first and deletes nothing. So does Delete at the end of the text above. From an empty row
  they go onto it as they go into code: Backspace leaves the row, and Delete takes it away. Either key held down stops
  on the diagram: only a new press deletes it, and holding that one deletes nothing more.
- **Typing or pasting** on the framed diagram begins a paragraph below it. It never replaces the diagram.
- **Copy and cut** on the framed diagram take the block with its fences. **A selection over several blocks** takes a
  diagram whole, also one that is dragged from a box out of the diagram.
- **Commands for blocks:** Quote, Bulleted list and Numbered list go around the whole block or come off it. Paragraph,
  headings, Task list, Code block and the commands for text and links are greyed. With a part of the diagram selected
  all of them are, and so are Insert table and Insert flowchart. Over several blocks, Quote and the two lists take a
  diagram along, Code block takes its source in with the rest, and the others leave it as it is.
- **The right-click menu** has Delete diagram and Show in Source Edit, and what the bar has for the selected part. Its
  entry that deletes a box or an arrow is "Delete element" for both, as the owner decided on 2027-01-01. Until there is a
  bar it has Add box, for a box and for the diagram, and Delete element, for a box and for an arrow.
- **Until the picture is there** the row is an empty room, and not the code as in Read mode.

### A selected box

```text
 [ Shape ▾ ]  [ + Box ]  [ Connect ]  [ Delete ]     [ Direction ▾ ]
┌───────────────────────────────────────────────────────────────────┐
│          ┌─────────┐                                              │
│          │  Start  │                                              │
│          └────┬────┘                                              │
│        ╔══════▼══════╗                                            │
│        ║   Ready?    ║  selected: frame in the accent color       │
│        ╚══════⊕══════╝  ⊕ the handle, where the chart goes on     │
│       Yes  ╱     ╲  No                                            │
│      ┌────┐       ┌──────┐                                        │
│      │ Go │       │ Wait │                                        │
│      └────┘       └──────┘                                        │
└───────────────────────────────────────────────────────────────────┘
 1 line is not shown.
```

- **The bar** is above the diagram. If there is no room it is below, and else at the upper edge of the page area. It is
  placed by our own code, stays 8 points from the edges, goes along with a scroll, and is hidden when the diagram is out
  of view. A click on it leaves the keyboard where it is.
- **What it has:** for a box Shape, Box, Connect, Delete. For an arrow Kind, Text, Delete. Direction always. With
  nothing selected it has Box and Direction.
- **The handle** is on the side to which the chart runs as it is drawn. The engine turns a wide chart around, so the
  code alone does not tell. If a click could mean two things, the handle goes first, then boxes, labels and lines. The
  second click of a double-click goes to the box, not to the handle that the first one brought. At most a quarter of the
  box is under the handle, at a small zoom too. A line is hit within 6 points on the screen.
- **Room for it:** the drawing always has 8 points around it in Edit mode, so nothing moves when a box is selected.

### Actions

| Action | Mouse | Keys | Touch (M5) |
|---|---|---|---|
| Select | Click | Enter on the diagram, then Tab and Shift+Tab through boxes and then arrows in the order of the code. The arrow keys go to the nearest box on that side | Tap |
| Change a text | Click again, or double-click: the caret is where the click was | Type: it goes to the end of the text. Enter: the caret is at its end | Tap again |
| End the text | Click elsewhere | Enter or Escape. Tab goes to the next part, Shift+Tab to the one before | Tap elsewhere |
| Line break in a text | | Shift+Enter | Key of the keyboard |
| Connect two | Drag from ⊕ to a box, or Connect and a click on it | Connect in the bar (F6), then the arrow keys and Enter | As with the mouse |
| New connected box | Click on ⊕, or drag it to an empty place, or Box | Ctrl+Enter | As with the mouse |
| New box alone | Box, with nothing selected | Ctrl+Enter on the diagram or on an arrow | The same |
| Shape, kind, direction | The lists in the bar | F6, then the arrow keys | The same |
| Delete | Delete in the bar | Backspace or Delete | The bar |
| Leave | Click beside it | Escape: from text to box, from box to diagram | Tap beside it |

- **Connecting:** a line goes from the box to the pointer, and the box under it gets a frame. Escape drops it, and so
  does a change of the file on disk. A box can be connected with itself. Two boxes can have several arrows.
- **In an open text** no key that moves the caret leaves it, and Ctrl+A selects the text. Backspace at its start and
  Delete at its end do nothing. A pasted line break becomes a `<br>`.
- **F6** goes into the bar, and Escape from there back to the diagram.
- **Text is replaced only where it is drawn as marked.** Typing, composing or pasting on a selected box or arrow opens
  its text and goes to the end of it. The owner decided this on 2027-01-01. Before, it replaced the text, and nothing
  showed that it would.
- **A new box** has the text "New" and is selected like any other box, with its text not open. Its text is drawn as
  marked, so what is typed, composed or pasted replaces it. That ends when the box is left, opened or changed: then
  "New" is a text like any other, also after Undo and Redo. The arrow keys go to other boxes, Ctrl+Enter makes the next
  box, and Backspace deletes the new one, as the owner decided on 2027-01-01. For the moment until it is drawn, a letter
  replaces "New" too. It goes where Mermaid puts it, not where the mouse was. It is in the subgraph of the box that it
  was made from.
- **An arrow without a text** gets one in the middle of its line: select it and type. A text that is deleted whole takes
  its marks (`|yes|`) along. A box without a text stays an empty box. The small shapes that show no text, such as start,
  stop and junction, take none.
- **A link that draws nothing** (`~~~` without a text) is not selected. It goes with its boxes.
- **`A & B --> C`** has two arrows. Text and kind change the clicked one only.
- **Shapes offered:** rectangle, rounded, pill, diamond, circle, hexagon, cylinder, slanted. Others stay as they are
  until one is chosen. A box with an icon or a picture keeps its shape.
- **Kinds offered:** line, dotted, thick; arrow at the end, at both ends, none. Round and crossed ends stay as they are.
- **After Delete** the nearest box that is left is selected. Deleting a box takes its arrows along. Those before and
  behind it are not joined: without B, A → B → C is A and C, each by itself.
- **Backspace or Delete held down** takes one part. The next one needs the key to be let go first. That holds for the
  diagram too that is left after the last box.
- **Tab after the last part,** an arrow if there is one, goes to the diagram with its frame, and so does Shift+Tab
  before the first box.
- **An arrow dropped outside the diagram** makes nothing. The diagram ends where its frame is drawn.
- **Copy, cut and paste** with a box or an arrow selected act on its text, never on the whole diagram. Copy takes all of
  the text as it shows, so with a line break and not with `<br>`. Cut also deletes it, as any text that is deleted
  whole. Paste puts the plain text of the clipboard at its end, and gives one to an arrow without. After both the text
  is open, with the caret at its end, as after typing. So Backspace after a cut does not delete the box. Without a text,
  or with only spaces, copy and cut do nothing. Nor does paste where a part takes no text, or when the clipboard has no
  plain text. The right-click menu has the same.
- **Ctrl+A** with a part selected selects the diagram, which then has its frame as with the caret on it. Once more, it
  selects the document, as in a formula.

### Nothing jumps

After each edit the selected box is held in its place, or the nearest one left after a delete. In height the page
scrolls. In width a diagram that scrolls sideways does so, and another one is shifted within its free room. It is the
left edge of the box that is held, so that a box grows to the right as text does.

Worked out for about 155 edits of each kind on the usual charts: the movement in width that is left at 50, 75 and 90 %
of them is 0, 0 and 9 points after some words more, 0, 19 and 57 after a new box, and 0, 0 and 37 after a deleted one.
The page itself was only tried with the middle of the box held. At the very top of the document the page cannot scroll
up, so the box can move in height there.

The other boxes may rearrange, above all after a delete. A real cure needs Rune. When the diagram is left, the shift
goes back to nothing.

### Diagrams that are not edited, or not whole

| Case | What shows and what works |
|---|---|
| Some lines are not understood | The chart is edited. A note under it: "1 line is not shown." A click on the note goes to that line in Source Edit. The lines stay as they are. This softens [known issue 57](../known-issues.md) |
| A text, `@{ }`, `accDescr { }` or a chain of arrows goes over several lines, or the engine cuts it in two | Drawn, but not edited, with the note "This diagram can only be changed in Source Edit." Mermaid reads on, but the engine reads each line alone and can take a line of a text for a box. A new line could land in the middle. The reader tells it by a quote, bracket, bar or arrow that a line leaves open, an arrow at its start, or a keyword without its rest, such as `accDescr:` or `click A`. The `>` of `A>flag]` is a bracket. A mark within another text does not count, nor do comments, front matter, init directives, and lines of `accTitle:` and `accDescr:`. The same holds for what only the engine leaves open: it ends a statement at the `;` in `A -- x; y --> B`, and reads on after `"C:\"`. An edit would lose what follows. A forgotten closing quote looks the same. It is 1 of the 43 usual charts |
| Our reader and the engine do not find the same boxes | The same |
| No line of a flowchart is understood | The engine draws nothing then, so it is the next case |
| It cannot be drawn: a mistake, a limit, a type that is not supported | A frame with the reason, with the texts of Read mode, and a button to Source Edit at that line. No code shows |
| A type that is not built yet | Drawn, with the caret, copy and delete as above. The same note once the caret is on it |
| A flowchart without boxes and without lines that are not understood | The engine draws nothing. The app shows a frame of 48 points, "Empty flowchart", with a ⊕ for the first box |
| The last box is deleted | It is an empty flowchart, or has the reason if a line is not understood, and stays. The caret is on it, so a new press of Backspace deletes the block |
| A `mermaid` block without any code | "Empty diagram" with a ⊕. The first box writes `flowchart TD` and the box |
| Fence without an end | Code, as today |
| Code gets the language `mermaid`, or loses it | It is a diagram, or code, once the caret leaves the field of the language |

Subgraphs are shown and kept in the first version. Their boxes and arrows are edited like others. A click on the title
or the frame of one selects nothing. An arrow to a subgraph is drawn to a box in it, but is not an arrow of that box: it
is named after the subgraph, and stays when the box is deleted. A subgraph without boxes is not drawn. Its code stays,
and an arrow to it then ends at a box with its name, which takes no text and no shape.

### Insert

As long as only flowcharts can be edited, the command is **Insert flowchart**, and it inserts one at once. When a
second type can be edited it becomes **Insert diagram** with a list of the types that can be edited.

- The example is `flowchart TD`, and below it `A[Start] --> B[End]` with an indent of four spaces. The text "Start" is
  selected. It is in English in all languages of the app, and so is the "New" of a new box.
- It is in the toolbar and in the right-click menu. It goes below the block with the caret or in the empty row that has
  it, as a new table does, and is greyed where Insert table is. The width under which the toolbar becomes one menu grows
  by about 30 points.

## How the source changes

### In a flowchart

`⏎` is a line break. All but three rows ran through the second trial, with the fences and the quote around them. The
deleted text and the last two rows were run on the code alone. The indent is left out where it does not matter.

| Action | Before | After |
|---|---|---|
| Text | `A[One] --> B` | `A[Two] --> B` |
| Text of a box that has only its name | `A --> B` | `A --> B[Bee]` |
| Text that needs quotes | `A[One]` | `A["f(x)"]` |
| All of a text deleted | `A[One]` | `A[" "]`, since `A[]` is an error in Mermaid |
| Text of one arrow of a list | `> A & B --> C` | `> A & B⏎> A --> C⏎> B -->\|yes\| C` |
| Shape | `A[One]` | `A{One}` |
| Kind | `A --> B` | `A -.-> B` |
| Direction | `flowchart TD` | `flowchart LR` |
| Connect B with C, in a quote | `> A --> B⏎> A --> C⏎` | `> A --> B⏎> A --> C⏎> B --> C⏎` |
| New box from B, in an item, CRLF | `  A --> B⏎` | `  A --> B⏎  B --> C[New]⏎`, with CRLF |
| New box, after a bare `>` | `>    A --> B⏎` | `>    A --> B⏎>    B --> C[New]⏎` |
| Delete B from a chain | `A --> B --> C⏎style B fill:#eee` | `A⏎C` |
| Delete the arrow from A to B | `> A --> B --> C` | `> A⏎> B --> C` |
| Delete the only box | `flowchart TD⏎A[One]⏎` | `flowchart TD⏎` |
| New box in a subgraph; `linkStyle` counts on | `A --> B⏎end⏎A --> C⏎linkStyle 1 …` | `A --> B⏎B --> D[New]⏎end⏎A --> C⏎linkStyle 2 …` |
| Delete one of a list | `A & B & C --> D⏎linkStyle 2 …` | `A & C --> D⏎linkStyle 1 …` |

- **Text:** the last mention with a text counts, and only that one changes. Quotes come only when they are needed, and
  stay. A new `"` is `#quot;`, a new `\` is `#92;`, but as it is between `$$` for a formula, and a line break is the kind
  of `<br>` that the code has. A `\` that was there and stays keeps its byte: `A[C:\dir]` becomes `A[C:\dirs]`. It is
  written as `#92;` where not each version of Mermaid shows it: before an `n`, which makes a line break, and before a sign
  such as `.` or another `\`. A blank that does not break counts as a sign, and so does the end of a text with a tag such
  as `<b>`. A label with Markdown (`` "`**a**`" ``) shows and keeps its marks.
- **New lines** have the indent of their neighbour. A new box goes after the last statement of the subgraph of the box
  that it was made from. A box made alone, and an arrow between two boxes, go after the last statement outside all
  subgraphs, which can be an `end` or the header, but not a `subgraph`: named within one, a box from outside would move
  into it. If more code follows on that line, as in `subgraph s; A-->B; end`, the new statement goes there too, after a
  `;`. A new name is the next free capital letter if all names are such, else `n1`, `n2` and so on. It is never a word
  in the code.
- **Deleting** a box takes its `style`, `class` and `click` along, and an arrow its `e1@{…}`, which would else become a
  box. A box that would be lost with an arrow gets a line of its own. A subgraph needs none. Comments stay.
- **Numbers of `linkStyle`:** a line that is not understood can be an arrow for Mermaid, which counts it. So in a chart
  with such a line and such a number, no arrow is added, deleted or put in another order.

### Each edit is checked

An edit is made on a copy. The copy is read again, and has to give exactly the chart that is wanted, in one diagram
block at the same place. Only then does it count. If no way of writing it does, nothing changes, and a note says so,
such as "This text cannot be written in a flowchart." In the trials that was, but for broken code, a text
like `` `x` `` in backticks alone.

An edit that takes the chart over a limit that can be counted is not made, with a note: size of the code, length of a
line, items, dotted arrows. If the engine can still not draw what an edit gave, the last picture stays at half strength
with the reason. Then only typing on, Undo and leaving work.

### Quotes, items, line endings

- Fences, info string and all other lines stay. `~~~` stays `~~~`.
- A new line gets the line ending of the document, and the quote marks and indent of its block. After a bare `>`, the
  first space belongs to the quote. So a line whose code begins with a space gets one more there.
- A deletion of whole lines takes their own prefixes along, and the next line keeps its own. One that joins two lines
  takes the prefix of the second. The first and the last line of each edit have to read as they should.
- **Longer fences.** If an edit makes a line of code that would close the block, the same edit makes both fences one
  mark longer than that line. No edit of a flowchart can make one, since each label stands within a line. The rule is
  for `math` blocks and for later types, and is built with the first of them.

### Deleting the block

A closed diagram counts for the rules of deletion as a block without text of its own, as `***` does, and not as code.

- The block goes, from fence to fence. One empty line with the caret takes its place, with the quote marks, indent and
  marker that were there. The same holds for a diagram that a selection takes whole.
- It is always deleted, also where the blocks beside it then read otherwise, since the diagram kept them apart: two
  numbered lists can become one, and indented text below can go into a list above
  ([known issue 41](../known-issues.md)). That was so for 3 % of 262,836 documents tried, as with a table today. Undo
  brings all back.

### Insert

An opening fence with `mermaid`, the example, and a closing fence, with an empty line on each side where other text is.
The marks are of the kind that the nearest fence has, else backticks. No line break is added at the end of the document.

### Faults to fix first

Two faults in today's rules for code can break a block in an item. `math` blocks and code need this too.

1. **The block falls out of its item** when one deletes from an empty line without an indent into the next line. This is
   [known issue 55](../known-issues.md).
2. **An indent changes** when text is typed after a bare `>`, or on an empty line without the indent of its item.

One rule mends both: the first and the last line that an edit writes text into get what they lack of their prefix, and
nothing more. In a trial of 38,217 edits, 1,235 needed it, and all came out right with it.

## Typing, saving and undo

- **Each key** changes the document, and the picture follows. The text of the box is drawn by the field, and the picture
  leaves it out, so nothing shows twice.
- **What waits:** spaces and line breaks at the ends of a text have no effect in Mermaid. They stay in the field until a
  letter follows, and are dropped when it closes. Text that an input method composes waits too.
- **Saving,** Undo, a click elsewhere and a change of mode write composed text first, as elsewhere in Edit mode. Saving
  writes the document as it is, in the middle of a word too, and leaves the field open.
- **A very large diagram,** whose new drawing has more than 500 lines of text, gets it once typing pauses for 0.3
  seconds. Until then the field grows over the old one, on a plain ground. A smaller drawing, a reason, and what other
  actions than typing give show at once. A slow diagram works the same: only the last code waits for the thread.
- **While the picture is behind the code,** a box that it lacks has its field at the handle it came from, else at the
  upper left of the diagram. A click finds a box by its name, and an arrow by its ends and its place among those with
  the same ends. If it is gone, or one with these ends came or went, the click does nothing. No click or key waits for
  the new picture.
- **Undo steps:** the typing in one text is one step, with the ends that a run has in a paragraph: the caret is moved, 2
  seconds pass, a save. Deleting letters is a run of its own, as there. A new box with the text that is typed into it at
  once is two. Cut, paste, connect, shape, kind, direction and delete are one each, and so are Insert and Delete
  diagram. Typing after a cut or a paste is a new step.
- **After Undo or Redo** of an edit in the open text it stays open, with the caret where it was, or at its end if the
  edit had replaced all of it. After another step in the same diagram its box or arrow is selected if it is there,
  else the nearest, else the diagram. A step elsewhere takes the caret there, onto a diagram but not into it.
- **When the file changes on disk** the selection or open text stays if the box is still there, or an arrow with the
  same number and ends. A change of mode ends both.

## Errors

| Error | What happens |
|---|---|
| The edit is refused | Nothing changes. The note is announced and goes with the next key |
| A place is missing in the tree | That box or arrow cannot be selected with the mouse. Tab still reaches it, with the frame around the diagram |
| A Rune update changes the tree | A test fails before it is taken in. If it still happened, the diagram is drawn and not edited |
| The engine takes over 2 seconds, or panics | As in Read mode: the last picture stays, with the reason |

## Design

- **`nagira-markdown`, `flowchart.rs`:** the reader. Each statement, box, arrow, label and subgraph has its byte range.
  Lines that are not understood are kept as such. About 900 lines in the trial. It knows nothing of the UI or the
  engine.
- **`nagira-markdown`, `flowchart/edit.rs`:** from chart and action to a list of byte changes, or nothing. It
  reads the result again. About 1,250 lines in the trial.
- **`nagira-markdown`, `edit/fenced.rs`:** the code of a fenced block without prefixes, and changes in it as one
  replacement in the document. Prefixes, line endings, longer fences and the check of the block are here. Shared with
  `math` blocks. The function that takes prefixes off today also takes indents off, so it does not fit.
- **`nagira-markdown`, the split:** a diagram is one piece of the page, however long.
- **`nagira-core`:** the steps of undo with their names, and the place "on a diagram, on this part".
- **`nagira-ui`, `diagrams/places.rs`:** the only module that reads the hidden fields of Rune's tree. It runs on the
  thread for diagrams, right after the drawing and from the same layout. It gives plain data: for each box and arrow
  its rectangle, outline, line and label. An arrow is found by its number in the code. Boxes and arrows are compared
  with those of the reader. The places belong to the drawing of a flowchart and count in its bytes, so that the first
  click on a diagram finds its box.
- **`nagira-ui`, `page/diagram.rs`:** what is under the pointer, frame, handle and line, the field and the keys. The
  field is a real Rune text field, and it is there as soon as a part is selected, still clear. So typing, input methods
  and screen readers need no extra path. While it is clear, the caret is at the end of its text. The keys for the part,
  such as Backspace, Tab, Ctrl+A, Ctrl+C and Ctrl+X, are taken before the field has them.
  Once the text is open, the field has Backspace, Delete and Ctrl+A, held down too. The field lies in the row over the
  drawing and not within what is scaled, with the font size of the zoom.
- **Backspace and Delete held down.** Rune tells the repeats of a held key from a press (`Tx::key_repeat`). With a part
  selected or the frame on the diagram they are taken and do nothing, else they would delete the text of the next box.
  Once a press has deleted the diagram, the caret is in a row for text, where repeats do count. So the page remembers
  that this press is used up, and takes its repeats until the next press.
- **The page's mouse layer** stays the only one. It asks what is under the pointer and passes on the point in the
  drawing.
- **`nagira-ui`, `page/bar.rs`:** the bar and its place.
- **`nagira-i18n`:** all texts of the app in all four catalogs: bar, menus, notes, names for screen readers, steps of
  undo.
- **Shared with formulas,** whichever is built first: the caret on a block with its frame, deleting such a block, the
  rules in `edit/fenced.rs`, the two faults, and the bar with its place, its focus with F6 and its way back.
- **Speed.** Reading, editing and checking are on the UI thread. For 150 boxes one reading takes 0.2 ms. An edit has at
  most four ways to be written, and each is read once, so about 1 ms is expected for all of it. Which boxes of a split
  list need a line of their own is told from the chart: the trial read again for each of them, some 600 times for one
  arrow of a list of 180. Picture and places come together and are swapped in one frame. A pasted text that takes the
  code over its limit is refused before the field has it, so that Rune never lays out megabytes. The spaces and line
  breaks at its ends count for this, although they are not written.

## Limits, memory, and nothing while idle

- The limits are those of [Read mode](2026-12-24-diagrams.md#limits). The reader is given those for size, lines, items
  and depth, and stops at them. Without the one for items, 32 KB of `a&a&… --> b&b&…` gave it 1.9 million arrows.
- Chart and field are kept for the one diagram with the caret. For another one there is only the drawing.
- Codes typed on the way are not kept: there is the last good drawing and the new one. A selected diagram leaves at most
  one slow thread behind, so that others are still drawn. While one is selected, the thread for diagrams stays, so that
  a key does not start a new one.
- Nothing runs while nobody types, but for the blinking caret of Rune. A document without diagrams costs nothing.

## Phones

Edit mode is not on phones before M5. A tap and a pull from ⊕ worked with the events of Rune. There the handle has to be
an element of its own, 44 points large, that takes the finger at once. Else the page scrolls first. The bar goes above
the keyboard. Backspace held down on a keyboard on the screen reaches the page as presses, not as repeats. So stopping
on the diagram needs another sign there, such as the time between them.

## Accessibility

- The diagram is a group named "Flowchart, 4 boxes, 4 arrows". With the caret on it, it says that Enter edits it.
- A selected box is a text field named "Box Ready?", with "2 of 4. Arrows to Go, Wait." as its description. An arrow is
  "Arrow Ready? to Wait" with its text.
- Each action is announced: connected, deleted, not possible. The bar is a toolbar, and its buttons have names.
- All can be done with the keys alone. The frame has a contrast of 3:1 in both themes, and handle and target are told by
  their form too.

## Stages

Stages 2 to 4 are built as small tasks, in the order of
[the plan](../plans/2026-12-25-diagram-editing.md#the-first-version-in-small-tasks), and can be released on the way. The
first version changes texts, adds boxes, and deletes boxes and arrows. It does not connect two boxes that are there
already: that comes right after it. The bar comes later too. Until then the mouse adds and deletes through the
right-click menu and a plain plus on the selected box, and the notes are in the panel that formulas have. The sizes are
guesses in lines, with tests.

| Stage | What it brings | Lines |
|---|---|---|
| 1. Rules | The two faults, prefixes. A diagram is still code on the page | 400 |
| 2. Drawn in Edit mode | A diagram as one piece, pictures, the caret on them, deleting the block, reasons, copy, selection, commands, Show in Source Edit. A diagram without boxes has a reason until stage 4. From here on, diagrams are changed in Source Edit only | 1,300 |
| 3. Texts of a flowchart | Reader, changes in the code, places, selecting, field, keys, copy, cut and paste of a text, screen reader, keeping the place, the note for lines | 3,000 |
| 4. Boxes and arrows | Handle, connect, new box, delete, the bar with shape, kind and direction, the empty flowchart | 2,500 |
| 5. Insert flowchart | The command and the example | 300 |
| 6. Subgraphs | Title, new, delete, moving a box in and out. Not tried yet | 1,000 |

Later, each with a design of its own:

| Types | What the first trial says (one example each) |
|---|---|
| State | Closest to flowcharts. Places are there. Start and end have made-up names |
| Sequence | Places are there. The order in time matters, so "insert between" is the main action |
| Class, entity relationship, requirement, C4 | Places are there. Lists of members or fields in a box, so a small table in it |
| Mindmap, block, Git graph | No places: one single shape. A mindmap is easy to write, as it is a tree of indents. Needs Rune |
| Pie, Gantt, timeline, XY, quadrant, journey, Sankey | A small table beside the live picture. Places are not needed. Not tried |

Stage 2 also corrects what the specs for diagrams and Edit mode say of diagrams.

## Tests and measures

1. Opening, selecting and leaving changes no byte and adds no step, for the corpus and for documents with diagrams in
   quotes and items, with both fences, CRLF, and no final line break.
2. Random edits in all these surroundings: the block stays one diagram, the chart is the wanted one, no byte outside
   the changes differs, lines that are not understood are the same, and undo gives the first bytes.
3. Reader and engine agree on the examples and on generated charts, with and without faults.
4. The places of all shapes and arrows are found in a chart that has all of them. This fails when Rune changes.
5. A click in the middle of each box, label and line selects it, at zooms of 50, 100 and 300 %, scrolled sideways too.
6. The field is within half a point of its box, and has the lines of the picture, for each key of a long text.
7. The selected box moves by less than 1 point in height in the middle of a document, for all actions.
8. All of the table of actions works with the keys alone. No code and no fence shows at any place of the caret.
   Backspace held down deletes one part, and no text of the next. Held down in the text below, it stops on the diagram,
   as Delete does from above. The press that deletes the diagram deletes nothing more while it is held.
9. In a release build, a key takes less than 16 ms with its frame with 150 boxes and in a document of 20,000 lines, and
   so does a move while an arrow is pulled. For 50 boxes the picture follows by the second frame.
10. After 1,000 keys as much memory is held as after 100, and an open diagram uses no processor time.
11. By hand: Japanese input on Windows, Narrator, both themes, a trackpad.

## Risks

- **Hidden fields of Rune.** Each update can break the places. The module is small and has its test, but an update may
  have to wait. A public function in Rune would end that.
- **Deleting rearranges.** The held box helps the eye, but a large chart can look new. Only Rune can keep a layout.
- **Typing can turn a chart.** The engine lays out a wide chart from top to bottom. Some words more did that, or the
  opposite, for 9 of 159 boxes. If it disturbs, the last picture stays until the text is done.
- **Pictures from the thread** come in the second frame for 50 boxes and up to the fourth for 150. Field and picture stay
  together, since both are drawn from what the last picture brought. Until it comes, text that is typed fast can pass
  the edge of its box.
- **The engine is not Mermaid.** All checks are against the engine. What GitHub makes of an edit was not run, above all
  for shapes. A set of results is looked at by hand there.
