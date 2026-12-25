# Diagrams in Edit mode

Date: 2026-12-25. Status: **decided, not built yet**. Milestone M4 of
[the roadmap](../plans/2026-12-19-development-roadmap.md). It builds on [diagrams](2026-12-24-diagrams.md) in Read
mode, which has to be done first, and on [Edit mode](2026-12-22-live-preview-editing.md).

## Intent

Someone who writes a document can add a Mermaid diagram and change it without leaving the formatted page. The diagram
stays drawn there. Its code opens in a small editor with a picture that follows what is typed.

## Goals

- A diagram shows in Edit mode as in Read mode. The ```` ``` ```` fences never show, not even at the caret.
- A click on it, or Enter with the caret on it, opens the editor.
- The text above the diagram never moves, and the text below moves at most once, when the editor closes.
- Everything typed is in the document at once. There is one undo history, and nothing to apply or to lose.
- An edit changes only the bytes it has to ([round-trip fidelity](../round-trip-fidelity.md)).
- "Insert diagram" offers a starting example for each type.

**Not a goal:** formulas and chemistry (a spec of their own), dragging boxes, changing a label on the drawing, coloring
or completing Mermaid code, saving a picture as a file, types that the engine does not draw.

**Anti-goals:** a second copy of the code that can differ from the document. Formatting the code. Correcting it.

## What was tried

With small programs outside the repository, in release builds on the dev PC, without a window. They used the drawing
code of the app, its editing rules and Rune, but not the page itself. So the times have to be measured again when it is
built.

| Question | Result |
|---|---|
| Time for a usual diagram | The 17 examples below: 0.03 to 0.27 ms in the median, 3.5 ms at most. The first one on a new thread: 4.4 ms |
| Larger flowcharts | 25 boxes 1.6 ms, 50 boxes 3.7 ms, 150 boxes with 240 links 17 ms |
| A sequence with 90 messages | 2 ms |
| Typing the examples letter by letter | 2,104 steps. 664 have no drawing, nearly all before the first line that can be drawn. After the first drawing, 33 have none |
| How often the size changes then | Up to 38 times for one example. In the page, the text below would move each time |
| A key in a field with 32 KB of code (400 lines) | 0.3 ms with its frame, 0.6 ms at most |
| Opening a panel over the page | No row of the page moved: in a wide window, a narrow one and one of 360 × 420 points |
| Rune's own anchoring | Low on the page, the panel ran out of the window, or was 9 points high. With the diagram scrolled far away it was not drawn, but still took the keys |
| A panel that is placed by its own rule | Stays whole and visible in all these cases |
| Input methods, Escape, screen reader | Text composes and is written. Escape closes once. The code has its name and text, the picture is a figure |
| 29,006 random edits of code in 528 documents, with today's rules, not counting spaces at the end of a line | None touched a byte outside the code. 81 broke the block, and 459 changed an indent: see [faults to fix first](#faults-to-fix-first) |
| Insert diagram with today's rule for new blocks, in 12 places | Right in all: in quotes, items, with CRLF, at the end without a line break |
| Deleting a diagram with today's rules, in 11 documents | Left an empty block in 6, so it needs [another rule](#how-the-source-changes) |
| Deleting it with that rule, in 262,836 documents | The diagram goes in all. In 97 % the blocks around it read as before. In the others one of them reads otherwise, as it does today when a table is deleted |

The phone in [performance](../performance.md) takes about seven times as long, so most usual diagrams stay under a
frame there too, and the slowest of them take one or two.

## Ways to build it

| Way | For | Against |
|---|---|---|
| **A. A card in the page,** below or beside the drawing | The least work. It scrolls with the page | It pushes the text down when it opens, and again with each new size of the picture. Beside a drawing of 750 points there is no room, and Gantt, XY and Sankey are that wide |
| **B. A form in front of the page,** like the one for links, with Apply and Cancel | Simple. The page stands still | A second copy of the code, with its own undo. What is typed is lost when the file changes on disk ([known issue 45](../known-issues.md)). It has to write the prefixes of quotes and items itself |
| **C. A panel over the page that holds the page's own field** | One text, one undo. The rules for quotes, line endings, paste and input methods are there already. The page stands still | The panel has to be placed by our own code. It covers some text while it is open |

**Taken: C.** It is the only one where the page stands still and nothing typed can be lost. It costs more than B in the
drawing code, and less in the editing code. No new dependency is needed.

## What one sees and does

### On the page

A `mermaid` block with a closing fence is a diagram, as in Read mode, and looks the same. While it is worked out, or
when it cannot be drawn, its code shows, with the reason under it.

- **The arrow keys** stop on a diagram. It then has a frame in the accent color, and no text caret shows. The next arrow
  goes on to the block after it. At the end of the document, Down opens the empty row below, as after a table.
- **Enter** opens the editor, with the caret at the end of the code. So does one **click**.
- **Backspace and Delete** delete the diagram: the whole block with its fences, in one step. Backspace at the start of
  the text below goes onto the diagram first and deletes nothing. So does Delete at the end of the text above.
- **Typing or pasting** on a diagram goes below it, as in an empty row there: typed text begins a paragraph. It never
  replaces the diagram. Tab does nothing.
- **Copy and cut** take the block with its fences, so that it is a diagram where it is pasted.
- **A selection over several blocks** takes a diagram whole and marks it, as it does a table.
- **Commands for blocks:** on a diagram only Quote, Bulleted list and Numbered list work. They go around the whole block
  or come off it, as with code today, and the caret stays on it. Paragraph, the headings and Code block are greyed. So
  is Task list, since Markdown has no box before a block of code. The commands for text and links are greyed as in code.
  Insert table, Insert diagram and the numbering of a list work as elsewhere. The button with the type of the block says
  "Diagram". Where a command would change another block, nothing happens, as today
  ([known issue 44](../known-issues.md)).
- **The same commands over several blocks:** Quote and the two lists take a diagram along. Paragraph, the headings and
  Task list leave it as it is. Code block puts its source in the code with the rest, as it does with a table.
- **The right-click menu** has Edit diagram, Delete diagram and Code language.

### The editor

A panel over the page, as wide as the text of the page. The picture is on top, where the drawing is on the page, and the
code is below it. This is the same in a wide window and in a narrow one: many drawings need the whole width, and the
drawing does not jump when the panel opens.

- **Place.** The top of the panel is at the top of the drawing. If there is no room below, the panel is as much higher
  as it needs. It keeps 8 points from the edges of the page area. The wheel beside it scrolls the page, and the panel
  goes along until it is at an edge. It stays there and stays visible, since it has the caret.
- **Size.** The picture gets the height of the drawing, but at least 240 and at most 300 points, and never more than
  half of the room. This height is set on opening and stays. A larger picture shrinks to fit. The code gets up to 220
  points and then scrolls. The room for it is reserved, so the panel does not move when lines are added.
- **The page behind** keeps the old drawing until the panel closes. Then the row changes once.
- **Closing:** Escape, the button Done, or a click on the page beside the panel. A click on the toolbar, such as on
  Undo, leaves it open. With Escape and Done the caret is on the diagram. With a click it goes where the click was. All
  that was typed stays. Undo takes it back.

### Typing

- The picture follows each key. There is no delay: usual diagrams take less than a frame. A slow one is worked out off
  the UI thread, and only the last code waits for it.
- **A very large diagram,** with more than 500 lines of text in its drawing, gets its new picture once typing pauses for
  0.3 seconds. The first frame with such a drawing can take 40 ms, and each key makes a new one. It is the new drawing
  that counts: one with fewer lines shows at once, and so does a reason. Until the pause the old picture stays as it is.
- Text that an input method is still composing is not in the document yet, so the picture waits for it.
- Enter, Tab, the arrows and paste do what they do in a code block today.
- **The caret stays in the code.** No key that moves it, and no drag that starts in the code, takes it or a selection
  out of the panel. The arrows stop at the ends. Home and End go to the ends of the line, and with Ctrl to the ends of
  the code. On a Mac, Cmd does that, with Up and Down too. Page Up and Page Down move the caret by as many lines as are
  seen, and never scroll the page. Ctrl+A selects the code.
- Backspace at the start of the code and Delete at its end do nothing, unlike in other code, also in an empty diagram.
  Else holding Backspace down to clear the code would delete the diagram too, and Delete would go on to the block below.
- The commands for blocks are greyed in the panel, and so are Insert table and the numbering.
- **Paste of a whole block:** if the pasted text is one fenced `mermaid` block and nothing else, only its code goes in.
  People copy diagrams with their fences.

### When the code is wrong

- The last good picture stays, at half strength. Under it is the reason, with the texts of Read mode, such as "Line 2 of
  this diagram cannot be read." It is announced to a screen reader once typing pauses for a second.
- A click on a reason or a hint with a line puts the caret at the end of that line.
- If there was no picture yet, the room for it is empty, with the reason in it.
- Saving writes the code as it is. After closing, the page shows the code with the reason.
- **Lines the engine leaves out.** The engine skips many lines that it cannot read, and says nothing. Of 324 wrong lines
  tried, 278 could be found by drawing the diagram again without the line: the drawing is the same. Mindmap and timeline
  take any line, so nothing is wrong there. Of 91 right lines, 2 change nothing either: a closing `}` and
  `dateFormat YYYY-MM-DD`. So a hint says "Line 3 changes nothing in the drawing." If there are several such lines, it
  names the first. It is announced like the reason. The lines changed since the panel opened are checked, 20 at most,
  once typing pauses for a second, and only if the diagram takes less than 10 ms. That is done on the thread for
  diagrams, and stops when newer code comes. Not checked are empty lines, comments (`%%`), lines that hold only
  brackets, and `dateFormat`.

### Undo

- Each step is a step of the document. Opening and closing the panel end a run of typing.
- While the panel is open, undo of a step in this diagram leaves it open, and the page does not scroll. Undo of a step
  elsewhere closes it, and the caret goes there.
- Undo never opens the panel. If a step in a closed diagram is undone, the caret goes on the diagram and the drawing
  changes on the page.
- Insert diagram, Delete diagram and a paste are one step each.

### Special cases

| Case | What happens |
|---|---|
| Empty diagram | A frame 48 points high with the text "Empty diagram". It opens like any other |
| It cannot be drawn: a type that is not supported, a mistake, or a drawing over a [limit of Read mode](2026-12-24-diagrams.md#limits) | The code with the reason on the page. It opens in the panel like any other, so that it can be corrected there |
| The code itself is over a limit for its size there, or has more than 1,000 lines | Code with the reason, edited in the page as today. If typing takes a diagram over the limit, the panel closes and the caret stays at its place in the code |
| Fence without an end | Code, edited in the page as today |
| The language is changed to another one | It is code. The panel closes, and the caret stays at its place in the code |
| The language of code becomes `mermaid` | It is a diagram. If the caret was in the code, the panel opens |
| The file changes on disk | As today. The panel stays open if the caret is still in a diagram, and closes if not |
| Change of mode | The panel closes. The caret stays at its place in the text |

### Insert diagram

A button on the toolbar and an item in the right-click menu. Both open a list of the 17 types, by name in the language
of the app. A choice writes the example and opens the editor with the caret at the end of the code.

It goes below the block with the caret, or in the empty row that has it: the same place as a new table. It is greyed
where Insert table is: in code or HTML without an end, in an empty task, in an item with no space after its marker, and
in an empty line that is indented as code is. It is greyed in the editor of a diagram too. The toolbar needs one more
button, so the width under which it becomes one menu (650 points) grows by about 30.

## How the source changes

- **An edit of the code** changes the bytes of the code only. The fences, the info string (`Mermaid title=x`), the
  spaces before the fence and all other lines stay.
- **A new line** gets the line ending of the document, and the quote marks or indent of its block. An empty line in
  pasted text gets them without spaces at the end. The line that Enter opens has them whole, as today.
- **The last line break** before the closing fence belongs to the block. The first text in a block without any line
  brings one along.
- **Fences.** `~~~` stays `~~~`, and backticks stay backticks. A line of code can close the block too early: after the
  quote marks and indent of the block, less than four columns of spaces or tabs, then at least as many marks of the same
  kind as the opening fence has, then only spaces or tabs. If an edit makes such a line, the same edit makes the fences
  one mark longer than the longest such line. A closing fence that is that long already stays. That is one replacement,
  from the opening fence to the closing one, with the bytes in between as they were. It is one step to undo. The fences
  do not get shorter again by themselves. Code that is not a diagram keeps today's rules for now, and gets this one
  later.
- **Marks that cannot close it** change nothing: backticks in a `~~~` block, a shorter run, or a run with text after it.
- **Deleting a diagram** goes as Delete table does today, or as deleting a selected line across the page (`***`). For
  the rules of deletion, a closed diagram counts as such a block, one without text of its own, unless its code is over a
  limit for its size. Today it counts as code. Of eleven documents tried, that left an empty `mermaid` block in six: in
  quotes, in items, at the end of the document, and before another block of code.
  - The block goes, from its opening fence to its closing one. An empty line with the caret takes its place, with the
    quote marks, the indent of its item and the marker that were there. All else is as for a table: the empty line that
    an item without text needs above it, what stays between the blocks around, and what typed text does there.
  - The same holds for a diagram that a selection takes whole, alone or with other blocks. The blocks that go leave one
    such line together, or none if a block at an end of the selection keeps some of its text. The caret is there then.
    What was nested in an item that goes comes out one level, as today.
  - **It is always deleted,** also where a block beside it then reads otherwise. No character of the other blocks
    changes, but the diagram kept them apart. Text or code with an indent, below a diagram that is below a list, goes
    into the last item of the list. Two numbered lists become one, so the numbers of the second go on from the first.
    Two blocks of indented code become one. In an item with more than one space after its marker, what is below the
    diagram can change its type or indent, or go into the item ([known issue 41](../known-issues.md)). Undo brings the
    diagram back, and the blocks as they were. So does text typed on the empty line, which keeps them apart again.
  - If the blocks above and below touched the diagram, up to three empty lines are between them afterwards.
- **Insert diagram** writes an opening fence with `mermaid`, the example, and a closing fence. The fence has three
  marks, of the kind that the nearest fence above has, or else the nearest below, or backticks. There is a blank line on
  each side where other text is. No line break is added at the end of the document. The edit is tried on a copy first,
  and made only if it gives one more diagram, with this code, and leaves the others as they are.

For example:

| Before | After Insert diagram |
|---|---|
| `a`, caret in it, no line break at the end | `a`, empty line, block, no line break at the end |
| `> a` | `> a`, `>`, then the block with `> ` before each line and `>` for its empty lines |
| `- a`, `- b`, caret in `a` | `- a`, empty line, the block with two spaces before each line, empty line, `- b` |
| `a`, three empty lines, `b`, caret in the middle | `a`, empty line, block, empty line, `b` |
| A document with CRLF | The same, and all new lines end with CRLF |

### Faults to fix first

The trial found two faults in today's rules for code. They are not only about diagrams, but a diagram would break
without a sign of why. The first is also known issue 55.

1. **The block falls out of its item.** In a list item, an empty line of code often has no indent. A deletion from such
   a line into the next one leaves a line without the indent, which ends the item, and the block with it. Smallest case:
   `- a`, empty line, then with two spaces before them ```` ``` ````, `x`, an empty line without spaces, `yz` and
   ```` ``` ````. Delete from the empty line up to before `z`.
2. **An indent changes.** After a bare `>`, the first space belongs to the quote. Text with an indent that is typed
   there, or comes there by a deletion, reads one space shorter. On an empty line without the indent of its item or its
   fence, it reads shorter by that indent. In an item in a quote it can read one space longer. A mindmap reads its
   levels from the indent.

One rule mends both. It looks at the first and the last line that an edit writes text into or joins. If such a line
would read otherwise than wanted, it gets what it lacks of the quote marks, the space after a `>`, and the indent of its
item and fence, and nothing more. A line that reads right keeps its start: a letter typed in `>x` adds no space there.
No other line is touched. In a second trial, with more kinds of quotes and fences, 1,235 of 38,217 edits needed the
rule, and all of them came out right with it.

## The starting examples

All 17 are drawn by the engine, in the wide and in the narrow layout. A test keeps it so. They are in English in
all languages of the app. The `%%` lines are the names here and not part of the examples.

```text
%% Flowchart
flowchart TD
    A[Start] --> B{Ready?}
    B -->|Yes| C[Go]
    B -->|No| D[Wait]
    D --> B

%% Sequence
sequenceDiagram
    participant A as Ann
    participant B as Ben
    A->>B: Question
    B-->>A: Answer

%% Class
classDiagram
    class Animal {
        +String name
        +move()
    }
    Animal <|-- Dog
    Animal <|-- Bird

%% State
stateDiagram-v2
    [*] --> Open
    Open --> Closed: close
    Closed --> Open: open
    Closed --> [*]

%% Entity relationship
erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ ITEM : contains
    CUSTOMER {
        int id
        string name
    }

%% Gantt
gantt
    title Plan
    dateFormat YYYY-MM-DD
    section First part
    Design :a, 2026-01-05, 5d
    Build :b, after a, 10d
    section Second part
    Test :after b, 5d

%% Pie
pie title Time
    "Work" : 50
    "Rest" : 30
    "Play" : 20

%% Mindmap
mindmap
  root((Topic))
    First idea
      Detail
    Second idea

%% Timeline
timeline
    title History
    2024 : Idea
    2025 : First version
    2026 : Second version : New team

%% User journey
journey
    title My day
    section Morning
      Get up: 2: Me
      Coffee: 5: Me
    section Work
      Meeting: 3: Me, Team

%% Git graph
gitGraph
    commit
    branch feature
    commit
    commit
    checkout main
    merge feature
    commit

%% Quadrant
quadrantChart
    title Tasks
    x-axis Not urgent --> Urgent
    y-axis Not important --> Important
    quadrant-1 Do now
    quadrant-2 Plan
    quadrant-3 Drop
    quadrant-4 Hand over
    Report: [0.8, 0.9]
    Email: [0.7, 0.2]

%% XY chart
xychart-beta
    title "Sales"
    x-axis [Jan, Feb, Mar, Apr]
    y-axis "Pieces" 0 --> 100
    bar [30, 50, 40, 80]
    line [30, 50, 40, 80]

%% Sankey
sankey-beta
Income,Rent,40
Income,Food,25
Income,Savings,35

%% Block
block-beta
    columns 3
    a["One"] b["Two"] c["Three"]
    d["All of them"]:3

%% Requirement
requirementDiagram
    requirement speed {
        id: 1
        text: Opens within a second
        risk: medium
        verifymethod: test
    }
    element app {
        type: program
    }
    app - satisfies -> speed

%% C4
C4Context
    title Shop
    Person(customer, "Customer")
    System(shop, "Shop")
    System_Ext(bank, "Bank")
    Rel(customer, shop, "Orders")
    Rel(shop, bank, "Pays with")
```

## The parts of code

- **`nagira-markdown`, the split.** A diagram is one piece, unless its code is over a limit for its size. Other code is
  still cut after 64 lines or 16 KiB. The rule for what a diagram is stands in one place, for Read mode and Edit mode.
- **`nagira-markdown`, the edit rules.** The two faults above, longer fences, deleting a diagram, and the code of a
  pasted block.
- **`nagira-core`, the history.** Two kinds of step: a diagram was inserted, a diagram was deleted.
- **`nagira-ui`, the page.** A new place of the caret: on a diagram. An empty field without a visible caret takes the
  keys and the input method there, as in the empty row below a table. Text goes through the same path as that row, so it
  begins a paragraph below. When an input method starts to compose there, that row opens, so that its text can be seen.
- **`nagira-ui`, the panel.** It is open while the caret is in the code of a diagram, so there is no second state that
  could differ. Only a plain click, Enter, Edit diagram, Insert diagram, or code around the caret that becomes a diagram
  brings the caret there. A click counts once the button is up, so that a drag from a diagram selects. Anything else
  that would, such as a right-click, Ctrl+Home, an undo, a change of mode, or a document that starts with a diagram,
  puts it on the diagram. Nothing lies behind the panel: the layer that takes the mouse on the page does so
  beside it too, and lets the wheel through. In the trial, a layer of its own stopped the wheel. The panel holds the
  field that the page would show, the picture, the reason and Done. On opening it keeps the old drawing for the page,
  the last good picture and the height for it. It takes Page Up and Page Down itself: when all of the code is seen, Rune
  gives these keys to the page behind. Its place comes from where the row was in the last frame. If the row is
  not built, the last known place counts.
- **`nagira-ui`, the drawings.** The cache of Read mode, with one more rule for the open editor, see below.
- **`nagira-ui`, the commands.** Insert diagram, next to Insert table, and the examples as text in one file.
- **`nagira-i18n`.** All new texts in all four catalogs: the types, the commands, the panel with its hint, and the two
  steps of undo.

## Limits, memory, and nothing while idle

- The limits are those of [Read mode](2026-12-24-diagrams.md#limits), for the code and for the drawing. In Edit mode a
  block of more than 1,000 lines is code too, since it would be one field. The trial went up to 400 lines, so this one
  is measured in stage 1, which makes it one field.
- **Codes typed on the way are not kept.** For an open editor there are two drawings: the last good one and the new one.
  When a newer code comes, a waiting one is dropped, and what is known about the old one goes, unless a row of the page
  shows the same code. An undo on the page, and typing in the page in stage 2, drop the old code in the same way.
- **A slow diagram while typing.** Three threads can be left behind, and then no diagram is drawn. An editor may leave
  only one behind. Until that one ends, the editor shows the last good picture and the reason, and then draws the last
  code. So the other diagrams of the page go on.
- The thread for diagrams stays while the panel is open, so that a key does not start a new one. It ends when the panel
  closes.
- Nothing runs while nobody types: no timer, no blinking of our own, no check of lines. The pauses of a second
  and of 0.3 seconds are one timer after the last key.
- A document without diagrams starts no thread and holds no panel, as today.

## Phones

Edit mode is not on phones before M5, so nothing here shows there yet. The design is ready for it: the panel is then a
sheet over the whole page area, above the keyboard, with the picture on top, the code below, and Done. Rune gives the
height of the keyboard and the safe edges. In 360 × 420 points the picture had 182 points, and there was as much
for the code and Done, about nine lines of code. A tap opens it, and the back gesture closes it.

## Accessibility

- With the caret on it, a diagram is read as "Diagram", with its code as the description, and that Enter edits it.
- The panel is a group named "Diagram editor". The code is a text field named "Code of the diagram", the picture a
  figure, and Done a button.
- The focus goes into the code on opening, and back to the page on closing.
- Tab indents the code, so it does not go to Done. Escape does the same as Done, and the description of the field says
  so.
- The frame around a diagram has a contrast of at least 3:1 in both themes. A wrong state is told in words, not only by
  the paler picture.

## Stages

Each can be merged by itself. The sizes are guesses, with tests.

| Stage | What it brings | Lines |
|---|---|---|
| 1. Rules | The two faults, longer fences, a diagram as one piece and what a key in it costs. Nothing new shows | 500 |
| 2. Drawn in Edit mode | Drawings on the page, the reasons under code that is not drawn, the caret on them, delete with its rule, copy, selection, the commands for blocks. Until stage 3, Enter or a click shows the code in the page, and it is drawn again when the caret leaves | 1,000 |
| 3. The editor | The panel with the picture, its keys, its reasons, undo, the rules for slow and for very large diagrams | 1,000 |
| 4. Lines that change nothing | The hint under the picture | 250 |
| 5. Insert diagram | The commands, the examples, the names | 500 |
| 6. Phones | The sheet, together with Edit mode on phones in M5 | 300 |

Stage 5 needs stage 2 only. Stage 2 also corrects the sentences on Edit mode in the specs for diagrams and live-preview
editing. One of them says that the blocks below a deleted selection keep their type and level, which is not always so.

## Done when

1. The test corpus, which has no diagram yet, gets documents with them: in quotes and items, with both fences, with
   CRLF, and without a line break at the end. Each opens in Edit mode and is written with the same bytes. Opening and
   closing the editor changes no byte and adds no step to undo.
2. A random test edits code in quotes, items and both, with all line endings, both fences, empty lines without a prefix
   and lines that would close the fence. The block stays one diagram with the wanted code, and no byte outside the
   block changes. No line that already reads right gets a prefix. Undo of all steps gives the first bytes.
3. No fence shows in Edit mode, at any place of the caret, also after an undo, a reload and a change of mode.
   Deleting a diagram takes it away in all combinations of blocks above, below and around it, and undo gives the first
   bytes. No line of another block changes, and one reads otherwise only in the cases that the rule names. Quote and the
   lists on a diagram change nothing in its code.
4. When the editor opens, and at each key in it, no row of the page moves, also with Page Up and Page Down. When it
   closes, no row above the diagram moves.
5. In windows of 1100 × 760, 480 × 640 and 360 × 420 points the panel is whole and inside the page area, with the
   diagram at the top, at the bottom, and scrolled away.
6. All in the tables above works with the keys alone. Text composed with an input method is written right.
7. While the code is wrong, the last good picture shows, with the reason, and the line where there is one.
8. In a release build on the dev PC, a key in the editor takes less than 16 ms with its frame, also with the longest
   code allowed and in a document of 20,000 lines. For a flowchart with 50 boxes, the picture follows by the second
   frame. Only the frame that shows a very large diagram after a pause can take up to 45 ms.
9. With the slowest diagram known being typed, the window goes on, and other diagrams are still drawn.
10. An open editor that nobody types in uses no processor time. After 1,000 keys, as many drawings and codes are kept as
    after 100.
11. All 17 examples are drawn, in both layouts. Insert diagram gives exactly one diagram at each place where it is not
    greyed.

## Risks

- **Read mode comes first.** Its last steps are being built. If its cache changes, stage 3 changes with it.
- **The page's field in a panel.** The trial had a field in a panel, but not the page's own one, with its mouse layer
  and its rows that are built only near the visible part. Stage 3 starts with that.
- **The place comes from the last frame,** so the panel can lag one frame behind while the page scrolls. If that can be
  seen, the page stands still while the panel is open.
- **A long field.** One field with 1,000 lines has not been tried. If it is slow, the limit goes down to 400 lines.
  [Known issue 29](../known-issues.md), a crash with input methods in long code, can come up in it too.
- **The engine is not Mermaid.** A diagram that looks right here can fail or look different elsewhere. Read mode has the
  same limit. Stage 4 makes it smaller.
- **Longer fences change two lines** that the user did not type in. Without that the rest of the diagram would become
  text, so the edit has to.
