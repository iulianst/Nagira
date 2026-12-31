# Formulas and chemistry in Edit mode

Date: 2026-12-25. Status: **[the first version](#the-first-version) is built**, the rest comes later. Milestone M4 of
[the roadmap](../plans/2026-12-19-development-roadmap.md). It builds on [math](2026-12-24-math.md) in Read mode, which
has to be done first, on [Edit mode](2026-12-22-live-preview-editing.md) and on tables in Edit mode.

## Intent

Someone who writes a document can add a formula and change it on the formatted page, in the drawn formula itself, as in
a word processor. No knowledge of TeX is needed for common formulas. Someone who knows TeX can type its names. The TeX
of the document stays as its writer wrote it.

## Goals

- A formula shows in Edit mode as in Read mode. No `$`, backtick or fence around it ever shows, not even at the caret.
- A click or an arrow key puts the caret into the drawn formula. Fractions, roots, powers and so on are boxes to fill.
- "Insert formula" and "Insert chemistry" are in the toolbar and in the menu, with buttons for common parts.
- For chemistry one types only the reaction, such as `2H2 + O2 -> 2H2O`.
- Every formula can be changed, also one that Nagira cannot draw or does not understand.
- An edit changes only the bytes it has to ([round-trip fidelity](../round-trip-fidelity.md)).
- Input methods and screen readers work, with the limits [named below](#accessibility-and-input-methods).

**Not a goal:** Mermaid diagrams (a spec of their own), calculating, macros of one's own, numbers of equations, colors,
handwriting, speech that reads a formula in words, MathML, turning a formula in the text into one on its own line, and
letters that the app cannot draw in a formula.

**Anti-goals:** a second copy of the formula in a format of our own. Writing the TeX again from such a copy. Tidying
TeX: `x^2` does not become `x^{2}` because someone looked at it. Hiding that a formula cannot be edited in the drawing.

## The first version

A click on a formula in Edit mode opens it, and it is changed in its drawing. This document describes the whole editor.
The first version has these parts of it, and differs where this says so:

- **It has:** the pictures in Edit mode, passing, selecting and deleting a formula whole, the caret in the drawing with
  its keys, letters and signs, `/`, `^` and `_`, deleting, pasting, input methods, undo, the names of the boxes for
  screen readers, and the line with the TeX.
- **To open a formula,** one clicks it, or selects it with Backspace, Delete or Shift with an arrow and presses Enter.
  The arrows go past it, and stop only on a `math` block.
- **A new formula** is typed with its dollars. There is no "Insert formula" and no "Insert chemistry" yet, and no
  buttons for parts.
- **`\` opens the line with the TeX,** with the `\` in it and the caret behind that. There `\alpha` or `\sqrt{x}` is
  typed as TeX. Something behind the caret must not become a part of the name, so a space is put between them. The next
  time the formula is opened, it is edited in the drawing. Within `\text` the `\` is refused with a note.
- **Matrices, cases, aligned lines and chemistry** open the line with the TeX, and so does a formula that has them.
- **Later:** the small field with names, Space for `sin` and `pi`, selecting within the drawing, "Edit as TeX",
  scrolling a wide formula to its caret, the TeX line opened by an arrow, and a step of its own in the history for each
  fraction or power.

## What was tried

With small programs outside the repository, on the dev PC. They used RaTeX 0.1.16, the drawing code of the app and the
pinned Rune commit, without a window. The page itself was not part of it, and no real input method or screen reader.

| Question | Result |
|---|---|
| Does RaTeX say where a node is in the TeX? | Not well enough. Symbols and brace groups have a place. Fractions, roots, scripts, matrices, brackets, fonts and accents have none. In 51 formulas, 54 symbols had a wrong place, all from macros such as `\neq` and from `\ce`: it is the place in the text of the macro |
| Can a small reader of our own cover every byte? | Yes. About 110 dense lines read 49 of the 51 formulas of the corpus. The other two have `\tag` and `\hline` |
| Does the drawing say where each part is? | Yes, with marks. Each part is wrapped in `\htmlStyle{color:…}`, with its number as the color. For all 49 formulas, the shapes and places are the same as without marks |
| Harder formulas | 400 were gathered, mostly the engine's own odd tests. 78 are not drawn at all. Of the other 322, 233 are right (72%), 46 are not read, and 43 differ or fail with marks. Comparing the two drawings found each of these |
| Has each part a place? | In 299 formulas with 3,638 parts, 22 have none or a doubtful one: switches of the size, `\phantom`, `\mathllap`, empty addresses |
| Empty boxes | Fraction, power, root with index, 2 × 2 matrix, sum, integral, brackets, brace and hat: each box has its place when a square is drawn in it. Not within `\text`, which has no `\square` |
| Rune: a picture in a line of a text field | Works. The arrow keys pass it as one piece, and text typed after it goes after it in the source |
| Rune: a paragraph with a box in the line, while the formula is open | The paragraph has the same height as the field (48.7 points), and the formula is at the same place |
| Rune: a field whose text the app draws itself | Works. The caret and the window of the input method are where the app says, composed text arrives, and a screen reader gets name, text and selection. A click finds the wrong place |
| Letters in the drawn reaction that can be matched with the typed ones | 154 of 180. Only 16 of 21 reactions match in full |
| Which signs hold a formula? | 18 formulas in 23 surroundings: `$…$` works in 153 of 414 cases, `` $`…`$ `` in 247 more, and with two backticks in the last 14 |
| What has to wait while one types? | 535 texts in 26 surroundings, typed and taken away letter by letter, 2.2 million keys, and 2.1 million random edits: only what is [listed below](#what-waits). To hold back each edit that breaks the formula was tried too. It lost up to 49 letters when the line closed, and brought deleted text back |

Time for one key, release build. "Drawing" is everything up to the picture. "Marks" is the second layout for the places.

| Formula | Reader | Drawing | Marks | Sum |
|---|---|---|---|---|
| `x^2` | under 0.01 ms | 0.03 ms | 0.01 ms | 0.04 ms |
| Quadratic formula | under 0.01 ms | 0.24 ms | 0.07 ms | 0.3 ms |
| Matrix 3 × 3 | under 0.01 ms | 0.32 ms | 0.15 ms | 0.5 ms |
| Reaction with `\ce` | under 0.01 ms | 0.46 ms | 0.13 ms | 0.6 ms |
| Matrix 10 × 10 | 0.01 ms | 2.3 ms | 1.6 ms | 3.9 ms |
| 40 fractions | 0.02 ms | 2.3 ms | 1.8 ms | 4.1 ms |
| Matrix 30 × 30 (5.4 KB) | 0.11 ms | 24 ms | 15 ms | 39 ms |

So usual formulas follow each key within a frame. Very large ones follow a few frames later.

**Existing editors.** No Rust crate was found that fits. `iced_math`, `latex-rust` and `formel` only draw. `formulaa`
is an editor for the terminal and does not keep the TeX. MathLive and MathQuill are JavaScript and would need a web
view. They are the models for keys and behavior here; no code is taken from them.

## Ways to build it

| Way | For | Against |
|---|---|---|
| **A. The drawing with an own reader of the TeX** | The TeX in the document is the only copy. What is not understood stays as bytes. The engine stays as it is | The reader has to know the commands. Each drawing is laid out twice while a formula is open |
| **B. A line with the TeX, and the drawing above it** | Little work. Takes any TeX | One has to know TeX. This is not what was asked for |
| **C. A model of the formula, written back as TeX** | The usual way of formula editors, and simple to edit | Writes the whole formula again: spaces, comments and braces of the writer are lost. Breaks the fidelity rule |
| **D. An own copy of RaTeX with places in all nodes** | One layout for each key | A copy of about 4 MB of engine to look after. Places in macros and `\ce` would still be wrong |

**Taken: A, with B for what A cannot do.** A alone would leave some formulas that cannot be changed. B is also the
first stage. C is out because of the fidelity rule. D can still come if the engine
gets places by itself. No new dependency is needed.

## What one sees and does

### On the page

- A formula that is not open is a picture in its line, or on its own line, as in Read mode.
- **`$$…$$` with anything else in its paragraph** has a line of its own at the left, and is made smaller if it is wider
  than the page. Read mode centres it there and scrolls it sideways, which one text field cannot do. Alone in its
  paragraph it is as in Read mode. In a heading, a cell, bold text and a link it stays in the line, as there.
- **A paragraph of nothing but formulas** has the caret before, between and behind them, as text has. One of nothing but
  images has no caret today, so the rule for those must not take formulas along.
- Until a formula is drawn, its TeX is there without the signs. One that cannot be drawn keeps it, with the dotted line
  of Read mode.
- `$x$` typed in the text becomes a formula with the second `$`, as `**x**` becomes bold. Money stays money, by the
  rules of [math](2026-12-24-math.md). `$5-$` is a formula until the next key. So a formula that an edit has just made
  out of text can become text again: until the caret has gone elsewhere, what follows beside it does not change its
  signs. Else `$5-$10` and `$HOME/$USER` could not be typed.
- Bold, italic, struck, code and a link do nothing on the `10` of `$5-$10`, as on other text that Markdown has no form
  for: a mark there would make a formula of `$5-$`.
- **A click** in a formula opens it, with the caret at the nearest place.
- **The arrow keys** go into it: Right from the text before it goes to its start, Left from behind to its end. Up and
  Down go to the nearest place, if the formula is on its own line. Within text they go past it. A formula that has only
  the TeX line, or the line of its reaction, opens in that one.
- **Backspace** behind a formula selects it, and the second one deletes it. Delete in front does the same.
- **Enter** with one formula selected, and nothing else, opens its
  [TeX line](#tex-that-cannot-be-edited-in-the-drawing), or the line of its reaction. Other selections it replaces with
  a line break, as today.
- **A selection** that begins in the text takes a formula whole.

### An open formula

It has a light background that reaches a little around the formula and its carets, behind the text. That space is only
drawn, so nothing moves when the formula opens. The caret is in it, as tall as its box. Empty boxes show as small
squares. They show only while the formula is open. The text around flows as the formula grows.

Below it is the **formula bar**, a small panel with buttons for parts. A click in it leaves the keyboard in the formula.
If there is no room below, it is above. It is placed by our own code, since Rune's anchoring knows only the window. It
stays 8 points from the edges, follows a scroll, and does not cover what is edited. Only at a formula with too little
room on both sides it does: then it is at the edge that is farther from the caret.

A formula that scrolls sideways goes along with the caret while it is open.

A click beside the formula and its panel closes it, as Escape does, and the caret goes there. A click on the toolbar
leaves it open. The commands for blocks, text and links are greyed, and so is Insert table.

| Group | Buttons and what they write (the caret goes to the first empty box) |
|---|---|
| Boxes | Fraction `\frac{}{}`, power `^{}`, index `_{}`, root `\sqrt{}`, root with index `\sqrt[]{}` |
| Large signs | Sum `\sum_{}^{}`, product `\prod_{}^{}`, integral `\int_{}^{}`, limit `\lim_{}` |
| Brackets that grow | `\left(\right)`, `\left[\right]`, `\left\{\right\}`, `\left\|\right\|` with single lines |
| Grids | Matrix 2 × 2 `pmatrix`, cases `cases`, lines aligned at a sign `aligned` |
| Signs | Arrows, comparisons, `±`, `×`, `·`, `∞`, sets |
| Letters | Greek letters, hat, bar, vector arrow, upright text `\text{}` |

With something selected, a button puts it into the first box: `a+b`, then Fraction, gives `\frac{a+b}{}`. A new grid has
nothing in its cells: `\begin{pmatrix} & \\ & \end{pmatrix}`. Until its cells can be edited in the drawing (stage 5), a
button for a grid opens the [line with the TeX](#tex-that-cannot-be-edited-in-the-drawing), with the caret in the first
cell.

Within `\text`, where TeX takes no parts, the buttons are greyed, and a name after `\` is refused with a note.

### Keys in an open formula

| Key | Does |
|---|---|
| Letters, digits, `+ - = < > ( )` | Themselves |
| `/` | A fraction. What is before the caret, back to an operator, a comparison or an open bracket, is the numerator. Brackets that are closed count as one sign: `(a+b)`, then `/`, gives `\frac{(a+b)}{}`. The caret is in the denominator. With nothing before, both boxes are empty. With something selected, that is the numerator |
| `^`, `_` | A power or an index on what is before. If it has one, the caret goes into it. With something selected, that goes into the new one |
| `\` | Starts a name, such as `\alpha`, in a small field at the caret, with up to eight suggestions. Space, Enter, Tab or the first character that is not a letter finishes it. Only Enter and Tab take the first suggestion for a name that is not whole. Escape or a click elsewhere drops it. An unknown name stays in the field, with a note. Right after the `\`, a sign such as `,` or `{` gives that command |
| Space | If all the letters in a row before it are the name of a function or a Greek letter, they become it: `sin`, `pi`. Else it leaves the box, to behind the fraction or the power. At the end of the formula it leaves it and is a space in the text. Within `\text` it is a space |
| Left, Right | The place before or after, in the order of the source, into each box and out of it. At the ends, out of the formula |
| Up, Down | The nearest place in the box above or below, such as from the numerator to the denominator. If there is none, the line above or below |
| Tab, Shift+Tab | The next or previous box. After the last one, out of the formula |
| Home, End | The start or end of the box, then of the formula |
| Backspace, Delete | One sign. A fraction or another built part is selected first and deleted with the second press. In an empty box they take the part away and leave what is in its other boxes: `\frac{a}{}` becomes `a` |
| Enter | Closes the formula, with the caret behind it. In a grid: see below |
| Escape | Closes the formula, with the caret behind it |

- **Beside a `math` block** there is no place for text in its row. So when it closes, the caret is on the block, with a
  frame. That is so after Enter, Escape, Tab and Space, which writes nothing then, and after Left and Right at its ends.
  Up, Down and a click beside it take the caret where they go.
- **With the frame** all is as on a diagram, see "On the page" in [its design](2026-12-25-diagram-editing.md). The
  next arrow goes on to the block above or below. Enter opens the formula again, in the drawing if it can be edited
  there, with the caret at its end. Backspace and Delete delete the block. Typed text begins a paragraph below.
  Backspace at the start of the text below, and Delete at the end of the text above, go onto the block first and
  delete nothing. After an undo or a change of mode, a caret in a closed `math` block is on it too.
- **A held Backspace or Delete** stops on a `math` block. Only a new press deletes it, and nothing more goes while that
  one is held.
- **At the ends of a formula** Backspace and Delete do nothing: Backspace with nothing before the caret, and Delete with
  nothing behind it. Only an [empty formula](#an-empty-formula) is closed by Backspace.
- **Typed signs that TeX uses itself** are written so that they show: `%`, `#`, `&`, `$`, `{` and `}` with a `\`, and
  `~` as `\sim`. Within `\text`, where TeX takes no `\sim`, `_` or `^`, they are `\textasciitilde`, `\_` and
  `\textasciicircum`.
- **Typed or pasted signs** such as `α`, `≤`, `×` or `→` stay the characters they are. The engine draws them.
- **Letters the KaTeX fonts lack** (Cyrillic, Chinese, Japanese, `ș`, `ł`, `½`) are taken: the app draws them with a
  font of the system. Those that it cannot draw (Arabic, Hebrew, the scripts of India, Thai, emoji, combining marks) are
  not taken in the drawing, and a note says why. Else the whole formula could no longer be drawn. `²` and its like are
  not taken either, with a note: the engine draws `x²` as a power, but not with marks.

**Example.** "Insert formula", then `x=-b/2a`, Space, Escape:

| Typed | In the document |
|---|---|
| (nothing yet) | nothing: the empty box is only on the page |
| `x=-b` | `$x=-b$` |
| `/` | `$x=-\frac{b}{}$` |
| `2a`, Space, Escape | `$x=-\frac{b}{2a}$` |

### Selecting, copying, pasting

- Shift with the arrows and dragging select signs within a box. Out of the box, the whole built part is selected, then
  its neighbours. So a selection is always whole TeX.
- Ctrl+A selects the formula, and a second time the document.
- Dragged out of the formula, the selection takes it whole and goes on in the text.
- **Copy** within a formula gives its TeX without signs. A formula that was selected from the text has its signs, as any
  Markdown that is copied.
- **Paste** takes the text as TeX. If it is one formula and nothing else, the signs around it are left out (`$`, `$$`,
  `` $` ``, `\(`, `\[`, or the fences of a `math` block). Line breaks become spaces, and comments are left out, since
  one would take all that follows with it. A `%` can also be a sign of an address, so if the reader does not know all of
  the TeX, nothing is pasted, and a note says so. In the TeX line both stay where Enter can
  [write a line break](#tables-quotes-lists-line-endings). If the drawing could not be edited any more, nothing is
  pasted there, and a note says so. A paste comes in whole or not at all: one with a comment that would hide what is
  behind the caret in the TeX line is refused too.

### Undo

- There is the one history of the document. Undo puts back exact bytes, and the caret where it was.
- Typed signs in one box are one step. A button, `/`, a finished name, a paste and a deleted part are steps of their
  own. So Undo right after `sin` and Space gives the three letters again. Opening and closing end a run of typing.
- Undo in an open formula leaves it open, but one that comes to where the formula was emptied closes it.
  Undo never opens one: the caret is then behind the changed formula, or on the `math` block.
- An empty box of which nothing is written is closed by the first Undo, as an empty row is.

### An empty formula

- `$$` is no formula in Markdown. So "Insert formula" writes nothing until something is in the box, as an empty row
  does. Closed before that, the box is gone.
- When nothing is left but what [waits](#what-waits), the signs around go too, in the same edit. The formula is then
  deleted from its text by the rules of Edit mode: marks around nothing go, and no blank line stays in a paragraph. The
  empty box stays on the page while the caret is in it, and typing makes a formula with the same signs there again, and
  with the empty first and last lines that it had. Backspace in the empty box closes it.
- In a new empty row, the first sign writes the row and the formula in one edit.
- Saving writes nothing for an empty box. When the file changes on disk, the box is gone. An open formula stays open if
  the caret is still in a formula, as a diagram does. A change of mode closes it. In Source, the
  caret is at the same place of the TeX, and back in Edit mode it is beside the formula.
- A `math` fence without its end is code in Edit mode, and edited as code. When the language of closed code is
  changed to `math`, it is a formula once the caret leaves the field of the language, and it opens if the caret goes
  into the block.
- A `math` block can be empty. Its fences stay, and it shows as an empty code block, as in Read mode. The caret in it is
  in the TeX line. Backspace in the empty one closes it, as any empty formula. The caret is on the block then, so the
  next Backspace deletes it.

### Insert formula

- **In an empty row** the formula goes on its own line, in the large style: `$$…$$`. **Everywhere else** it goes into
  the text at the caret: `$…$`. That is so in an item, a task, a heading and a cell too, also when they are empty.
- With text of one paragraph selected, this text becomes the formula, if some signs can hold it: `x^2` becomes `$x^2$`.
  As for inline code, it is the characters that show. With an image or a formula in it, or with text of several blocks
  selected, the command is greyed.
- It is greyed in code, HTML, front matter and the address of a link, and in a formula.
- The toolbar gets two buttons. Its limit for the single menu, 650 points today, grows by about 50.

### Grids: matrices, cases, aligned lines

- Tab and the arrows go from cell to cell. Tab in the last cell leaves the grid.
- Enter goes to the cell below, and in the last row adds a row.
- The right-click menu has row above and below, column left and right, delete row, delete column, as in tables. `cases`
  and `aligned` have the same.
- The spaces and line breaks between other cells stay. A new row is written like the row beside it.
- Backspace and Delete in an empty cell do nothing while another cell has something in it: rows and columns are deleted
  with the menu. Once all cells are empty, they delete the whole grid.

### Chemistry

- "Insert chemistry" opens the panel with one line, and the reaction drawn above it at its place in the page. One types
  `2H2 + O2 -> 2H2O`. The document gets `$\ce{2H2 + O2 -> 2H2O}$` in text, and the same in `$$` in an empty row. The
  `\ce{}` does not show.
- The buttons in the bar are: arrow `->`, balance `<=>`, text over the arrow `->[]`, charge `^`, gas ` ^`, solid ` v`,
  state `(aq)`.
- A click on a drawn reaction opens the same line, and so does Enter when it is selected. Enter in the line closes it,
  as Escape does. Within a larger formula, a `\ce{}` is one piece for the caret in the drawing. A click on it opens
  the line, and so does Enter when it is selected. When the line closes, the caret is behind the piece in the drawing.
  Only what is between its braces is in the line. `\pu` works the same.
- **Why a line, and not in the drawing:** the drawing leaves out or changes what is typed. `->` becomes an arrow, and
  `^` a raised sign or an arrow. In the trial, 5 of 21 reactions could not be matched letter by letter. The typed form
  is short and close to what one writes by hand.
- A `}` without its `{` would end the `\ce`, and a `%` hides its last brace. Both are written as typed. While the
  formula cannot be drawn for that, the old picture stays, with a note, and the line keeps its text. Opened again, such
  a formula has the TeX line.

### TeX that cannot be edited in the drawing

A formula is edited in the drawing only if all of this holds. It is checked when it opens and after each edit:

1. Our reader understands it, and each byte belongs to a part.
2. The engine draws it.
3. With marks, the same shapes are at the same places.

Otherwise a click opens the panel with **a line that has its TeX**, without the signs, and the buttons for parts. The
line grows up to eight lines and then scrolls. The formula is drawn at its place in the page with each key. If it cannot
be drawn, the last good drawing stays at half strength, and a note says "This formula cannot be drawn." So every formula
can be changed, and none is changed by opening it.

- Such TeX has, for example, `\def`, `\newcommand`, `\tag`, `\hline`, `\verb`, `\phantom`, or an environment the reader
  does not know.
- A command that the reader knows only as a whole, such as `\color{red}{x}`, is one piece in the drawing. The caret goes
  past it, and it can be deleted.
- "Edit as TeX" in the right-click menu opens the line for any formula. The way back is to open the formula again.
- Dragging, Home, End, Page Up, Page Down and Ctrl+A stay within the line. Backspace at its
  start and Delete at its end do nothing, but Backspace closes an empty one. Tab does nothing, but in a `math` block it
  indents, as in code. The line of a reaction has the same keys.
- **The arrows** leave the line at its ends, to behind or before the formula, as in the drawing. Up on its first line
  and Down on its last one go to the line of the page above or below the formula. So they do in the line of a reaction.
- **Empty first and last lines** of a `$$` formula do not show. The usual form has them: `$$`, a line with the TeX,
  `$$`. They stay in the document as they are, and what is typed at the ends of the line goes between them. Only if the
  text beside one would [begin a block](#the-signs-around-it), a space takes the place of its line break.
- If an edit in the drawing gives a formula that fails the check, the line opens with the caret at the same byte.
- In a build without the feature `math`, each formula has only the line.

## How the source changes

### Within the formula

Each edit is one replacement. It writes in one box only, but for a part that is taken away.

| Before (`¦` is the caret) | Edit | After |
|---|---|---|
| `x^2¦`, in the power | `3` | `x^{23}`: braces only when they are needed |
| `x^{23¦}` | Backspace | `x^{2}`: braces that are there stay |
| `\alpha¦` | `x` | `\alpha x`: a space, else it would be another name |
| `\alpha + b`, `+` and its spaces selected | Backspace | `\alpha b`: one space stays |
| `a  +  b¦` | `c` | `a  +  bc`: the spaces of the writer stay |
| `\frac12¦`, in the denominator | `3` | `\frac1{23}` |
| `\frac{a}{¦}` | Backspace | `a` |
| `\sqrt x¦`, in the root | `y` | `\sqrt {xy}`: the space stays, though it is no longer needed |
| `x^{2¦}` | Backspace twice | `x`, after `x^{}` |
| `x^2¦`, in the power | Backspace | `x^{}` |
| `x^\frac{a+b}{¦}` | Backspace | `x^{a+b}`: what comes out of a box gets braces if it would read otherwise |
| `\alpha\frac{b}{¦}` | Backspace | `\alpha b` |
| `$a + b¦$` | Backspace | `$a +$`: a space at the end would make it text, so it [waits](#what-waits) |

- Comments (`%`), spaces, line breaks and unknown pieces belong to a part of the tree as they are. They go only with a
  selection that has them in it. Text is never typed into a comment.
- An empty box is `{}`, or `[]` for the index of a root. In a cell of a grid and between brackets it is nothing. The
  squares are never in the document.
- What comes out of a box keeps its braces also if it has a switch such as `\displaystyle`, which would else reach on.
- After each edit the new TeX is read again. The edit is made only if all parts beside it are the same bytes as before.

### The signs around it

- An edit within a formula keeps its signs, as long as they still make it a formula.
- **A new formula** in text is `$…$`. On its own line it is `$$…$$` in one line, with an empty line on each side where
  other text is. That form is read by more programs than a `math` block, and no line of it can begin a list.
- **Where `$…$` would not be a formula,** it is written `` $`…`$ ``, GitHub's second form. That is so right beside a
  letter, a digit or another `$`, with a `$` in it, or with a `\ ` at its end. If the TeX starts or ends with a
  backtick, or starts and ends with a space, one more space goes on each side, which is not read.
- **Signs work** if the paragraph, read again, has this formula with the TeX that is written, and all else in it is as
  before: links, formats and the other formulas. Empty lines at the ends of the TeX and spaces at the start of its lines
  do not count, since Markdown leaves the spaces out. One backtick is tried first, then the shortest row of them that
  neither the text around nor the TeX has. In the text around, one after a `\` does not count. In the TeX it does.
- **Text beside a formula** can break it too: `$x$` and then `s` gives `$x$s`, which is plain text with dollars. The
  same edit then changes the signs: `` $`x`$s ``. This holds for any edit that puts something right beside a formula: a
  letter before it, a joined paragraph, or the space deleted between two formulas. Of `$x$ $y$` both change, to
  `` $`x`$$`y`$ ``, since with one of them alone the other is text.
- **`$$…$$` and another `$`** break each other as well. `$$a$$$$b$$` is read as one formula, which cannot be drawn, and
  `$$a$$$b$` and `$$a$$$` are text. So two formulas that meet both get `` $`…`$ ``, whatever signs they had, and so does
  a `$$…$$` that a `$` is typed beside. The large style and the line of its own are lost then, and a `\tag` in it cannot
  be drawn any more.
- An edit of the text changes the signs of a formula in no other case. Undo takes all back in one step.
- **An edit of the TeX in `$$…$$`** can need other signs too, as `f[a](b)` does within round brackets of the text: after
  `f[a](` it reads as a link. It gets `` $`…`$ `` then. So it does with a `$$` in it or a `$` at its start, as when the
  `x` of `\text{$x$}` is deleted. Such TeX cannot be drawn with any signs, but the next key can mend it.
- While a formula is open, its first signs come back as soon as they work again.
- **A new formula out of text** is made only on purpose, of `$` that are typed as text: with the one that completes it,
  or when a deletion takes away what kept it from being one, such as the `10` of `$5-$10`. The signs of a formula never
  make one with a `$` of the text.
- **Where no signs work,** typing and deleting text is done all the same, and the formula is text, as with formats that
  Markdown cannot hold: that is so after a `\` typed right before it. Bold, the other formats and a link are not made.
  An edit of the TeX itself is not made either, and a note says why, or the open formula would turn into text. That is
  so for a `` ` `` in the TeX, as in `` \text{`c'} ``, after a lone one in the text before it.
- **Small limits.** An edit that would have to join a line with only `+` or `*` to the one below it is not made. A
  formula deleted between two pieces of inline code that touch it cannot be typed again there, since the two are one
  then. A formula pasted over all of a bold text is not bold.
- **A link with a formula in its label,** as `[$x$]` or `[text][$x$]` with a definition `[$x$]: address`, keeps the signs
  in that label. Others would make another label of it, and the link would be gone. So an edit beside such a link, or
  elsewhere in its paragraph, never changes them. In `[text][$x$]` the text is edited as any other. In `[$x$]` or
  `[a $x$]` the label is also the text, and then:
  - No other signs are tried for the formula. Where the old ones do not work, as behind a lone `` ` ``, typing and
    deleting are done and the link is text. As with any link, a `!` typed before it makes an image of it, and `(u)`
    behind it gives it another address.
  - Text that is typed or deleted within it makes another label of it, as of the link `[a b]`, and the formula can get
    other signs there. A format for only a part of it is not made.
  - Other text from the form for links leaves the old label behind it: `[new][$x$]`.
  - The TeX is not changed, with the note, since another TeX is another label. Deleted as one character, the formula
    goes, and the link with it if no other definition has what is left.
- **A line of the TeX can begin a block,** which ends a formula in `$…$` or `$$…$$` over several lines: one that starts
  with `+ `, `- `, `* `, `1. `, `>`, `# `, a fence or an HTML block, or that has only `=`, `-` or the dashes of a table.
  Typing a space in `+b` is enough. There are more, such as `***`, `1) `, a `#` alone, and `2. ` in a line of an item
  that has no indent. So no list decides, but the reading: the paragraph has to stay whole, with the same TeX. If it
  does not, the same edit puts a space in place of the line break before the edited line and the prefix of the line, in
  the TeX line too. All line breaks that a paste brings go with it. If that is not enough, so does the one behind the
  edit. The breaks of the empty first and last lines count here. In TeX a space means the same, but not after a comment:
  there the edit is not made, and a note says why.
- **A `math` block** keeps its fences and its info string. It follows the rules for code of today, and two rules of
  the diagrams. A line that would close it makes the fences longer. And closed, it is deleted as a diagram is, since
  the rule for code would leave its fences with nothing in them. Up to 16 KiB it is one piece of the page. Today code
  is cut after 64 lines, and a formula cannot be edited in two fields. Whichever of the two is built first brings
  these rules, and the caret on a block with its frame. Two faults in today's rules for code can break a block in an
  item or change an indent. The design for diagrams names them. They have to be mended before a `math` block can be
  edited too.

### What waits

While one types, the TeX is often one that its signs cannot hold until something follows. So the text of an open formula
can be ahead of the document, in the TeX line and in the drawing. In a `math` block it never is. Else each edit writes
the first of these that [works](#the-signs-around-it), as one replacement:

1. The first signs, which the formula had when it was opened or inserted, with the text without its empty lines.
2. The first signs, with this text without what waits at its ends.
3. The texts of 1 and 2 again, with [line breaks joined](#the-signs-around-it).
4. One backtick, and then the shortest free row of them, with the text of 1, as it is and with line breaks joined.

If none works, the edit is not made, and a note says why. If 1 or 2 leaves nothing but spaces, the formula is empty.

| First signs | What waits at the ends |
|---|---|
| `$…$` | A single `\` at the end, since `\$` is a dollar. Then all spaces, of any kind, and line breaks at both ends |
| `$$…$$` | A single `\` at the end. Then one `$` there, as when `\text{$x$}` is typed. Then a line that is empty now |
| Backticks | Nothing |

- **Empty lines** have nothing but spaces and tabs. They would end the formula, so they always wait. The line that Enter
  opens is written with its first sign, as an empty row is. When all of a line is deleted, its line break goes from the
  document too.
- **A single `\`** has no other one before it that makes it `\\`. A space after it is a command and does not wait.
- **The last edit does not count,** but for which line breaks are joined. So of a pasted `x+y` with a space behind it
  only the space waits, and a deletion is in the document at once. It is refused only where no signs work.
- **Time.** A key needs one or two readings of the paragraph as a rule, and 12 at most. In the trial, 1% of the random
  edits needed more than four. A reading of 16 KiB takes 0.04 to 0.8 ms with usual TeX, and 7 ms in the worst case
  tried.
- **Closing** the formula drops what waits, and so does a change of mode or of the file on disk, and the end of the app.
  In the trial that was never more than a `\` and a `$` with some spaces and empty lines.
- **Saving** writes the document without it, and it stays on the page. It does not count as a change that is not saved.
- **Undo** takes back what waits, and only the next one the typing before it. A blank at an end is not seen in the drawing,
  so there it is no step of its own. After Undo and Redo the open formula has the TeX of the document, and nothing waits.

### Tables, quotes, lists, line endings

- **In a table cell** a `|` is written `\|`, and `\|` in the cell is read as `|`. So a double line is `\\|` there. This
  goes through the rules that cells have today. A line break is never written in a cell.
- **In a quote or an item** the TeX does not have the `>` or the indent of its lines, and an edit leaves them where they
  are. A deletion over a line break takes the prefix of the joined line with it.
- **Line breaks** in the TeX stay. The drawing never writes a new one. Enter in the TeX line writes one only in `$$` and
  `math`, with the line ending of the document and the prefix of its block. The first signs decide. In `$…$` and
  `` $`…`$ `` it closes the panel, and so it does in a heading and a cell, which have one line. Pasted line breaks
  become spaces in all these, and comments are left out then.
- **A command that makes one line of a paragraph,** as Heading 3 does, does nothing if a formula in it has a comment
  before a line break. The comment would hide the rest of the formula. It is the rule of today for text that would no
  longer show.

## Design

- **The reader** (`nagira-markdown`, `tex.rs`): TeX to a tree of parts. A part has its byte range, its kind (sign,
  built, space or comment, switch, unknown) and its boxes with their ranges. It has a table of the commands with their
  number of boxes. It knows nothing of the UI or the engine, and gives nothing for TeX it does not understand.
- **The edits** (`nagira-markdown`, `tex/edit.rs`): from tree, place and action to a replacement and a new place.
- **The formula in its document** (`nagira-markdown`, `edit/formula.rs`): the TeX as pieces of the source, without
  prefixes and with `|` for `\|`, as `CellSpot` does for a cell. It finds what waits, writes the
  replacement back and chooses the signs. The rules for dollars are the ones of `math.rs`, not a second set.
- **`inlines()`** gets a kind for formulas, and the fields of `nagira-render` a unit for them. So the caret passes them,
  and bold goes around them whole. This changes how existing text is edited, so it comes with the pictures, in stage 1.
- **The history** (`nagira-core`) gets steps for a formula, a reaction and their parts, with names in the catalogs.
- **The places** (`nagira-ui`, `math/engine/marks.rs`): lays out the TeX with marks on the thread that draws, compares
  it with the drawing without marks, and gives a rectangle for each part and box. The picture never comes from the
  marked one. Commands that take marks badly get none inside: `\mathbf`, `\operatorname`, the base of `\overset`. Their
  letters are matched in order.
  - Some common ones need care, or `a_1 + \dots + a_n` and `\sum\limits_{i}^{n}` open as TeX. `\dots`, `\cdots`,
    `\dotso` and `\dotsc` look at the sign after them, which is a mark now. So the copy has what the engine makes of
    them before that sign: `\cdots`, `\ldots` or `\!\cdots`, and a `\,` where it adds one, as before the second comma
    of `x_1, \cdots, x_n`. `\limits` and `\nolimits` belong into the mark of their sign. `\colon` gets no mark.
  - **Colors in the formula** win over a mark around them, and one such as `#000002` looks like the mark of part 2. So
    in the parsed copy each `\color`, `\textcolor`, `\colorbox` and `\fcolorbox` gets the color of the mark around it,
    for its box and its frame too. The comparison leaves colors out. TeX with a `\htmlStyle` of its own opens as TeX.
  - **Empty boxes:** an open formula is drawn from a copy with `\square` in them, and the marked copy has them too, so
    that the two can be compared. In `\text` there is only the caret.
  - Both go through the engine wrapper of Read mode with its limits. The 16 KiB are for the TeX of the document: a copy
    with marks is about eight times as long.
- **The open formula** (`nagira-ui`, `page/formula.rs`): a new place of the caret beside block and cell. The page has a
  real Rune text field for it with the TeX, clear, over the picture. `text_geometry` tells Rune where each character is.
  So the caret, input methods, clipboard, soft keyboards and screen readers are Rune's.
  - While it is open, its paragraph is drawn as text with a box in the line, and not as a field.
  - A place is a byte **and** a box. In `x^2`, byte 3 is the end of the power and also behind it.
  - The places have to cover all of the field's text in the same frame, with what is being composed. If text is longer
    than they say, Rune shows no caret, and the input method gets no place.
  - Text that has no place yet, typed or being composed, gets that of the caret. The page knows both at the key, so it
    does not wait for the worker.
  - A formula that has just been opened has no places at all, for some milliseconds. The field has the focus at once.
    All of its text is at its end, or at its start if the caret came from there. When the places come, a click puts the
    caret where it was made, unless something was typed since. If they do not come, or the check fails, the TeX line
    opens.
  - Rune finds a click by its line only, so the page finds it by the rectangles. It draws a selection where its own
    layout has the text, so that is clear too, and the page draws the selection from the rectangles.
  - In the TeX line, the same field is drawn as normal text. So there is one text, one caret and one history.
- **Following the keys:** text and tree change at once, on the UI thread. The picture and the places come from the
  worker and are swapped together. Until then the old ones stay, with the places moved by the edit. Only the last text
  waits.
- **Texts typed on the way are not kept.** For the open formula there are the last good drawing and the new one. The
  cache of Read mode remembers each TeX that cannot be drawn, which would grow with each key. An open formula leaves
  only one slow thread behind. Until that ends, it shows the last good drawing, and the others are still drawn.
- **The panel** shares with the bar of diagrams how it is placed and kept on the page, and how it takes and gives back
  the focus. Whichever is built first brings that. What differs: the panel can hold the page's own field, and it is
  below what is edited.

## Limits and memory

- All limits of [math](2026-12-24-math.md) hold: 16 KiB, 1 second, 5,000 items, 20,000 pieces. The marks count too, so
  the drawing of a very large formula may pass and its marks may not. Then it opens as TeX.
- A paragraph over 16 KiB shows as source in Edit mode today, and its formulas with it. If an edit makes it so, an open
  formula closes, and the caret stays at its place, as for a diagram. So does a `math` block that gets longer.
- At most 200 formulas of one paragraph, heading or cell are drawn, as in Read mode, and the open one besides. The rest
  show their TeX, and open like any other. In a trial without a window, a key in a field with 200 pictures took 0.6 ms
  with its frame, and 3 ms with 1,000. Read mode found much longer times for its texts, so stage 1 measures it on the
  page.
- One formula is open at a time. Its tree and places go when it closes. For 5,000 items this is estimated under 1 MB.
- No timer runs while a formula is open and nothing is typed, but for the blinking caret that Rune has in every field.
- A document without formulas pays nothing: no thread, no font and no reader, as in Read mode.
- The engine takes 32 levels. Marks take a level each, so with them it is 15. The reader stops at 32, so it cannot run
  out of stack, and what is deeper than 15 opens as TeX.

## Phones

Edit mode is on the desktop only until M5, so formulas on phones are read-only until then. The design does not stand in
the way: the open formula is a real text field, so the soft keyboard comes by itself, and all parts are in the bar. To
be done then: larger touch targets for boxes, and handles for a selection.

## Accessibility and input methods

- **Screen readers** get a text field named "Formula" with its TeX, the caret and the selection. When the caret goes
  into a box, its name is announced: numerator, denominator, power, index, root, row 2 column 1. The buttons have names.
  All can be done with the keyboard: F6 puts the focus into the bar, and Escape goes back.
- A `math` block with the frame is read as "Formula", with its TeX as the description, and that Enter edits it.
- **Limit:** the TeX is read, not the formula in words.
- **Input methods** compose at the caret, and their window opens there. The composed text is drawn as text over the
  formula, and written when it is done.
- **Limit:** composed text with letters that the app cannot draw is not taken in the drawing, with a note, and is not
  lost without a word. In the TeX line it is taken, and then the formula cannot be drawn.
- Dead keys work: `é` is in the fonts.
- All texts are in the catalogs of all languages. The accent color and the squares keep their contrast in both themes.

## Stages

Stages 1 to 3 are merged together, since nobody should have to write TeX in between. After that each one can be merged
by itself. The TeX line stays for the formulas that cannot be edited in the drawing. Sizes are estimates in lines with
tests; the stages of tables had 1,000 to 1,800.

1. **Formulas in Edit mode, changed as TeX** (about 2,500, and 500 more if it brings the panel). They are drawn in the
   page and passed, selected and deleted whole. A click, or Enter on a selected one, opens the TeX line, and the signs
   around are chosen by the rules above, in cells too. Until stage 3 the arrows go past a formula, and Shift with an
   arrow or Backspace selects it. On a `math` block they stop, with the frame. Today Edit mode shows formulas as text
   with dollars, which can be changed there. So the pictures cannot be merged without the line. It also corrects what
   the specs for math and Edit mode say of formulas.
2. **Insert** (about 1,200). "Insert formula" with the buttons for parts, "Insert chemistry" with its line and buttons.
   The line is for a formula that is one `\ce{}` or `\pu{}`. Finding its last brace needs no reader. Until stage 3, one
   within a larger formula is in the TeX line, and so is each reaction in stage 1.
3. **The caret in the drawing** (about 3,500). Reader, marks, places, typing, deleting, `/`, `^`, `_`, roots, brackets,
   Undo, input methods, names of boxes. Matrices and unknown parts are one piece. The largest stage, and the one with
   the risks. Until stage 4, the drawing does not
   take `\`, Shift with the arrows, drags or a paste. Names come from the buttons or the TeX line, which has all these.
4. **Selecting and names** (about 1,800). Selection, copy and paste, the field for `\` names, Space for `sin` and `pi`,
   buttons around a selection.
5. **Grids** (about 1,200). Cells, rows and columns of matrices, cases and aligned lines.

## Acceptance criteria

- **Fidelity.** For the corpus, the gathered formulas and random ones: opening and closing changes no byte. After random
  edits, all bytes outside the box are the same, but for the signs, spaces and line breaks that the rules above name,
  and Undo gives the exact text back. This is run in paragraphs, headings, quotes, items, cells, `$$` and `math` blocks,
  with LF and CRLF, and with TeX that has `$`, backticks, `|`, comments and lines that could begin a block.
- The other blocks and formulas of the document stay what they were after each of these edits.
- After each edit the place still has one formula with the text of the field, but for what [waits](#what-waits), or none
  if it is empty. The edits have `` ` ``, `$`, `\`, brackets, spaces and line breaks, typed, pasted and deleted.
- Typing each formula of the corpus letter by letter, and taking it away again, changes the signs around it only while
  there is a `\ ` at its end, or a `\ ` and one more `\`. Within brackets of the text a `[` can do it too, and a
  `` ` `` if there are backticks around the TeX or in the text.
- Deleting what is between two formulas, for all pairs of signs, leaves both as formulas with the same TeX, unless a
  lone backtick in the text and one in the TeX leave no signs for them.
- In the TeX line of `$$…$$`, Enter at each place and then a letter, and deleting all of each line, leave one formula,
  with and without empty first and last lines. These lines have their bytes after it, but where a space had to take the
  place of a line break.
- No sign around a formula and no fence shows on the page in Edit mode, at any place of the caret, also before the first
  picture is there. The line for chemistry shows no `\ce`. A `$` that is money shows, also when `$5-$10` and
  `$HOME/$USER` are typed key by key.
- At least 47 of the 49 readable formulas of the corpus can be edited in the drawing, with `a_1 + \dots + a_n`,
  `x_1, \cdots, x_n`, `f \colon A \to B`, `\sum\limits_{i}^{n} i` and `\textcolor{#000002}{a} + b` besides, and all
  others in the TeX line.
- While a formula that takes over a second is typed, the window goes on and other formulas are still drawn. After 1,000
  keys that give TeX that cannot be drawn, memory is where it was after 100.
- From each place in a formula, Right reaches its end, and Left its start. Each box can be reached by Tab.
- A click in the middle of each sign puts the caret beside this sign, and a click in an empty box puts it there.
- The example with `x=-b/2a` and the tables above are tests, key by key.
- A key in the quadratic formula is on screen within 16 ms at p95, and for a 10 × 10 matrix too. The UI thread takes at
  most 1 ms of it for a formula of 16 KiB, and 2 ms if that has more than 1,000 lines. `/`, `^`, `_` and a template may
  take 4 ms there.
- A `math` block that is deleted with the frame on it goes whole, in quotes, in items and at the end of the document
  too, and Undo gives the first bytes. The keys at the ends of a formula, a TeX line and a reaction do what is said
  above.
- With the keys alone, each formula can be reached, selected, opened in the TeX line, changed and left, from stage 1 on.
- With no formula open, the times and the memory of [performance](../performance.md) stay within their spread.
- By hand: Japanese input on Windows, Narrator, both themes, zoom at 50% and 300%.

## Risks

- **Marks change a drawing.** An update of the engine can do that. The comparison sends such formulas to the TeX line,
  so nothing breaks, but fewer can be edited in the drawing. The count in the acceptance test shows it.
- **Rune's field with the app's own drawing** was tried in a real window on Windows, in a program of its own. Japanese
  was composed and written in the power of a root, at the caret. Narrator finds the field and reads its TeX, and with Left
  and Right the character at the caret.
- **A `$$…$$` in a text field.** A field can give the picture a line of its own among text, tried with one paragraph. It
  can centre all of its text, tried with a formula alone in it: the caret is right on both sides. Not tried are a
  formula over several lines of the document, and one alone that is wider than the page and scrolls sideways. Stage 1
  starts with these.
- **Where two boxes meet.** In the trial, the caret after the last letter of the numerator was drawn in the denominator,
  as the byte was the edge of both lines. The lines have to be cut within the braces. Formulas without braces need the
  box as well as the byte.
- **The paragraph changes from field to text** when a formula opens. One paragraph was tried, and nothing moved. Links,
  images, justified lines and right-to-left text have to be tried.
- **`` $`…`$ `` is not known everywhere.** GitHub and Nagira read it. Other programs may show the dollars and the code.
- **Commands the reader has wrong.** A wrong number of boxes would split a formula wrongly. The marks find it, since the
  drawing then differs or fails. The table of commands is checked against the engine in a test.
- **Size.** This is the largest part of M4, and its first three stages are merged only together.
