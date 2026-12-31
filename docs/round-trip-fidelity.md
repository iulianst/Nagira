# Round-trip fidelity

This rule is non-negotiable. When any other rule or design choice conflicts with it, this one wins.

The Markdown file on disk is the only source of truth. Nagira is an editor *for that file*, not a rich-text
editor that exports Markdown.

## Rules

1. **Open, then save without edits produces the original bytes exactly.** That includes line endings
   (LF/CRLF, even mixed), a BOM if present, trailing whitespace, a missing final newline, tabs vs spaces, and
   unknown or invalid syntax.
2. **An edit changes only the bytes it has to.** No reflowing, re-wrapping, re-indenting or re-numbering of
   untouched text.
3. **No normalization, ever.** Don't swap `*`/`_`, bullet characters, heading styles, code block styles,
   fence characters or link styles. Don't re-pad tables or add escapes the user didn't type. There are four
   exceptions, for the sign that is typed: a `|` in a cell of a table is written `\|`, because a bare one would end
   the cell, and a `\` typed in the text of Edit mode is written `\\`, because a bare one would hide itself before a sign,
   and once again when what is typed makes code or a formula of that text, which has no escapes;
   a pasted one is written so only at the end of what is pasted, right before a sign or a line break.
   In a drawn formula a typed sign that TeX uses itself, such as `%`, is written so that it shows: `\%`,
   and a `\` typed before something gets a space behind it, so that this does not become a part of the name.
   In the text of a flowchart a typed sign that Mermaid would read as a mark is written so that it shows: the text gets
   quote marks, and the sign its code, such as `#92;` for a `\`. The signs that were there keep their bytes.
   A new construct uses the style already used nearby in the document, then a fixed default. A new table always uses the
   default.
4. **Unknown content passes through untouched.** Raw HTML, front matter, extension syntax and malformed
   Markdown keep their bytes. If something can't be rendered, show it as source.
5. **Structured edits are source edits.** A table grid, task checkbox, image or math widget turns each action
   into a minimal text edit on that block's byte range. If an action can't be expressed that way, reveal the
   source instead of rewriting the block.
6. **Undo restores bytes.** Any sequence of edits followed by undoing all of them gives back the original
   bytes.

The viewer respects this too. It writes to the file it displays only when a task box is clicked: that changes the one
character in the box and saves the document.

## Enforcement

- A golden corpus in `tests/fixtures/roundtrip/` (syntax examples in the CommonMark and GFM categories, real docs, CRLF/BOM/mixed
  endings, front matter, raw HTML, malformed files, a 20k+ line stress document). Open → save must give
  identical bytes.
- Edit-locality tests per editing command, plus property tests: random edits never touch bytes outside their
  ranges, and undoing everything restores the original.
- These run in CI on every platform. A failing round-trip test blocks merging. No allow-lists of "known
  differences".
