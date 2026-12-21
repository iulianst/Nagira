# Spec: round-trip corpus

M2 item 7 of the [roadmap](../plans/2026-12-19-development-roadmap.md), the golden corpus that
[round-trip fidelity](../round-trip-fidelity.md) asks for. The stress document is already in the corpus
([large-documents spec](2026-12-21-large-documents.md)).

## Goal

Every file in the corpus opens and saves back to exactly its own bytes, and every file renders without a panic.
The corpus is the gate: a change that breaks any file fails `cargo test`.

## Corpus

Files live in `tests/fixtures/roundtrip/`, one case per file, with a name that says what it tests. They cover:

- **Line endings and bytes:** LF, CRLF, mixed LF and CRLF, lone CR, no final newline, extra blank lines at the
  end, trailing spaces, tabs and spaces, a NUL character, multibyte and right-to-left text, zero-width characters,
  an empty file, a file of only whitespace, a file of only a newline.
- **BOM:** with LF, with CRLF, and a BOM alone.
- **Markdown syntax:** setext headings, indented and fenced code (tildes, longer fences around shorter ones),
  link reference definitions, autolinks, entities, backslash escapes, hard breaks, emphasis edge cases, nested
  lists with mixed markers, block quotes in lists, deep nesting.
- **GFM:** tables with alignments, escaped pipes and no outer pipes, task lists, strikethrough, footnotes.
- **Extensions and unknown content:** YAML and TOML front matter, raw HTML blocks and inline HTML, comments, math,
  wiki links, highlight marks, admonitions.
- **Malformed input:** an unclosed fence, unbalanced emphasis and brackets, a table without a delimiter row,
  rows of uneven width.
- **Real files:** three variants of `docs/coding-rules.md`: as is, with CRLF line endings, and with a BOM.
- **Stress:** `tests/fixtures/stress/stress-20k.md`, included in the same walk.

The syntax examples are written for this corpus. They follow the categories of the CommonMark and GFM specs, but
the spec text itself is not copied: it is CC-BY-SA, and this repository is MIT. The corpus can grow later with more
examples.

## Checks

1. **Open, then save without edits, gives the original bytes.** Load each file with `nagira-core`, save it back
   with the same BOM and text the viewer uses (`save::write`), and compare bytes. Covered by
   `crates/core/tests/roundtrip.rs`.
2. **Every file renders without a panic.** Parse and build the display items of each file, in
   `crates/render/tests/corpus.rs`. Malformed input is allowed to render oddly, never to panic.
3. **The walk finds the corpus.** The test fails if fewer files than the corpus holds are found, so a moved folder
   cannot make the gate pass silently.
4. **A file that is not UTF-8 is refused at open** and is never written: it stays byte-identical on disk. Covered
   by a test with a generated file, not a corpus file.

## Out of scope

- Edit-locality tests and property tests over random edits, undo: they need the editing commands, so they come
  with M3.
- Adding CRLF or BOM variants of the syntax examples automatically: the corpus has the cases written out, which
  keeps every file readable in a diff.
