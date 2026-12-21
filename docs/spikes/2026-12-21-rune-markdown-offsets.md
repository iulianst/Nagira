# Spike 4 result: `rune-markdown` offsets

Date: 2026-12-21. Verdict: **the byte ranges are usable for the block tree**, with three rules the tree
must follow (below). The risk "nested structures don't map onto a flat model" is cleared for block ranges.
Inline ranges are also exact, but `nagira-markdown` does not keep them yet.

Pinned commit `8a0a7bd74a68ae85f100450e9be3883fde8e5bce`, `rune-markdown` through `Parser::new_ext` with
`into_offset_iter()`.

## Corpus

`tests/fixtures/markdown/offsets/`, stored byte for byte (`.gitattributes` has `* -text`):

| File | What it covers |
|---|---|
| `nested.md` | Heading with emphasis, a block quote holding a list with a lazy continuation line, an ordered list with a fenced code block and a nested bullet list, a link with emphasis inside |
| `nested-crlf.md` | The same file with CRLF line endings |
| `nested-bom.md` | The same file with a UTF-8 BOM |
| `nested-bom-crlf.md` | BOM and CRLF together |
| `multibyte.md` | Accented, CJK and emoji text, strong, code, strikethrough inside list items |

The expected ranges in `crates/markdown/tests/offsets.rs` are written from the source text, not copied from
the parser. Each one was checked against the dump of every event before the test was written.

## Tests

`crates/markdown/tests/offsets.rs` (9 tests, all passing):

- Start events of `nested.md` and `nested-crlf.md` cover exactly the expected source.
- A UTF-8 BOM, stripped before parsing, gives the same ranges (shifted by the 3 BOM bytes in the file).
- Multibyte text: every range is on a char boundary, and leaf text equals its source slice.
- Pinned gaps: the two mismatches below are asserted, so a `rune-markdown` change that fixes them fails the test.

## Mismatches found

Every mismatch found, however small:

1. **Block ranges include their line break, paragraph ranges do not.** `# Nested *spike*\n` is `0..17`
   (heading), the block quote and the list items also end after their `\n`, but `Quoted list:` is `20..32`
   (paragraph, no break). The tree must not assume all blocks end the same way. Rule: take a block's extent
   from its own range, and do not infer it from where its text ends.

2. **Container prefixes are in no leaf event.** The `>   ` in front of the lazy continuation line
   `>   with a second line` is between the `SoftBreak` (`52..53`) and the next `Text` (`57..75`), so no leaf
   covers bytes 53 to 57. Leaves do not tile their block. Rule: when mapping source to the display, the
   prefix bytes come from the block's own range, not from its leaves.

3. **CRLF code lines split the line break.** In `nested-crlf.md`, the `\r` at the end of `fn main() {}` is in
   no event range, and the `\n` is its own event. In the LF file the same break is inside one text event.
   The code block's Start event covers both. Rule: a code block's text is read from its range, and a leaf
   range is never assumed to contain its line break.

4. **A BOM is read as text.** Left in the text, the BOM makes `# Nested` a paragraph, and the heading's
   range starts at byte 0 with the BOM. The file's BOM bytes are not part of the parsed text. Rule: strip a
   UTF-8 BOM before parsing and add its 3 bytes back when mapping to file offsets. The editor must do this
   in the file-reading path, not in the parser.

5. **Multibyte text: no mismatch.** Every range is byte-exact and on char boundaries, including CJK, accented
   and emoji text. Leaf text equals its source slice.

## Consequences

- The block tree is keyed on each block's source range, and each block owns its line break (rule 1). Leaves
  are only used for styling inside a block, not for finding its extent (rule 2).
- Code block text comes from its range, so CRLF stays correct (rule 3).
- A BOM is stripped in the file-reading path, and the 3 bytes are added back for file offsets (rule 4).
- Inline ranges exist in `rune-markdown` but `nagira-markdown`'s `Inline` nodes do not keep them. The
  live-preview spike read them directly. The block tree must keep them for the editor (spike 2's gap 2).

## Not covered yet

The corpus has one nested document and one multibyte document. Tables, footnotes, task lists, HTML, reference
links, and very large or pathological nesting are not in it. They need fixtures before the editor relies on
their ranges, and M2's round-trip suite will add them.
