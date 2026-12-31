//! One display item of the rendered page: a row, a code card, a diagram, a formula or a table.

use crate::colors::Colors;
use crate::links::with_links;
use crate::math::Around;
use crate::style::{
    BORDER_WIDTH, body_font, code_font, font, selection_fill, table_head_font, text_color,
};
use crate::view::ITEM_GAP;
use crate::view::code_head::with_head_of;
use crate::view::diagrams::diagram_el;
use crate::view::formulas::{self, Inks};
use crate::view::pictures::Pictures;
use crate::view::quotes::bars;
use nagira_core::ByteRange;
use nagira_render::{Cell, Code, ColumnAlign, Item, Language, Role, Row, Span, Style, Table};
use rune::el::{Align, GridTrack};
use rune::tok::{self};
use rune::{El, SpanBox, col, el, text};

/// Paints one display item.
pub(crate) fn item_el(
    item: &Item,
    t: &tok::Theme,
    link: rune::Color,
    pictures: Pictures<'_>,
) -> El {
    let drawn = drawn_el(item, t, link, pictures);
    let quotes = item.quotes();
    if quotes.is_empty() {
        return drawn;
    }
    // The gap below the row is not in it. A column, so that text is as wide as the page at most.
    col()
        .w_full()
        .child(drawn)
        .children(bars(quotes, 0.0, -ITEM_GAP, t))
}

fn drawn_el(item: &Item, t: &tok::Theme, link: rune::Color, pictures: Pictures<'_>) -> El {
    match item {
        Item::Row(row) if row.role == Role::Diagram => diagram_el(row, t, pictures),
        Item::Row(row) => {
            if let Some(math) = formulas::alone(row) {
                let with_head = |card| with_head_of(card, row, t, pictures);
                return formulas::alone_el(row, math, t, pictures, with_head);
            }
            if row.role == Role::CodeBlock {
                return indented(code_el(row, t, pictures), row);
            }
            let drawn = row_el(row, t, link, pictures.scale);
            let drawn = pictures.in_row(row, formulas::in_row(row, drawn, t, link, pictures));
            if pictures.are_links_followed {
                with_links(pictures.s, pictures.at, &row.links, &row.boxes, drawn)
            } else {
                drawn
            }
        }
        Item::Table(table) => table_el(table, t, link, pictures),
    }
}

/// Paints one display row that is no code, with the alt texts of its images.
pub(crate) fn row_el(row: &Row, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    match row.role {
        Role::ThematicBreak => indented(el().w_full().h(1.0).fill(t.separator), row),
        _ => text(row.text.as_str())
            .font(font(row.role, scale))
            .color(text_color(!row.quotes.is_empty(), t))
            .wrap()
            .selectable(true)
            .spans(rune_spans(&row.spans, link))
            .span_boxes(rune_code_boxes(&row.spans, t))
            .text_decorations(rune_decorations(&row.spans))
            .selection_color(selection_fill(t))
            .pl(row.depth as f32 * INDENT),
    }
}

/// Paints the code of a row in a bordered card, with the line of its language above it. The text wraps inside it, in the
/// colors of its language. The caller indents it.
pub(crate) fn code_el(row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let drawn = text(row.text.as_str())
        .w_full()
        .font(code_font(pictures.scale))
        .color(t.text)
        .wrap()
        .selectable(true)
        .selection_color(selection_fill(t));
    let colors = &pictures.s.colors;
    let card = code_card(t).child(in_colors(drawn, &row.text, row.language, t, colors));
    with_head_of(card, row, t, pictures)
}

/// `drawn`, which shows `code`, in the colors of its language.
pub(crate) fn in_colors(
    drawn: El,
    code: &str,
    language: Option<Language>,
    t: &tok::Theme,
    colors: &Colors,
) -> El {
    let whole = ByteRange::new(0, code.len() as u32);
    let read = language.and_then(|language| Code::of_text(language, code));
    colors.paint(drawn, read.as_ref(), whole, t)
}

/// `drawn`, which is as wide as it can be, with the indent of `row`.
pub(crate) fn indented(drawn: El, row: &Row) -> El {
    let indent = row.depth as f32 * INDENT;
    if indent > 0.0 {
        el().w_full().pl(indent).child(drawn)
    } else {
        drawn
    }
}

/// The bordered card of a code block.
pub(crate) fn code_card(t: &tok::Theme) -> El {
    el().role("code")
        .w_full()
        .fill(t.card)
        .border(BORDER_WIDTH, t.card_border)
        .radius(CARD_RADIUS)
        .clip_rounded(CARD_RADIUS)
        .px(CODE_PAD_X)
        .py(CODE_PAD_Y)
}

/// Paints a table as a grid with shared columns, grid lines and per-column alignment.
pub(crate) fn table_el(
    table: &Table,
    t: &tok::Theme,
    link: rune::Color,
    pictures: Pictures<'_>,
) -> El {
    table_grid(table, t, pictures, |cell, slot, alignment, pictures| {
        cell_el(cell, slot, alignment, t, link, pictures)
    })
}

/// The grid of a table, with each cell as `draw` makes it. That gets the pictures with the room in a cell.
pub(crate) fn table_grid<'a>(
    table: &Table,
    t: &tok::Theme,
    pictures: Pictures<'a>,
    draw: impl Fn(&Cell, CellSlot, ColumnAlign, Pictures<'a>) -> El,
) -> El {
    let columns = table
        .alignments
        .len()
        .max(table.head.len())
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
    let wrapper = el().w_full().pl(table.depth as f32 * INDENT);
    if columns == 0 {
        return wrapper;
    }
    let width = (pictures.width - table.depth as f32 * INDENT).max(0.0);
    let pictures = pictures.within(width / columns as f32 - 2.0 * CELL_PAD_X);
    let rows = table.rows.len() + 1;
    let tracks = vec![GridTrack::auto(); columns];
    let mut grid = el()
        .role("table")
        .grid_columns(&tracks)
        .row_count(rows)
        .column_count(columns)
        .fill(t.card);
    let mut number = 0;
    for row in 0..rows {
        let header = row == 0;
        let cells = if header {
            table.head.as_slice()
        } else {
            table.rows.get(row - 1).map_or(&[][..], Vec::as_slice)
        };
        for (column, cell) in cells.iter().enumerate() {
            let slot = CellSlot {
                column,
                columns,
                row,
                rows,
                header,
                is_quoted: !table.quotes.is_empty(),
            };
            let alignment = table.alignments.get(column).copied().unwrap_or_default();
            let at = (pictures.at.0, Some(number));
            number += 1;
            grid = grid.child(draw(cell, slot, alignment, Pictures { at, ..pictures }));
        }
    }
    // As wide as the page, or as its longest words need it, and then it scrolls.
    let track = GridTrack::minmax(GridTrack::min_content(), GridTrack::fixed(width));
    let frame = el()
        .w_full()
        .radius(CARD_RADIUS)
        .border(BORDER_WIDTH, t.card_border)
        .clip_rounded(CARD_RADIUS)
        .grid_columns(&[track])
        .scroll_x()
        .scroll_margin(CARET_MARGIN);
    wrapper.child(frame.child(grid))
}

/// Where one cell sits in the table grid, for accessible indices and grid lines.
#[derive(Clone, Copy)]
pub(crate) struct CellSlot {
    pub(crate) column: usize,
    pub(crate) columns: usize,
    pub(crate) row: usize,
    pub(crate) rows: usize,
    pub(crate) header: bool,
    pub(crate) is_quoted: bool,
}

impl CellSlot {
    /// The text of the cell, for the formulas in it.
    pub(crate) fn around(self) -> Around {
        Around {
            size: cell_font(self, 1.0).size,
            is_quoted: self.is_quoted,
        }
    }
}

/// Paints one table cell: text aligned inside its grid column, with grid lines.
pub(crate) fn cell_el(
    cell: &Cell,
    slot: CellSlot,
    alignment: ColumnAlign,
    t: &tok::Theme,
    link: rune::Color,
    pictures: Pictures<'_>,
) -> El {
    let drawn = text(cell.text.as_str())
        .role(if slot.header { "columnheader" } else { "cell" })
        .font(cell_font(slot, pictures.scale))
        .color(text_color(slot.is_quoted, t))
        .wrap()
        .spans(rune_spans(&cell.spans, link))
        .span_boxes(rune_code_boxes(&cell.spans, t))
        .text_decorations(rune_decorations(&cell.spans))
        .selectable(true)
        .selection_color(selection_fill(t));
    let drawn = in_grid(drawn, slot, alignment, t);
    let inks = Inks::new(slot.around(), t, link);
    let room = pictures.within(pictures.width.max(LEAST_ROOM * pictures.scale));
    let drawn = formulas::in_text(&cell.text, &cell.math, &cell.spans, drawn, inks, room);
    let drawn = pictures.in_text(&cell.images, drawn);
    if pictures.are_links_followed {
        with_links(pictures.s, pictures.at, &cell.links, &[], drawn)
    } else {
        drawn
    }
}

/// The typography of a cell at a font scale.
pub(crate) fn cell_font(slot: CellSlot, scale: f32) -> tok::TextStyle {
    if slot.header {
        table_head_font(scale)
    } else {
        body_font(scale)
    }
}

/// The text of a cell in its place in the grid.
pub(crate) fn in_grid(cell: El, slot: CellSlot, alignment: ColumnAlign, t: &tok::Theme) -> El {
    // Border sides run top, right, bottom, left; the container draws the outer frame.
    let border = [
        0.0,
        if slot.column + 1 < slot.columns {
            BORDER_WIDTH
        } else {
            0.0
        },
        if slot.row + 1 < slot.rows {
            BORDER_WIDTH
        } else {
            0.0
        },
        0.0,
    ];
    let cell = cell
        .row_index(slot.row + 1)
        .column_index(slot.column + 1)
        .align(rune_align(alignment))
        .px(CELL_PAD_X)
        .py(CELL_PAD_Y)
        .border_sides(border, t.card_border);
    if slot.header { cell.fill(t.bg) } else { cell }
}

/// How much one nesting level indents, in points.
pub(crate) const INDENT: f32 = 20.0;

/// Table cell horizontal padding, in points.
pub(crate) const CELL_PAD_X: f32 = 10.0;

/// How much of a table that scrolls stays in view beside the caret, in points. So one sees the cell, not its end alone.
const CARET_MARGIN: f32 = 48.0;

/// The least room for a formula in a cell, in points. One that fits keeps its size, however many columns there are.
pub(crate) const LEAST_ROOM: f32 = 120.0;

/// Table cell vertical padding, in points.
pub(crate) const CELL_PAD_Y: f32 = 6.0;

/// Code box horizontal padding, in points.
pub(crate) const CODE_PAD_X: f32 = 12.0;

/// Code box vertical padding, in points.
pub(crate) const CODE_PAD_Y: f32 = 10.0;

/// Corner radius shared by the table and code boxes, in points.
pub(crate) const CARD_RADIUS: f32 = 6.0;

/// Inline code chip horizontal padding, in points.
pub(crate) const INLINE_CODE_PAD_X: f32 = 4.0;

/// Inline code chip vertical padding, in points.
pub(crate) const INLINE_CODE_PAD_Y: f32 = 1.0;

/// Inline code chip corner radius, in points.
pub(crate) const INLINE_CODE_RADIUS: f32 = 4.0;

/// Maps a table column's alignment to Rune's horizontal text alignment.
pub(crate) fn rune_align(alignment: ColumnAlign) -> Align {
    match alignment {
        ColumnAlign::Left => Align::Start,
        ColumnAlign::Center => Align::Center,
        ColumnAlign::Right => Align::End,
    }
}

/// Maps the display spans to Rune's decoration spans.
pub(crate) fn rune_spans(spans: &[Span], link: rune::Color) -> Vec<rune::Span> {
    spans
        .iter()
        .map(|span| {
            let mut s = rune::Span::new(span.range.start as usize, span.range.end as usize);
            s = match span.style {
                Style::Strong => s.bold(),
                Style::Emphasis => s.italic(),
                Style::Code => s.mono(),
                Style::Link => s.color(link),
                Style::Strikethrough => s,
            };
            s
        })
        .collect()
}

/// Maps inline code spans to padded, bordered chips matching the code block cards.
pub(crate) fn rune_code_boxes<'a>(
    spans: &'a [Span],
    t: &tok::Theme,
) -> impl Iterator<Item = (std::ops::Range<usize>, SpanBox)> + 'a {
    let chip = SpanBox::new()
        .bg(t.card)
        .border(t.card_border, BORDER_WIDTH)
        .pad_x(INLINE_CODE_PAD_X, INLINE_CODE_PAD_X)
        .pad_y(INLINE_CODE_PAD_Y, INLINE_CODE_PAD_Y)
        .radius(INLINE_CODE_RADIUS);
    spans
        .iter()
        .filter(|span| span.style == Style::Code)
        .map(move |span| (span.range.start as usize..span.range.end as usize, chip))
}

/// Maps strikethrough spans to Rune's text decorations.
pub(crate) fn rune_decorations(spans: &[Span]) -> impl Iterator<Item = rune::TextDecoration> + '_ {
    spans
        .iter()
        .filter(|span| span.style == Style::Strikethrough)
        .map(|span| {
            rune::TextDecoration::new(
                span.range.start as usize..span.range.end as usize,
                rune::DecorationLine::Strikethrough,
            )
        })
}
