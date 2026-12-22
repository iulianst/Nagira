//! Nagira render: the framework-free display model of a parsed document.
//!
//! Maps the nested block tree ([`nagira_markdown::Block`]) to display items in document
//! order. Most blocks become flat [`Row`]s: the text to draw, styled spans keyed by byte
//! offsets into that text, and the source byte range the row came from. GFM tables become
//! structured [`Table`] items with cells and per-column alignment. Nesting becomes
//! indentation (`depth`) and list markers become text prefixes, so the view layer draws
//! items in order without knowing Markdown.

#![forbid(unsafe_code)]

use nagira_core::ByteRange;
use nagira_markdown::{Alignment, Block, Inline};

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

/// The horizontal alignment of one table column.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum ColumnAlign {
    /// Left-aligned: no marker or `:---`.
    #[default]
    Left,
    /// Centered: `:---:`.
    Center,
    /// Right-aligned: `---:`.
    Right,
}

/// One table cell: its display text and the styles keyed into that text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    /// The text to draw.
    pub text: String,
    /// Styled ranges within `text`.
    pub spans: Vec<Span>,
}

/// A GFM table with a header row and body rows, every row holding one cell per column.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Table {
    /// Nesting depth: block quotes and nested lists indent by this.
    pub depth: u32,
    /// One alignment per column; every cell at index `i` uses `alignments[i]`.
    pub alignments: Vec<ColumnAlign>,
    /// The header row's cells.
    pub head: Vec<Cell>,
    /// The body rows' cells.
    pub rows: Vec<Vec<Cell>>,
    /// The source byte range of the table.
    pub source: ByteRange,
}

/// One display item of the document, in document order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    /// A single-line display row: heading, paragraph, code block or rule.
    Row(Row),
    /// A GFM table laid out as an aligned grid.
    Table(Table),
}

/// Maps the parsed block tree to display items, in document order.
#[must_use]
pub fn items(blocks: &[Block<'_>]) -> Vec<Item> {
    let mut out = Vec::new();
    push_blocks(blocks, 0, &mut out);
    out
}

/// Appends items for `blocks`, at nesting depth `depth`.
fn push_blocks(blocks: &[Block<'_>], depth: u32, out: &mut Vec<Item>) {
    for block in blocks {
        match block {
            Block::Heading {
                level,
                range,
                inlines,
            } => out.push(Item::Row(inline_row(
                Role::Heading(*level),
                depth,
                *range,
                inlines,
            ))),
            Block::Paragraph { range, inlines } => out.push(Item::Row(inline_row(
                Role::Paragraph,
                depth,
                *range,
                inlines,
            ))),
            Block::CodeBlock { range, text, .. } => out.push(Item::Row(Row {
                role: Role::CodeBlock,
                depth,
                text: without_final_break(text).to_string(),
                spans: Vec::new(),
                source: *range,
            })),
            Block::Quote { blocks, .. } => push_blocks(blocks, depth + 1, out),
            Block::List { ordered, items, .. } => {
                for (index, item) in items.iter().enumerate() {
                    let before = out.len();
                    push_blocks(&item.blocks, depth + 1, out);
                    mark_item(out, before, depth + 1, item.range, &marker(*ordered, index));
                }
            }
            Block::ThematicBreak { range } => out.push(Item::Row(Row {
                role: Role::ThematicBreak,
                depth,
                text: String::new(),
                spans: Vec::new(),
                source: *range,
            })),
            Block::Table {
                range,
                alignments,
                head,
                rows,
            } => out.push(Item::Table(table(alignments, head, rows, depth, *range))),
        }
    }
}

/// Builds a row holding flattened inline text and its styled spans.
fn inline_row(role: Role, depth: u32, source: ByteRange, inlines: &[Inline<'_>]) -> Row {
    let (text, spans) = flatten(inlines);
    Row {
        role,
        depth,
        text,
        spans,
        source,
    }
}

/// Builds a table, padding ragged rows with empty cells to one cell per column.
fn table(
    column_alignments: &[Alignment],
    head: &[Vec<Inline<'_>>],
    body: &[Vec<Vec<Inline<'_>>>],
    depth: u32,
    source: ByteRange,
) -> Table {
    let columns = column_alignments
        .len()
        .max(head.len())
        .max(body.iter().map(Vec::len).max().unwrap_or(0));
    let mut alignments: Vec<ColumnAlign> = column_alignments
        .iter()
        .map(|alignment| match alignment {
            Alignment::None | Alignment::Left => ColumnAlign::Left,
            Alignment::Center => ColumnAlign::Center,
            Alignment::Right => ColumnAlign::Right,
        })
        .collect();
    alignments.resize(columns, ColumnAlign::Left);
    Table {
        depth,
        alignments,
        head: cells_of(head, columns),
        rows: body.iter().map(|row| cells_of(row, columns)).collect(),
        source,
    }
}

/// Flattens one table row's cells and pads it to `columns` cells.
fn cells_of(cells: &[Vec<Inline<'_>>], columns: usize) -> Vec<Cell> {
    let mut out: Vec<Cell> = cells
        .iter()
        .map(|inlines| {
            let (text, spans) = flatten(inlines);
            Cell { text, spans }
        })
        .collect();
    out.resize_with(columns, || Cell {
        text: String::new(),
        spans: Vec::new(),
    });
    out
}

/// A code block's text without the line break that ends its last line, which would draw as an
/// empty line.
fn without_final_break(text: &str) -> &str {
    let text = text.strip_suffix('\n').unwrap_or(text);
    text.strip_suffix('\r').unwrap_or(text)
}

/// The marker of a list's item number `index`: `•`, or its number.
fn marker(ordered: Option<u64>, index: usize) -> String {
    match ordered {
        Some(start) => format!("{}.", start + index as u64),
        None => "•".to_string(),
    }
}

/// Draws a list item's marker. It starts the item's first row when that row is running text;
/// before code, a table or a rule, it gets a row of its own, so it never becomes part of them.
fn mark_item(out: &mut Vec<Item>, first: usize, depth: u32, source: ByteRange, marker: &str) {
    match out.get_mut(first) {
        Some(Item::Row(row)) if matches!(row.role, Role::Heading(_) | Role::Paragraph) => {
            prefix_marker(row, marker);
        }
        _ => out.insert(
            first,
            Item::Row(Row {
                role: Role::Paragraph,
                depth,
                text: marker.to_string(),
                spans: Vec::new(),
                source,
            }),
        ),
    }
}

/// Prepends a list marker and a space to a row's text, shifting its spans.
fn prefix_marker(row: &mut Row, marker: &str) {
    let shift = (marker.len() + 1) as u32; // the marker plus its space
    row.text.insert_str(0, marker);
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

    /// The row items of a document, asserting it holds no tables.
    fn row_items(markdown: &str) -> Vec<Row> {
        items(&parse(markdown))
            .into_iter()
            .map(|item| match item {
                Item::Row(row) => row,
                Item::Table(table) => panic!("expected rows, got a table: {table:?}"),
            })
            .collect()
    }

    #[test]
    fn headings_map_to_heading_rows_with_their_level() {
        let rows = row_items("# Title\n\n### Third\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].role, Role::Heading(1));
        assert_eq!(rows[0].text, "Title");
        assert_eq!(rows[1].role, Role::Heading(3));
        assert_eq!(rows[1].text, "Third");
    }

    #[test]
    fn paragraph_inlines_become_text_and_spans() {
        let rows = row_items("**strong** and *em* and `code`\n");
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
        let rows = row_items("- one\n- two\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "• one");
        assert_eq!(rows[1].text, "• two");
        assert_eq!(rows[0].depth, 1);
    }

    #[test]
    fn ordered_lists_number_from_their_start() {
        let rows = row_items("3. three\n4. four\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "3. three");
        assert_eq!(rows[1].text, "4. four");
    }

    #[test]
    fn nested_lists_indent_and_keep_their_own_markers() {
        let rows = row_items("- outer\n  - inner\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "• outer");
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[1].text, "• inner");
        assert_eq!(rows[1].depth, 2);
    }

    #[test]
    fn quotes_indent_their_content() {
        let rows = row_items("> quoted\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, Role::Paragraph);
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[0].text, "quoted");
    }

    #[test]
    fn code_blocks_keep_their_text_and_role() {
        let rows = row_items("```rs\nfn main() {}\n```\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, Role::CodeBlock);
        assert_eq!(rows[0].text, "fn main() {}");
    }

    #[test]
    fn a_marker_before_code_a_table_or_a_rule_has_its_own_row() {
        for markdown in [
            "- ```\n  cargo build\n  ```\n",
            "- | a |\n  | --- |\n  | 1 |\n",
            "- ***\n",
        ] {
            let items = items(&parse(markdown));
            assert_eq!(items.len(), 2, "{markdown:?}");
            assert!(
                matches!(&items[0], Item::Row(row) if row.text == "•"),
                "{markdown:?}: {:?}",
                items[0]
            );
            assert!(
                !matches!(&items[1], Item::Row(row) if row.text.contains('•')),
                "{markdown:?}"
            );
        }
    }

    #[test]
    fn thematic_breaks_become_empty_rows() {
        let rows = row_items("a\n\n---\n\nb\n");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].role, Role::ThematicBreak);
        assert_eq!(rows[1].text, "");
    }

    #[test]
    fn tables_become_structured_items_with_column_alignment() {
        let text = "| Name | Score | Note |\n| :--- | :---: | ---: |\n| alpha | 1 | **good** |\n| beta | 2 |\n";
        let items = items(&parse(text));
        assert_eq!(items.len(), 1);
        let Item::Table(table) = &items[0] else {
            panic!("expected a table item");
        };
        assert_eq!(
            table.alignments,
            [ColumnAlign::Left, ColumnAlign::Center, ColumnAlign::Right]
        );
        assert_eq!(table.head.len(), 3);
        assert_eq!(table.head[0].text, "Name");
        assert_eq!(table.head[2].text, "Note");
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0][2].text, "good");
        // A short body row is padded to the table's column count.
        assert_eq!(table.rows[1].len(), 3);
        assert_eq!(table.rows[1][2].text, "");
        // Cell spans key into the cell's own text.
        let strong = table.rows[0][2]
            .spans
            .iter()
            .find(|s| s.style == Style::Strong)
            .expect("strong span");
        assert_eq!(
            &table.rows[0][2].text[strong.range.start as usize..strong.range.end as usize],
            "good"
        );
        // The table's source range keys the whole table in the source text.
        let keyed = &text[table.source.start as usize..table.source.end as usize];
        assert!(keyed.contains("| Name | Score | Note |"), "{keyed:?}");
        assert!(keyed.contains("| beta | 2 |"), "{keyed:?}");
    }

    #[test]
    fn table_alignment_markers_map_to_column_alignments() {
        let text = "| a | b | c | d |\n| --- | :--- | :---: | ---: |\n| 1 | 2 | 3 | 4 |\n";
        let items = items(&parse(text));
        let Item::Table(table) = &items[0] else {
            panic!("expected a table item");
        };
        assert_eq!(
            table.alignments,
            [
                ColumnAlign::Left,
                ColumnAlign::Left,
                ColumnAlign::Center,
                ColumnAlign::Right
            ]
        );
    }

    #[test]
    fn tables_keep_their_nesting_depth() {
        let items = items(&parse("> | a |\n> | --- |\n> | 1 |\n"));
        let Item::Table(table) = &items[0] else {
            panic!("expected a table item");
        };
        assert_eq!(table.depth, 1);
    }

    #[test]
    fn images_become_placeholders_with_their_alt_text() {
        let rows = row_items("![the alt](x.png)\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "[image: the alt]");
    }

    #[test]
    fn spans_key_offsets_into_the_row_text_after_marker_prefixing() {
        // A strong span inside a list item: the marker shifts the offsets.
        let rows = row_items("- **bold**\n");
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
