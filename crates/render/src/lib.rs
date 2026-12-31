//! Nagira render: the framework-free display model of a parsed document.
//!
//! Maps the nested block tree ([`nagira_markdown::Block`]) to display items in document
//! order. Most blocks become flat [`Row`]s: the text to draw, styled spans keyed by byte
//! offsets into that text, and the source byte range the row came from. GFM tables become
//! structured [`Table`] items with cells and per-column alignment. Nesting becomes
//! indentation (`depth`) and list markers become text prefixes, so the view layer draws
//! items in order without knowing Markdown.

#![forbid(unsafe_code)]

mod code;
mod field;
mod flat;
mod headings;
mod math;
mod quotes;

use std::borrow::Cow;
use std::sync::Arc;

use nagira_core::ByteRange;
use nagira_markdown::{
    Alignment, Block, Definitions, Grid, Inline, Piece, Task, is_diagram, parse,
};

pub use code::{COLORED_BYTES, Code, CodeKind, CodeSpan, Language, tag_of_piece};
pub use field::{Field, Unit, UnitKind, cell_field, field};
use flat::{Addresses, flatten};
pub use headings::heading_named;
pub use math::{Math, math_row, reading_items};
pub use quotes::Quotes;

/// What a row is; the view layer maps this to fonts, colours and layout.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Role {
    /// A heading; the level is 1..=6.
    Heading(u8),
    /// A paragraph, including tight list items' implicit paragraphs.
    Paragraph,
    /// A fenced or indented code block; the text holds the code, newlines included.
    CodeBlock,
    /// The code of a Mermaid diagram, which can be drawn.
    Diagram,
    /// A thematic break; the text is empty, the view draws a rule.
    ThematicBreak,
    /// A `$$` formula on a line of its own. The text is its source, with its line breaks.
    Formula,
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

/// An image within a display text, which has [`image_text`] in its place.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Image {
    /// Byte offsets into the text.
    pub range: ByteRange,
    /// Its destination, as the Markdown gives it.
    pub dest: Arc<str>,
    /// Its alt text.
    pub alt: String,
}

/// The most links of one text that work. The others have only the color: with 100,000 each move of the mouse over them
/// took 30 ms.
pub const MAX_LINKS: usize = 10_000;

/// A link within a display text. It has a text and an address.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Link {
    /// Byte offsets into the text.
    pub range: ByteRange,
    /// Its destination, as the Markdown gives it.
    pub dest: Arc<str>,
}

/// One display row of the document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    /// What the row is.
    pub role: Role,
    /// Nesting depth: block quotes and nested lists indent by this.
    pub depth: u32,
    /// Which of these levels are quotes.
    pub quotes: Quotes,
    /// The text to draw; spans key byte offsets into it. List markers are part of it.
    pub text: String,
    /// Styled ranges within `text`.
    pub spans: Vec<Span>,
    /// The images in `text`, in order.
    pub images: Vec<Image>,
    /// The formulas in `text`, in order.
    pub math: Vec<Math>,
    /// The links in `text`, in order.
    pub links: Vec<Link>,
    /// The text that the name of a heading is made of, if that is not `text`.
    pub name: Option<String>,
    /// The source byte range of the block this row came from.
    pub source: ByteRange,
    /// The task boxes in the markers of `text`.
    pub boxes: Vec<TaskBox>,
    /// The language of a code block, if it has colors.
    pub language: Option<Language>,
    /// The tag of a code block with a fence. It is empty if the fence names no language.
    pub tag: Option<String>,
}

/// A task box in the text of a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskBox {
    /// Where it is in the text.
    pub at: ByteRange,
    /// The source byte range of the box, with its brackets.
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
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Cell {
    /// The text to draw.
    pub text: String,
    /// Styled ranges within `text`.
    pub spans: Vec<Span>,
    /// The images in `text`, in order.
    pub images: Vec<Image>,
    /// The formulas in `text`, in order.
    pub math: Vec<Math>,
    /// The links in `text`, in order.
    pub links: Vec<Link>,
}

/// A GFM table with a header row and body rows, every row holding one cell per column.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Table {
    /// Nesting depth: block quotes and nested lists indent by this.
    pub depth: u32,
    /// Which of these levels are quotes.
    pub quotes: Quotes,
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
    /// A single-line display row: heading, paragraph, code block, rule or formula.
    Row(Row),
    /// A GFM table laid out as an aligned grid.
    Table(Table),
}

impl Item {
    /// The quotes around it.
    #[must_use]
    pub fn quotes(&self) -> Quotes {
        match self {
            Self::Row(row) => row.quotes,
            Self::Table(table) => table.quotes,
        }
    }

    /// The links of the row, or of cell `cell` of the table, counted from the head row by row.
    #[must_use]
    pub fn links(&self, cell: Option<usize>) -> &[Link] {
        match self {
            Self::Row(row) => &row.links,
            Self::Table(table) => cell
                .and_then(|cell| table.cell(cell))
                .map_or(&[], |cell| &cell.links),
        }
    }
}

impl Table {
    /// The cell with this number, counted from the head row by row.
    fn cell(&self, number: usize) -> Option<&Cell> {
        let columns = self.head.len();
        let Some(number) = number.checked_sub(columns) else {
            return self.head.get(number);
        };
        let row = self.rows.get(number.checked_div(columns)?)?;
        row.get(number % columns)
    }
}

/// Maps the parsed block tree to display items, in document order.
#[must_use]
pub fn items(blocks: &[Block<'_>]) -> Vec<Item> {
    // Rows are large, so a list that grows from nothing copies many bytes.
    let mut out = Vec::with_capacity(blocks.len());
    push_blocks(blocks, 0, &mut Addresses::default(), &mut out);
    out
}

/// Appends items for `blocks`, at nesting depth `depth`.
fn push_blocks(blocks: &[Block<'_>], depth: u32, addresses: &mut Addresses, out: &mut Vec<Item>) {
    for block in blocks {
        match block {
            Block::Heading {
                level,
                range,
                inlines,
            } => out.push(Item::Row(Row {
                name: headings::name_text(inlines),
                ..inline_row(Role::Heading(*level), depth, *range, inlines, addresses)
            })),
            Block::Paragraph { range, inlines } => {
                math::push_paragraph(depth, *range, inlines, addresses, out);
            }
            Block::CodeBlock {
                range,
                info,
                written,
                closed,
                text,
            } => {
                let role = code_role(info.as_deref(), *closed);
                let info = info.as_deref();
                let row = code_row(role, depth, *range, info, *written, text);
                out.push(Item::Row(row));
            }
            Block::Quote { blocks, .. } => {
                let before = out.len();
                push_blocks(blocks, depth + 1, addresses, out);
                quotes::surround(&mut out[before..], depth);
            }
            Block::List { ordered, items, .. } => {
                for (index, item) in items.iter().enumerate() {
                    let before = out.len();
                    push_blocks(&item.blocks, depth + 1, addresses, out);
                    let marker = marker(*ordered, index, item.task.map(|task| task.checked));
                    let row = mark_item(out, before, depth + 1, item.range, &marker);
                    add_box(row, item.task, marker.len());
                }
            }
            Block::ThematicBreak { range } => out.push(Item::Row(Row {
                role: Role::ThematicBreak,
                depth,
                quotes: Quotes::default(),
                text: String::new(),
                spans: Vec::new(),
                images: Vec::new(),
                math: Vec::new(),
                links: Vec::new(),
                name: None,
                source: *range,
                boxes: Vec::new(),
                language: None,
                tag: None,
            })),
            Block::Table {
                range,
                alignments,
                head,
                rows,
            } => out.push(Item::Table(table(
                alignments, head, rows, depth, *range, addresses,
            ))),
        }
    }
}

/// Builds a row holding flattened inline text and its styled spans.
fn inline_row(
    role: Role,
    depth: u32,
    source: ByteRange,
    inlines: &[Inline<'_>],
    addresses: &mut Addresses,
) -> Row {
    let Cell {
        text,
        spans,
        images,
        math,
        links,
    } = flatten(inlines, addresses);
    Row {
        role,
        depth,
        quotes: Quotes::default(),
        text,
        spans,
        images,
        math,
        links,
        name: None,
        source,
        boxes: Vec::new(),
        language: None,
        tag: None,
    }
}

/// Builds the row of a code block with this `role`, whose fence has `info`, `written` so in the document.
fn code_row(
    role: Role,
    depth: u32,
    source: ByteRange,
    info: Option<&str>,
    written: Option<&str>,
    text: &str,
) -> Row {
    let text = without_final_break(text);
    Row {
        role,
        depth,
        quotes: Quotes::default(),
        text: text.to_string(),
        spans: Vec::new(),
        images: Vec::new(),
        math: math::of_code(info, text).into_iter().collect(),
        links: Vec::new(),
        name: None,
        source,
        boxes: Vec::new(),
        language: written.or(info).and_then(Language::of_info),
        tag: written.map(code::tag_of),
    }
}

/// Builds a table, padding ragged rows with empty cells to one cell per column.
fn table(
    column_alignments: &[Alignment],
    head: &[Vec<Inline<'_>>],
    body: &[Vec<Vec<Inline<'_>>>],
    depth: u32,
    source: ByteRange,
    addresses: &mut Addresses,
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
        quotes: Quotes::default(),
        alignments,
        head: cells_of(head, columns, addresses),
        rows: body
            .iter()
            .map(|row| cells_of(row, columns, addresses))
            .collect(),
        source,
    }
}

/// Flattens one table row's cells and pads it to `columns` cells.
fn cells_of(cells: &[Vec<Inline<'_>>], columns: usize, addresses: &mut Addresses) -> Vec<Cell> {
    let mut out: Vec<Cell> = cells
        .iter()
        .map(|inlines| flatten(inlines, addresses))
        .collect();
    out.resize_with(columns, Cell::default);
    out
}

/// The role of a code block with this info string.
fn code_role(info: Option<&str>, closed: bool) -> Role {
    if closed && info.is_some_and(is_diagram) {
        Role::Diagram
    } else {
        Role::CodeBlock
    }
}

/// A code block's text without the line break that ends its last line, which would draw as an
/// empty line.
fn without_final_break(text: &str) -> &str {
    let text = text.strip_suffix('\n').unwrap_or(text);
    text.strip_suffix('\r').unwrap_or(text)
}

const CHECKED: &str = "\u{2611}";
const UNCHECKED: &str = "\u{2610}";
/// How long both are.
const BOX_BYTES: usize = CHECKED.len();

/// The marker of a list's item number `index`: `•`, or its number. A task has a box in place of
/// the bullet, or after the number, ticked when it is done.
fn marker(ordered: Option<u64>, index: usize, task: Option<bool>) -> String {
    let task = task.map(|checked| if checked { CHECKED } else { UNCHECKED });
    match (ordered, task) {
        (Some(start), Some(task)) => format!("{}. {task}", start + index as u64),
        (Some(start), None) => format!("{}.", start + index as u64),
        (None, task) => task.unwrap_or("•").to_string(),
    }
}

/// The marker of a list item with this `number`, if its list is numbered, and task box.
#[must_use]
pub fn item_marker(number: Option<u64>, task: Option<bool>) -> String {
    marker(number, 0, task)
}

/// What is shown for an image.
#[must_use]
pub fn image_text(alt: &str) -> String {
    if alt.is_empty() {
        "[image]".to_owned()
    } else {
        format!("[image: {alt}]")
    }
}

/// A link definition that shows nothing, with a title so that the next line is no part of it. No document has a link
/// with this label.
const DEFINITION: &str = "[\u{e000}]: x 'x'\n";

/// The table that `piece` of `text` is.
#[must_use]
pub fn table_of(text: &str, piece: &Piece, definitions: &Definitions) -> Option<Table> {
    let table = |source: &str| match item_of(source, definitions)? {
        Item::Table(table) => Some(Table {
            depth: piece.levels.len() as u32,
            quotes: Quotes::of(&piece.levels),
            source: piece.content,
            ..table
        }),
        Item::Row(_) => None,
    };
    let source = Grid::of(text, piece)?.source(text);
    // Right below a definition, `2. a | b` can be a header. By itself it is an item.
    table(&source).or_else(|| table(&[DEFINITION, &source].concat()))
}

/// The row that `piece` of `text`, a paragraph or heading, is by itself, without the quotes and items around it.
#[must_use]
pub fn row_of(text: &str, piece: &Piece, definitions: &Definitions) -> Option<Row> {
    match item_of(&piece.unprefixed(text), definitions)? {
        Item::Row(row) => Some(row),
        Item::Table(_) => None,
    }
}

/// The first item of `source`, with the definitions of its document.
fn item_of(source: &str, definitions: &Definitions) -> Option<Item> {
    let mut source = Cow::Borrowed(source);
    if source.contains('[') {
        let source = source.to_mut();
        source.push_str("\n\n");
        source.push_str(&definitions.to_markdown());
    }
    items(&parse(&source)).into_iter().next()
}

/// Draws a list item's marker. It starts the item's first row when that row is running text;
/// before code, a table, a rule or a formula, it gets a row of its own, so it never becomes part of them.
/// Returns the row.
fn mark_item<'a>(
    out: &'a mut Vec<Item>,
    first: usize,
    depth: u32,
    source: ByteRange,
    marker: &str,
) -> Option<&'a mut Row> {
    let is_text = matches!(
        out.get(first),
        Some(Item::Row(row)) if matches!(row.role, Role::Heading(_) | Role::Paragraph)
    );
    if !is_text {
        out.insert(
            first,
            Item::Row(Row {
                role: Role::Paragraph,
                depth,
                quotes: Quotes::default(),
                text: marker.to_string(),
                spans: Vec::new(),
                images: Vec::new(),
                math: Vec::new(),
                links: Vec::new(),
                name: None,
                source,
                boxes: Vec::new(),
                language: None,
                tag: None,
            }),
        );
    }
    let Some(Item::Row(row)) = out.get_mut(first) else {
        return None;
    };
    if is_text {
        prefix_marker(row, marker);
    }
    Some(row)
}

/// Adds the box of `task`, which ends the marker of `len` bytes that `row` starts with.
fn add_box(row: Option<&mut Row>, task: Option<Task>, len: usize) {
    if let (Some(row), Some(task)) = (row, task) {
        let start = (len - BOX_BYTES) as u32;
        row.boxes.push(TaskBox {
            at: ByteRange::new(start, len as u32),
            source: task.range,
        });
    }
}

/// Prepends a list marker and a space to a row's text, shifting what is in it.
fn prefix_marker(row: &mut Row, marker: &str) {
    let shift = (marker.len() + 1) as u32; // the marker plus its space
    if matches!(row.role, Role::Heading(_)) && row.name.is_none() {
        row.name = Some(row.text.clone());
    }
    row.text.insert_str(0, marker);
    row.text.insert(marker.len(), ' ');
    let spans = row.spans.iter_mut().map(|span| &mut span.range);
    let boxes = row.boxes.iter_mut().map(|task| &mut task.at);
    let images = row.images.iter_mut().map(|image| &mut image.range);
    let math = row.math.iter_mut().map(|math| &mut math.range);
    let links = row.links.iter_mut().map(|link| &mut link.range);
    for range in spans.chain(boxes).chain(images).chain(math).chain(links) {
        range.start += shift;
        range.end += shift;
    }
}

#[cfg(test)]
mod tests;
