# Code highlighting

Date: 2026-12-25. Status: **built** (2026-12-25). It was not run on a phone. Part of milestone M4
of [the roadmap](../plans/2026-12-19-development-roadmap.md).

## Intent

Show the code blocks of a document with colors for keywords, strings, comments and so on, in Read and Edit mode. Until
now all code has the color of the text.

Only colors change. The bytes of the document, the letters, their width, the line breaks, the selection, the caret and
what a copy has stay as they are.

## What it looks like

- A block whose language is known gets six colors, on the same card as today. No letter becomes bold or italic, since
  that changes its shape and can change its width.
- The colors are there when the block first shows, and nothing moves. Only a page with a lot of code that is slow to
  read shows some of it plain at first ([Limits](#limits)).
- In Edit mode the colors follow each key in the same frame, also below the caret when a comment or a string is opened.
  They follow the language too, while it is typed in [the tag](2026-12-26-code-block-header.md) of the block.
- A block without a known language looks as today, and nothing says that a language is not known.
- The colors have no setting and no text for the user.

## Which language

The language is the name in the tag of the block, in any case. It is the first word of the info string, without `{` and
`.` at its start, and ends before the first character that is not a letter, a digit or one of `+ # - _ .`. The whole
rule, and four odd cases that have no colors since the tag is there, are in
[its spec](2026-12-26-code-block-header.md#what-the-tag-says):

| Info string | Language |
|---|---|
| `rust`, `Rust`, `rust,ignore`, `rust title="a"` | Rust |
| `js {1,3}`, `js{1,3}`, `js:app.js` | JavaScript |
| `{.python}`, `{python}`, `{r, echo=FALSE}` | Python, Python, R |
| `c++`, `c#`, `f#` | C++, C#, F# |
| `{#name .python}`, `foo`, `text`, `plain`, no info string, indented code | None, so no colors |

**Names:** the engine has 437 names for 186 languages. Of 143 names that are common on GitHub it knows 121. Nagira adds
the others where the language is there:

| Names | Read as |
|---|---|
| `node` / `python3`, `py3` / `posh` / `obj-c` | JavaScript / Python / PowerShell / Objective-C |
| `ndjson` / `geojson`, `webmanifest` / `xhtml` / `udiff` | JSON lines / JSON / HTML / diff |
| `cfg`, `conf` / `shell-script` / `nasm` / `jenkinsfile` / `arduino` | INI / shell / assembler / Groovy / C++ |
| `mysql`, `postgresql`, `postgres`, `plpgsql`, `sqlite` | SQL |
| `math`, `katex` | LaTeX |

**Known to the engine, but left without colors:**

- `console` and `shellsession`. The engine reads what a command printed as if it were a command. In a trial the
  apostrophe of `it's gone` turned the rest of the block into a string.
- `csv`, `tsv` and `log`. The engine gives each column of a table a color of its own, and marks `ERROR` in a log like a
  removed line of a diff. Neither is code.
- AsciiDoc, reStructuredText, Imba and Marko. The engine has them switched off, because they do not end on some input.

**No guessing.** The engine has a mode for names that it does not know, which Rune's own Markdown view uses. It does not
find out the language, but colors what looks like code in most of them. In a trial it took `for` and `if` in an English
sentence for keywords, and `It's` for a type. Blocks without a language are often output, a tree of folders or plain
text. Wrong colors are worse than none, and GitHub shows such blocks plain too.

**Front matter and raw HTML** already show as code. They count as YAML (`---`), TOML (`+++`) and HTML.

**Diagrams and formulas:** a `mermaid` block is a diagram and a `math` block a formula. While their code shows, as in
Edit mode, or because they cannot be drawn, it has colors like other code. Their drawings are not touched.

## Colors

| Color | For | Light | Dark |
|---|---|---|---|
| Comment | Comments | `#5b5e63` (6.5) | `#9b9ea5` (6.3) |
| Keyword | Keywords, `self` and `this`, tags, preprocessor, CSS pseudo-classes, headings in Markdown | `#611597` (10.2) | `#b88ee8` (6.5) |
| String | Strings, regular expressions, symbols, literal text, link targets, added lines of a diff | `#206b38` (6.5) | `#86d797` (9.8) |
| Constant | Numbers, booleans, constants, escapes, labels, removed lines of a diff | `#753515` (9.2) | `#e89960` (7.3) |
| Function | Functions, properties, keys, attributes, CSS classes and ids, link texts | `#145db8` (6.4) | `#8bbff6` (8.7) |
| Type | Types, constructors, enums and their variants, components | `#016569` (6.8) | `#8adbdb` (10.6) |

The tokens of the engine, where a name stands for all that start with it and a dot, unless they are listed themselves:

| Color | Tokens |
|---|---|
| Comment | `comment` |
| Keyword | `keyword`, `variable.special`, `tag`, `preproc`, `selector`, `title` |
| String | `string`, `text.literal`, `link_uri`, `diff.plus` |
| Constant | `number`, `boolean`, `constant`, `string.escape`, `label`, `diff.minus` |
| Function | `function`, `property`, `attribute`, `selector.class`, `selector.id`, `link_text` |
| Type | `type`, `constructor`, `enum`, `variant`, `tag.component.jsx` |
| None | `none`, `variable`, `operator`, `punctuation`, `namespace`, `embedded`, `emphasis`, `text.jsx`, `markup.strikethrough`, `hint`, `predictive`, `primary`, `background`, `foreground` |

- The number is the contrast on the card, which is white in the light theme and `#1c1d20` in the dark one. The text has
  17.1 and 9.0. All have at least 4.5. The selection takes from them as it does from the text. As Windows
  blends it, 4.5 is left.
- **None** is the color of the text. Code without a token has it too, and so has any token that a later engine adds.
- Red and green are never the only difference: the green of strings and the brown of constants also differ in lightness.
  In a diff, the `+` and `-` say the same as the color. For someone who does not see a color, the code is as it is
  today.
- Rune's kit has a palette of 17 kinds. It is not used: that many colors are not calm, and it is made for the kit's own
  theme, which Nagira does not have. Its table of which token is of which kind was the model for the one here.

## Selecting, copying and editing

- **Copying is as today,** without colors, also for a word processor. The formatted copy already has code as plain
  `<pre><code>`, and in a trial it was the same with colors and without. Colors of a dark theme would be hard to read on
  a white page.
- The mark of the selection is drawn under the letters, as today.
- **Input methods:** what is being composed is not in the document yet. The colors around it stay and move with it, and
  the text gets its own when it is written.
- **Undo** and all other edits go through the document as before. Colors are worked out from its text and stored
  nowhere else, so they are no step in the history and are never saved.

## Limits

| What | Limit |
|---|---|
| Code of a block that gets colors | The lines that fit whole in the first 16 KB, about 400. The rest has the color of the text. If the first line is longer, the block has none |
| Work of the engine for a block | The engine's own limit, which grows with the size. When it is reached, the block has no colors |
| Time in a frame | Once reading code has taken 4 ms in a frame, no further block is read in it |
| Colors kept | Those of the rows that are built, with the code they belong to |

- **The first 16 KB,** and not all or nothing: otherwise one letter typed at the limit would take the colors of the
  whole block away. The limit is on bytes, since the time depends on them.
- **The time in a frame** is for pages with many slow blocks. Those that are left show plain, and the app asks for
  another frame with its waker, until all rows that are built have their colors. The time starts again in `poll`, which
  Rune runs in each frame before it builds rows. If blocks were left, `poll` says that the state has changed, so all
  rows are built again. The first block is read whatever it takes, so this ends, also on a slow phone, and then the
  window is still again.
- **The block with the caret,** the line of its fence included, is read before any row is built. So its colors come with
  the key, also while others are left. A frame spends at most the 4 ms and one block, and one with a key twice that,
  since it builds the rows for the blocks that were left and then for the key.
- **Colors stay as long as a built row has them.** What is kept for a block, also for one without colors, is an `Arc`,
  and each row or field of the block holds it too (`El::data`). In `poll` those go that nothing else holds and nobody
  has asked for since the `poll` before. So the bound is what is built, with the rows that are still fading out. The
  second condition is for blocks that are asked for but not shown: in Read mode those with the ends of a selection, at
  each update, and in Edit mode the one with the caret. Otherwise they would be read again in each frame, before the
  rows in view, without end.
- **Only the rows that the page builds** get colors: those in view and up to two screens before and after. Rune also
  builds all rows of a selection at each event, so Read mode turns that off (`virtual_selection_skip_eager`). A copy
  still builds them all, within the same time, and has no colors anyway.

**In Edit mode** a long block is cut into fields of at most 64 lines or 16 KB. What a line means depends on the lines
above it, so the block is read once, from its start, and each field takes its part. The language is that of the first
field. The engine gets the same text as in Read mode, without the quote marks and indents around the block and with
`\n` for each line break. A field has these marks as hidden text, so the ranges are moved to their places in it. No
range goes over a line break, so none has to be cut. The block is looked through for 128 KB of the document at most,
marks and indents included, and once in a frame for all of its fields that are built one after the other. Only code with
far more marks than letters gets fewer colors by the 128 KB.

## Measured

With small programs outside the repository, on the dev PC, without a window. They are debug builds in which the
libraries, the engine and Rune among them, were optimized. The page was the one of the app, with colors added. Other
builds ran at the same time, so small differences mean little.

**The engine** does what it says:

| What | Result |
|---|---|
| 1,000 lines of Rust, JavaScript, TOML or Markdown (33 to 142 KB) | 0.1 to 0.3 ms, and 0.3 to 0.6 ms the first time |
| 5,000 lines of Rust (207 KB, 38,000 tokens) | 1.1 ms, and 1.6 ms the first time |
| 20 lines, with a new engine each time | 0.006 ms |
| Its memory while it works on 32 KB | 0.5 to 1 MB |

**On the page:**

| What | Without colors | With colors |
|---|---|---|
| First frame, block of 1,000 lines | 21 ms | 22 to 23 ms |
| First frame, block of 5,000 lines, all colored | 57 to 73 ms | 61 to 64 ms |
| Drawn idle frame, block of 1,000 / 5,000 lines | 0.09 / 0.09 ms | 0.13 / 0.27 ms |
| Steady scroll at p95, `stress-20k.md` with its 620 blocks of Rust | 1.3 to 1.4 ms | 1.2 to 1.4 ms |
| A letter in Edit mode, block of 1,000 lines, p50 | 1.3 ms | 1.8 to 2.3 ms |
| A letter in Edit mode, block of 5,000 lines, all colored, p50 | 1.9 to 2.4 ms | 5.1 to 5.8 ms |

So the layout of a long block costs much more than its colors. In this trial nothing was kept between frames, and a
block was read once for each of its fields in view. With 16 KB at most and the colors kept, a key costs one reading of
about 0.15 ms.

**Hostile input,** over all 186 languages and the guessing mode: 6.5 million random texts of at most 200 KB, 440,000
of 8 to 64 KB with one piece repeated, and 680,000 of 32 KB and 890,000 of 16 KB made of a few pieces.

- All ranges were in order, apart, within the text and on character boundaries, also with null characters, emoji and
  broken nesting. Nothing hung.
- The engine counts its steps and stops itself with a panic, which it catches. This happened in eight languages, among
  them MDX, Markdown and Svelte. The block then has no colors. It writes a line to the error output, without any of the
  text. So no build profile may set `panic = "abort"`. None does today.
- Deep nesting did not overflow a stack of 256 KB.
- In a few languages the time grows with the square of the size. The slowest found, by size: 7 ms for 8 KB, 15 ms for
  16 KB, 49 ms for 32 KB and 191 ms for 64 KB. Of the texts of 32 KB, 9 took more than 16 ms, and of those of 16 KB
  none. A later search in a release build found slower ones ([below](#in-a-release-build)).
- Slow blocks add up. With 40 of 16 KB in a document, all different, the first frame took 105 to 120 ms and a jump to
  the end 130 to 155 ms, against 21 to 30 ms without colors. With the limit of 4 ms and the colors kept, they took 31 to
  42 ms. After 12 more frames of at most 20 ms the 13 blocks that were built had their colors, and then no row was built
  any more. A key in such a block took 17 to 20 ms, and 26 to 42 ms while others were left.
- A lower limit on size cannot take the place of the one on time. With blocks of 8 KB and no limit on time, the first
  frame took 35 to 51 ms and a jump 43 to 62 ms, against 11 to 24 ms without colors.
- **Memory of the colors kept,** in 800 frames of the wheel over 300 to 600 different blocks: at most 0.7 MB with usual
  code, and 7 MB with a token for each byte. At rest it was 0.2 MB at most, and 3.3 MB, or 5.2 MB after a jump, which
  builds more rows.
- 32 KB with a token for each byte, `a=1;` repeated, take 1 ms, and the frames of a scroll over them stay under 4 ms.

That is why a block has a limit of 16 KB and a frame one of 4 ms.

### In a release build

**To hold** on the dev PC, for reading 16 KB of code: 0.5 ms for usual code, and 25 ms for the worst found. Both hold:

- **Usual code** takes 0.1 ms. The style sheets found on the dev PC, 29 files of CSS, took 0.22 ms at most.
- **The worst found** takes 21 ms. It is SCSS, Sass, LESS or CSS made of a few signs repeated, such as `{#\#`. The
  worst found in any other language takes 11 ms.

**Why 25 ms:** the budget was 16 ms at first, with a limit of 8 KB if that did not hold. But the engine stops itself
after a number of steps that is about the same for 8 KB as for 16 KB. The worst code reaches it with both, after about
21 ms, and then has no colors. So 8 KB would take colors from usual code and still miss the 16 ms.

**What it means:** a key in a block made to be slow comes a frame or two late. In a document with 40 such blocks of
LESS, a letter takes 45 to 46 ms at p95. A scroll takes 25 to 26 ms at p95 there, over its budget of 8 ms. This is
accepted, since such text has to be made on purpose. A phone was not measured. The one in
[performance](../performance.md) takes about seven times as long as the dev PC, so about 0.7 ms for usual code and
0.15 s for the worst.

## A document without code

Nothing of the engine runs, no memory is taken for colors, and no thread starts. The engine is made for one block and
dropped after it, which costs almost nothing, so it holds no memory between blocks either. When another document is
shown, the colors of the one before go when its rows have faded out, after about 0.3 s. Those of the last rows can stay
until the next frame, whatever it is for. A still window does nothing, as there is no timer and nothing to wait for.

For a version of `stress-20k.md` whose fences have no language, the load, the first frame, the scroll and the peak
memory stay within the spread of three runs before the change.

## Approaches

- **When the row is built, on the UI thread, with a limit** (chosen). The colors are there in the first frame and after
  each key, with the least code. Reading usual code takes a small part of the time that its layout takes, which is on
  the UI thread as well.
- **On a thread, like diagrams and formulas.** They take up to seconds, and code less than a millisecond. Each block
  would first show plain and then change. In Edit mode the old colors would have to be moved along with each key until
  the new ones are there. It would allow colors beyond 16 KB, for blocks that are rare in Markdown. It can be added
  later for these alone.
- **The engine's `HighlightSession`,** which reads only what an edit changed. It keeps 0.5 MB or more for each block,
  and saves less than 0.2 ms for a key. It does not help with hostile input: in small steps, 16 KB took up to 28 ms, and
  at once up to 13 ms.
- **The highlighter of Rune's kit** (`rune-kit-core`, feature `syntax`). It is the same engine with a cache around it.
  Nagira has the kit only on Linux and in tests, and it would add 0.7 MB on Windows for its menus alone. It also
  guesses, and colors up to 128 KB on the UI thread.
- **`tree-sitter`,** which [the stack](../stack-decision.md) named as the alternative. It needs a C library and a
  grammar for each language. There is no reason for it, since the engine holds what it says.

## How it is built

- **`nagira-render`** gets `rune-highlights` as a dependency. It needs no UI framework. This crate finds the language
  and turns tokens into the six kinds, each a byte range of the shown text, and knows nothing of colors. A row, and the
  field of a piece, say which language they have.
- **`nagira-ui`** keeps the kinds and gives them to Rune as color-only ranges (`color_spans_shared`), for `text` and
  for `text_input`. Such ranges cannot change the layout. The kinds are kept by the language and the part of the code
  that gets colors, compared in full, as a hash alone could give a block the colors of another. A block on which the
  engine gave up is kept as one without colors, or it would be read again each time its row is built. The color of a
  kind is looked up when the row is built, so a change of theme reads nothing again. The view adds to what is kept
  through a `RefCell`, as it does with images.
- The rows of diagrams and formulas come from the same code block with its info string, so the branches fit together:
  their check for `mermaid` and `math` comes first, and what is left is code. Where a diagram shows its code, it has to
  pass on the language.
- [The stack](../stack-decision.md) names only `rune-highlights` then. [The architecture](../architecture.md) and
  [the roadmap](../plans/2026-12-19-development-roadmap.md) say that code gets its colors on the UI thread, with a
  limit, and the architecture that `nagira-ui` keeps them.

## Platforms and size

- The same on Windows, Linux, macOS and Android, and on iOS when that app exists. A phone has Read mode only. The engine
  is plain Rust without `unsafe`, and Nagira forbids `unsafe` in both crates that use it.
- `rune-highlights` is part of Rune, at the commit that Nagira already uses (MIT and Apache-2.0, both allowed). Behind
  it are only two small crates of Rune. It is always part of the app, with no cargo feature.
- **Size:** its generated code is 7.5 MB of source with 197,000 lines, made from a WebAssembly module of 0.4 MB. The
  release binary for Windows got 1.03 MB larger with the colors, and has 52.8 MB. The limit was 2 MB.

## Tests

- **Language:** every row of the tables above. All names that Nagira adds lead to a language that the engine has.
- **Kinds:** a short piece of the common languages gives the expected kinds. Every token that the engine has is in the
  table, so an upgrade of Rune cannot add one unseen.
- **Ranges** (property test over all languages, with random text): in order, apart, on character boundaries, within the
  limit.
- **Nothing else changes:** with and without colors, the elements have the same places, sizes and text, also with
  Arabic, emoji, combining marks, tabs and long lines, and a copy has the same text and formats.
- **Edit mode:** after a key, an undo and a change of language, the frame that follows has the colors of the new text. A
  block cut into fields has the same colors as in Read mode, also in a quote, in an item and with CRLF. While text is
  composed, the colors around it stay. The round-trip and edit tests of today pass unchanged.
- **Limits:** a block over 16 KB, one with a long first line, the slowest inputs found, and one on which the engine
  gives up, which is read only once while its row is built. After the wheel scrolled through many blocks, only the
  colors of the rows that are built are kept.
- **Time in a frame:** with a time of zero set by the test, each frame colors one more block, then all have their colors
  and no further frame is asked for. The same after the wheel and a jump to the end, when the mode or the file changes
  or the file is closed while blocks are left, in Read mode with both ends of a selection out of view, and in Edit mode
  with the block of the caret out of view. A key or an undo while blocks are left has its colors in its frame. With all
  selected, a frame reads no block far from view but the ends. A change of theme reads none. All other tests have no
  limit on time, so none depends on the clock.
- The tests of this time and the measures have to run `poll`, which the headless ones of today do not. Without it the
  time never starts again, and after 4 ms in all every block stays plain.
- The engine is optimized in debug builds too (`[profile.dev.package.rune-highlights]`). Otherwise the slowest inputs
  take over 5 seconds each.
- **Contrast:** at least 4.5 for each color on the card, in both themes, worked out in the test.
- **Without code:** with a document without a known language nothing is kept, and nothing once the rows of a document
  with code have faded out, after it gave way to one without or was closed.
- **Measures:** `stress-20k.md` in both modes, blocks of 1,000 and 5,000 lines, and the slowest inputs, before and
  after, in [performance](../performance.md).

## Not now

- **Colors in Source Edit.** It is one field for the whole document and takes seconds to show a large one
  ([known issue 1](../known-issues.md)). Reading the Markdown is cheap: 5,000 lines take 0.5 ms. But every key would
  read the whole document and hand over the colors of all of it. It is best done when Source Edit gets the fields of
  Edit mode, and then needs the code blocks in it colored by their own language too.
- Colors beyond 16 KB, for sessions in a shell (`console`), and for inline code.
- Line numbers, marked lines (`{1,3}` is ignored), a choice of themes, and copying with colors.

## Open questions

None.
