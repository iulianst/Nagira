# Spike 2 result: live-preview fit

Date: 2026-12-21. Verdict: **`rune-edit` can carry the live-preview editor over the raw source**, with the
gaps listed below. The prototype is `spikes/live-preview` (crate `live-preview-spike`). Its tests and a
headless render of `tests/fixtures/markdown/sample.md` back the result.

Pinned commit `8a0a7bd74a68ae85f100450e9be3883fde8e5bce`. The prototype uses the real `rune-edit` (the
`text-edit` feature is on by default), not the `edit_stub` fallback.

## How it works

The field holds the Markdown source, unchanged. Everything the reader sees is an overlay derived from the
source, applied to the `TextEdit` model. None of it changes the text.

| Need | Mechanism in `rune-edit` / `rune-el` | Result |
|---|---|---|
| Hidden syntax (`**`, `#`, `- `, `>`, fences, link tails) | `TextEdit::set_concealed` (display map; caret and selection skip hidden bytes) | Works. The displayed text drops every marker (tested). |
| Inline styles (bold, italic, strike, code, link) | `TextEdit::set_marks` with `MarkRange` | Works. Styled content, code background, link colour. |
| Block styles (heading, quote bar, bullet, numbered, code) | `TextEdit::set_blocks`, one `Block` per source line | Works. Heading sizes, quote bar and indent, list levels, code fill. |
| Per-range styles | `El::decorations(Vec<Span>)` with size, weight, mono, colour, bg, underline | Available; the prototype uses it for the revealed-marker colour. |
| Reveal markers at the caret | `on_selection_change` recomputes the overlay for the caret's construct | Works. Markers come back dimmed inside their construct. |
| Tables in the text flow | `El::line_widget_auto` below the table's first line, with the table source concealed | Works. The grid sits in the flow, its height is measured, and the carets stay aligned. |
| Images in the text flow | `El::line_widget` with a fixed height | Works for layout. The prototype draws a placeholder with the alt text; loading the file is not exercised. |
| Horizontal rule | Concealed `---`, `El::line_widget` with a 1 px divider | Works. `Block::Rule` draws nothing, so it is not used. |
| Undo, caret, IME, clipboard | `rune-edit` | Not exercised here. These come with the field, so they stay the M3 gate. |

Round-trip: the test `refreshing_never_changes_the_text` and the `State::new` checks compare the model text
with the source byte for byte. Overlays are recomputed from the text on every edit and caret move, and
`set_concealed`, `set_marks` and `set_blocks` never write to the text or the undo history.

## Gaps and what they imply

1. **A hidden line keeps its height.** Concealing a line's text leaves its line break, so a table, a fenced
   code block's fence, or a rule still takes one visual line, and the widget sits below it. The sample shows
   the extra gap above the table. Consequence: the preview is slightly taller than a rendered page, but
   never wrong. Fix options: conceal the line break too, which merges lines (done for fences and tables, see
   the trailing newline rule in `overlay.rs`), or a rune change that lets a line take zero height.
2. **Source ranges for inline syntax are missing in `nagira-markdown`.** Its `Inline` nodes carry no byte
   range (only blocks do). The prototype reads `rune-markdown`'s offset events directly. The editor needs
   inline ranges, so `nagira-markdown` has to keep them. This is the spike 4 concern, and it is now a
   known requirement.
3. **Block styles cap nesting.** `Block::Bullet` and `Block::Numbered` go to level 3, and `Block::Quote` has
   no level. Deeper lists and nested quotes need a different style source, or a per-range indent.
4. **Tables are not aligned.** The widget draws cells in a row with fixed gaps, so columns do not line up. A
   real table widget needs column widths from the parsed table; this is a widget job, not a field one.
5. **Rule divider.** Done with a line widget, as above. `Block::Rule` is not a divider.
6. **Widgets only attach below a line.** An image or table in the middle of a paragraph is placed below the
   visual line that holds its first byte. Inline images need a pill (`Mark::Pill`), which is single-line and
   atomic, so it cannot hold a table and it removes the image's source from editing.
7. **Editing raw syntax inside a widget.** A revealed table is shown as its source; a hidden one is not
   editable as text. The reveal rule (caret inside the construct) is the way in. Not yet tested by hand.
8. **Accessibility.** The debug build warns when a field has no name; the prototype sets a label.
   Accessibility of the concealed text and widgets is not checked.

## Performance

Measured on the dev PC (Windows 11, release build with `--features tooling`, `--snap`), with the prototype's
single whole-document field. The first frame includes laying out the field.

| Document | Lines | First frame |
|---|---|---|
| `sample.md` fixture | 60 | 14 ms |
| Generated Markdown | 1,000 | 24 ms |
| Generated Markdown | 3,000 | 74 ms |
| Generated Markdown (stress) | 20,026 | **2,982 ms** |

`decorate` (the overlay derivation, run on every edit and caret move) takes 7 ms on the 20,026-line file, so
the derivation is not the problem. The field's layout is: it grows about linearly with the document (8,435
layout nodes at 20k lines) and only the visible glyphs are drawn (205 glyphs in every case), so the first
frame cost is in building the layout of the whole text, not in painting.

**Verdict on performance: the single-field design fails the budget at 20k lines.** A 3 s first frame is far
over budget; the viewer's virtualised Read mode renders the same file in about 250 ms. The fallback is a
field per block (or per section) inside a virtual list, each field holding a slice of the source with its
own overlay. That keeps the layout cost to the visible blocks, at the cost of selection and undo that span
blocks. It is a larger change and needs its own spike before M3 commits to it.

Note for future measurements: a release build ignores `--snap` unless the `tooling` feature is on. Without
it the process opens a window and waits, which looks like a hang. Also, `cargo test --release` rebuilds the
binary without the feature, so rebuild with `--features tooling` before measuring again.

## Verdict and next step

The field can show the source as a live preview: marks, block styles, hidden syntax, reveal at the caret,
tables and images in the flow, with the text unchanged. The layout gaps are details, and the inline-range
requirement is a parser change. The performance result is the blocker: a single `rune-edit` field over a
20k-line document takes 3 s to first frame. Next:

1. Keep `rune-edit` as the engine for the editing features, but not as one field for the whole document.
2. A field per block in a windowed scroll viewport (M3 prerequisite). Done: at 20k lines, 29 ms to the first
   frame and 0.4 ms a frame when scrolling. Mounting every block's field is not viable. See
   [2026-12-21-block-fields.md](2026-12-21-block-fields.md) for the gaps (heights, undo, selection).
3. Make `nagira-markdown` keep inline byte ranges (spike 4).
