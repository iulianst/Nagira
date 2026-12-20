//! Nagira render: the framework-free display model of a parsed document.
//!
//! Maps the nested block tree ([`nagira_markdown::Block`]) to flat display rows: each row is
//! the text to draw, styled spans keyed by byte offsets into that text, and the source byte
//! range the row came from. Nesting becomes indentation (`depth`) and list markers become
//! text prefixes, so the view layer draws rows in order without knowing Markdown.

#![forbid(unsafe_code)]

use nagira_core::ByteRange;
use nagira_markdown::{Block, Inline};

/// What a row is; the view layer maps this to fonts, colours and layout.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Role {
    /// A heading; the level is 1..=6.
    Heading(u8),
    /// A paragraph, including tight list items' implicit paragraphs.
    Paragraph,
    /// A fenced or indented code block; the text holds the code, newlines included.
    CodeBlock,
    /// A thematic break; the text is empty, the view draws a rule.
    ThematicBreak,
    /// A GFM table header row; cells joined with ` | `.
    TableHead,
    /// A GFM table body row; cells joined with ` | `.
    TableRow,
}

/// The semantic style of a span; the view layer maps this to paint.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Style {
    /// `**strong**`.
    Strong,
    /// `*em*`.
    Emphasis,
    /// `~~strike~~`.
    Strikethrough,
    /// `` `code` ``.
    Code,
    /// A link's label.
    Link,
}

/// A styled byte range within a row's display text.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Span {
    /// Byte offsets into the row's text.
    pub range: ByteRange,
    /// The style to paint over the range.
    pub style: Style,
}

/// One display row of the document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    /// What the row is.
    pub role: Role,
    /// Nesting depth: block quotes and nested lists indent by this.
    pub depth: u32,
    /// The text to draw; spans key byte offsets into it. List markers are part of it.
    pub text: String,
    /// Styled ranges within `text`.
    pub spans: Vec<Span>,
    /// The source byte range of the block this row came from.
    pub source: ByteRange,
}

/// Maps the parsed block tree to display rows, in document order.
#[must_use]
pub fn rows(blocks: &[Block<'_>]) -> Vec<Row> {
    let mut out = Vec::new();
    push_blocks(blocks, 0, &mut out);
    out
}

/// Appends rows for `blocks`, at nesting depth `depth`.
fn push_blocks(blocks: &[Block<'_>], depth: u32, out: &mut Vec<Row>) {
    for block in blocks {
        match block {
            Block::Heading {
                level,
                range,
                inlines,
            } => {
                let (text, spans) = flatten(inlines);
                out.push(Row {
                    role: Role::Heading(*level),
                    depth,
                    text,
                    spans,
                    source: *range,
                });
            }
            Block::Paragraph { range, inlines } => {
                let (text, spans) = flatten(inlines);
                out.push(Row {
                    role: Role::Paragraph,
                    depth,
                    text,
                    spans,
                    source: *range,
                });
            }
            Block::CodeBlock { range, text, .. } => out.push(Row {
                role: Role::CodeBlock,
                depth,
                text: text.to_string(),
                spans: Vec::new(),
                source: *range,
            }),
            Block::Quote { blocks, .. } => push_blocks(blocks, depth + 1, out),
            Block::List { ordered, items, .. } => {
                for (index, item) in items.iter().enumerate() {
                    let before = out.len();
                    push_blocks(&item.blocks, depth + 1, out);
                    if out.len() > before {
                        prefix_marker(&mut out[before], ordered, index);
                    }
                }
            }
            Block::ThematicBreak { range } => out.push(Row {
                role: Role::ThematicBreak,
                depth,
                text: String::new(),
                spans: Vec::new(),
                source: *range,
            }),
            Block::Table {
                range, head, rows, ..
            } => {
                // `head` is the single header row: a list of cells.
                out.push(table_row(head, Role::TableHead, depth, *range));
                for row in rows {
                    out.push(table_row(row, Role::TableRow, depth, *range));
                }
            }
        }
    }
}

/// Joins a table row's cells with ` | ` into one display row.
fn table_row(cells: &[Vec<Inline<'_>>], role: Role, depth: u32, source: ByteRange) -> Row {
    let mut text = String::new();
    let mut spans = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            text.push_str(" | ");
        }
        let at = text.len();
        let (cell_text, mut cell_spans) = flatten(cell);
        text.push_str(&cell_text);
        for span in &mut cell_spans {
            span.range.start += at as u32;
            span.range.end += at as u32;
        }
        spans.extend(cell_spans);
    }
    Row {
        role,
        depth,
        text,
        spans,
        source,
    }
}

/// Prepends a list marker (`• ` or `3. `) to a row's text, shifting its spans.
fn prefix_marker(row: &mut Row, ordered: &Option<u64>, index: usize) {
    let marker = match ordered {
        Some(start) => format!("{}.", start + index as u64),
        None => "•".to_string(),
    };
    let shift = (marker.len() + 1) as u32; // the marker plus its space
    row.text.insert_str(0, &marker);
    row.text.insert(marker.len(), ' ');
    for span in &mut row.spans {
        span.range.start += shift;
        span.range.end += shift;
    }
}

/// Flattens inlines to display text plus styled spans keyed into that text.
fn flatten(inlines: &[Inline<'_>]) -> (String, Vec<Span>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    flatten_into(inlines, &mut text, &mut spans);
    (text, spans)
}

fn flatten_into(inlines: &[Inline<'_>], text: &mut String, spans: &mut Vec<Span>) {
    for inline in inlines {
        match inline {
            Inline::Text(t) => text.push_str(t),
            Inline::Code(code) => {
                let start = text.len();
                text.push_str(code);
                spans.push(Span {
                    range: ByteRange::new(start as u32, text.len() as u32),
                    style: Style::Code,
                });
            }
            Inline::Emphasis { inlines } => styled(inlines, text, spans, Style::Emphasis),
            Inline::Strong { inlines } => styled(inlines, text, spans, Style::Strong),
            Inline::Strikethrough { inlines } => styled(inlines, text, spans, Style::Strikethrough),
            Inline::Link { inlines, .. } => styled(inlines, text, spans, Style::Link),
            Inline::Image { alt, .. } => {
                if alt.is_empty() {
                    text.push_str("[image]");
                } else {
                    text.push_str("[image: ");
                    text.push_str(alt);
                    text.push(']');
                }
            }
        }
    }
}

/// Flattens an inline's children, wrapping the result in one styled span.
fn styled(inlines: &[Inline<'_>], text: &mut String, spans: &mut Vec<Span>, style: Style) {
    let start = text.len();
    flatten_into(inlines, text, spans);
    spans.push(Span {
        range: ByteRange::new(start as u32, text.len() as u32),
        style,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::parse;

    #[test]
    fn headings_map_to_heading_rows_with_their_level() {
        let blocks = parse("# Title\n\n### Third\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].role, Role::Heading(1));
        assert_eq!(rows[0].text, "Title");
        assert_eq!(rows[1].role, Role::Heading(3));
        assert_eq!(rows[1].text, "Third");
    }

    #[test]
    fn paragraph_inlines_become_text_and_spans() {
        let blocks = parse("**strong** and *em* and `code`\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, Role::Paragraph);
        assert_eq!(rows[0].text, "strong and em and code");
        let strong = rows[0]
            .spans
            .iter()
            .find(|s| s.style == Style::Strong)
            .expect("strong span");
        assert_eq!(
            &rows[0].text[strong.range.start as usize..strong.range.end as usize],
            "strong"
        );
        assert!(rows[0].spans.iter().any(|s| s.style == Style::Emphasis));
        assert!(rows[0].spans.iter().any(|s| s.style == Style::Code));
    }

    #[test]
    fn bullet_lists_get_a_marker_on_the_first_row_of_each_item() {
        let blocks = parse("- one\n- two\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "• one");
        assert_eq!(rows[1].text, "• two");
        assert_eq!(rows[0].depth, 1);
    }

    #[test]
    fn ordered_lists_number_from_their_start() {
        let blocks = parse("3. three\n4. four\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "3. three");
        assert_eq!(rows[1].text, "4. four");
    }

    #[test]
    fn nested_lists_indent_and_keep_their_own_markers() {
        let blocks = parse("- outer\n  - inner\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "• outer");
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[1].text, "• inner");
        assert_eq!(rows[1].depth, 2);
    }

    #[test]
    fn quotes_indent_their_content() {
        let blocks = parse("> quoted\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, Role::Paragraph);
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[0].text, "quoted");
    }

    #[test]
    fn code_blocks_keep_their_text_and_role() {
        let blocks = parse("```rs\nfn main() {}\n```\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, Role::CodeBlock);
        assert_eq!(rows[0].text, "fn main() {}\n");
    }

    #[test]
    fn thematic_breaks_become_empty_rows() {
        let blocks = parse("a\n\n---\n\nb\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].role, Role::ThematicBreak);
        assert_eq!(rows[1].text, "");
    }

    #[test]
    fn tables_join_their_cells() {
        let blocks = parse("| a | b |\n| --- | --- |\n| 1 | 2 |\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].role, Role::TableHead);
        assert_eq!(rows[0].text, "a | b");
        assert_eq!(rows[1].role, Role::TableRow);
        assert_eq!(rows[1].text, "1 | 2");
    }

    #[test]
    fn images_become_placeholders_with_their_alt_text() {
        let blocks = parse("![the alt](x.png)\n");
        let rows = rows(&blocks);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "[image: the alt]");
    }

    #[test]
    fn spans_key_offsets_into_the_row_text_after_marker_prefixing() {
        // A strong span inside a list item: the marker shifts the offsets.
        let blocks = parse("- **bold**\n");
        let rows = rows(&blocks);
        assert_eq!(rows[0].text, "• bold");
        let span = rows[0]
            .spans
            .iter()
            .find(|s| s.style == Style::Strong)
            .expect("strong span");
        assert_eq!(
            &rows[0].text[span.range.start as usize..span.range.end as usize],
            "bold"
        );
    }
}
