//! Draws the page of Edit mode as Read mode draws the document, with a field for each piece.

use std::borrow::Cow;

use nagira_core::BlockId;
use nagira_markdown::{Cell, Level, Piece, PieceKind, Place};
use nagira_render::{Field, Role, Row, Style, Table, field, item_marker, row_of, table_of};
use rune::tok::{self, TextStyle};
use rune::{
    El, GrowthSpec, TextEdit, TextHighlight, Tx, col, edit_access_opt, el, row, text, text_input,
};

use super::cells::place_of;
use super::input::with_input;
use super::mouse::Under;
use super::{Page, Slot, Where, edit_of};
use crate::State;
use crate::colors::PageText;
use crate::style::{BORDER_WIDTH, body_font, code_font, font, selection_fill};
use crate::view::formulas::FEWEST_PIXELS;
use crate::view::items::{
    CARD_RADIUS, CODE_PAD_X, CODE_PAD_Y, CellSlot, INDENT, cell_el, cell_font, code_card, in_grid,
    row_el, rune_decorations, rune_spans, table_grid,
};
use crate::view::pictures::Pictures;
use crate::view::{ESTIMATED_ITEM_HEIGHT, ITEM_GAP, PAGE_PAD_Y};

/// The key of the page.
pub(crate) const PAGE_KEY: &str = "page";

/// The key of the space below the last block.
const END_KEY: &str = "page-end";

/// Colors and size of what is drawn.
#[derive(Clone, Copy)]
struct Look {
    t: tok::Theme,
    link: rune::Color,
    /// The background of code in a line of text. In a table it is another one, as that has the color of a card.
    code: rune::Color,
    scale: f32,
    /// How wide the text of the page is, in points.
    width: f32,
}

/// The page. Only the rows near the viewport are built, as in Read mode.
pub(crate) fn page_el(
    s: &State,
    page: &Page,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
    width: f32,
) -> El {
    let look = Look {
        t: *t,
        link,
        code: t.card,
        scale,
        width,
    };
    // Before any row is built, so that its colors come with the key, also while other blocks are left.
    if let Where::Piece(at) | Where::Language(at) = page.active.place {
        s.colors.read_piece(page_text(s, page), at);
    }
    let count = page.row_count(text_of(s));
    let rows = col()
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows_version((
            s.page_count,
            page.revision,
            scale.to_bits(),
            s.images.revision,
            width.to_bits(),
        ))
        .virtual_rows(
            count,
            ESTIMATED_ITEM_HEIGHT * scale,
            move |s: &State, i| Cow::Owned(key_of_row(s, i)),
            move |s: &State, i| page_row(s, i, &look),
        );
    let end = el()
        .key(END_KEY)
        .w_full()
        .grow(1.0)
        .min_h(PAGE_PAD_Y)
        .data(Under::End);
    col()
        .key(PAGE_KEY)
        .w_full()
        .grow(1.0)
        .child(rows)
        .child(end)
}

/// The key of the field with the text of the block with this id.
pub(crate) fn field_key(id: BlockId) -> String {
    format!("field-{id}")
}

fn text_of(s: &State) -> &str {
    s.doc.as_ref().map_or("", |doc| doc.text())
}

/// The text and pieces of `page`, for the colors of its code.
fn page_text<'a>(s: &'a State, page: &'a Page) -> PageText<'a> {
    PageText {
        version: (s.page_count, page.revision),
        text: text_of(s),
        pieces: &page.split.pieces,
    }
}

impl State {
    /// The key of the row of the page with this id. Another page or a zoom measures the rows again.
    pub(crate) fn page_row_key(&self, id: BlockId) -> String {
        format!("{}-{}-{id}", self.page_count, self.font_scale().to_bits())
    }
}

fn key_of_row(s: &State, index: usize) -> String {
    let id = s.page.as_ref().map(|page| {
        let slot = page.slot(text_of(s), index);
        page.id_of(slot)
    });
    s.page_row_key(id.unwrap_or_default())
}

fn page_row(s: &State, index: usize, look: &Look) -> El {
    let Some(page) = &s.page else {
        return el();
    };
    let text = text_of(s);
    match page.slot(text, index) {
        Slot::Piece(piece) => {
            let gap = if page.goes_on(piece) { 0.0 } else { ITEM_GAP };
            let id = page.ids[piece];
            let drawn = Drawn {
                pictures: Pictures {
                    s,
                    scale: look.scale,
                    width: look.width,
                    // Edit mode shows the source of a formula.
                    pixels: FEWEST_PIXELS,
                    at: (index, None),
                    are_links_followed: false,
                },
                page,
                text,
                index: piece,
                piece: &page.split.pieces[piece],
                id,
                look,
            };
            el().w_full().pb(gap).child(drawn.selectable_el())
        }
        Slot::Row => {
            let depth = page.row_depth(text);
            let field = active_el(page, body_font(look.scale), look).w_full();
            el().w_full()
                .pb(ITEM_GAP)
                .pl(depth as f32 * INDENT)
                .child(field)
        }
    }
}

/// A field of the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Target {
    pub(crate) id: BlockId,
    pub(crate) part: Part,
}

/// What a field shows of a block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    /// Its text, or the line of the fence of code, while that has the caret.
    Text,
    /// The code below the line of its fence, which has the caret and so a field of its own.
    BelowFence,
    /// A cell of a table.
    Cell { row: usize, column: usize },
}

impl Target {
    /// The field with this key.
    pub(super) fn of_key(key: &str) -> Option<Self> {
        let mut parts = key.split('-');
        let (kind, id) = (parts.next()?, parts.next()?.parse().ok()?);
        let mut number = || parts.next()?.parse().ok();
        let part = match kind {
            "field" => Part::Text,
            "code" => Part::BelowFence,
            "cell" => Part::Cell {
                row: number()?,
                column: number()?,
            },
            _ => return None,
        };
        Some(Self { id, part })
    }

    pub(crate) fn key(self) -> String {
        match self.part {
            Part::Text => field_key(self.id),
            Part::BelowFence => format!("code-{}", self.id),
            Part::Cell { row, column } => format!("cell-{}-{row}-{column}", self.id),
        }
    }
}

/// A piece being drawn.
struct Drawn<'a> {
    pictures: Pictures<'a>,
    page: &'a Page,
    text: &'a str,
    index: usize,
    piece: &'a Piece,
    id: BlockId,
    look: &'a Look,
}

impl Drawn<'_> {
    /// The piece. `images` is what it shows if that is images alone.
    fn piece_el(&self, images: Option<El>) -> El {
        let Look { t, link, scale, .. } = *self.look;
        let depth = self.piece.levels.len() as u32;
        let indent = depth as f32 * INDENT;
        let marker = self.marker();
        let block = match self.piece.kind {
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty | PieceKind::Cell => {
                let field = images.unwrap_or_else(|| self.field(self.font()));
                let line = match marker {
                    Some(marker) => row().w_full().child(marker).child(field.grow(1.0).shrink()),
                    None => field,
                };
                return el().w_full().pl(indent).child(line);
            }
            PieceKind::Source => el().w_full().pl(indent).child(self.field(self.font())),
            PieceKind::Code(_) | PieceKind::Html => el().w_full().pl(indent).child(self.code()),
            PieceKind::Rule => row_el(&rule(depth), &t, link, scale, &self.pictures.s.colors),
            PieceKind::Table => {
                let table = table_of(self.text, self.piece, &self.page.split.definitions);
                table.map_or_else(el, |table| self.table(&table))
            }
        };
        match marker {
            // As in Read mode, the marker is above what is not running text.
            Some(marker) => col()
                .w_full()
                .gap(ITEM_GAP)
                .child(el().w_full().pl(indent).child(marker))
                .child(block),
            None => block,
        }
    }

    /// The piece, with a tint over it if it is selected and has no text to show that on. The tint has
    /// its place in any case, so that the field stays the same one.
    fn selectable_el(&self) -> El {
        let images = self.images();
        let is_table = self.piece.kind == PieceKind::Table;
        let has_no_text = images.is_some() || is_table || self.piece.kind == PieceKind::Rule;
        let is_selected = self.page.is_whole_selected(self.text, self.index);
        let edge = Some(0.0);
        let tint = el().fill(selection_fill(&self.look.t));
        let tint = match (is_selected, has_no_text) {
            (false, _) => el(),
            (true, true) => tint.pin(edge, edge, edge, edge),
            // Without anything in it, a block shows a mark about as wide as a letter.
            (true, false) => {
                let left = self.piece.levels.len() as f32 * INDENT;
                tint.absolute(left, 0.0)
                    .w(self.font().size / 2.0)
                    .h(self.font().size * LINE_HEIGHT)
            }
        };
        let block = el().w_full().child(self.piece_el(images)).child(tint);
        let has_cells = self.page.has_cells(self.text, self.index);
        if has_no_text && !has_cells {
            block.data(Under::Block(self.id))
        } else {
            block
        }
    }

    fn font(&self) -> TextStyle {
        let scale = self.look.scale;
        match self.piece.kind {
            PieceKind::Heading(level) => font(Role::Heading(level), scale),
            PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => code_font(scale),
            _ => body_font(scale),
        }
    }

    /// The bullets, numbers and boxes of the items that start here.
    fn marker(&self) -> Option<El> {
        let mut shown = String::new();
        let mut is_task = false;
        for level in &self.piece.levels {
            if let Level::Item(item) = level
                && item.starts
            {
                if !shown.is_empty() {
                    shown.push(' ');
                }
                shown.push_str(&item_marker(item.number, item.task));
                is_task |= item.task.is_some();
            }
        }
        if shown.is_empty() {
            return None;
        }
        let style = self.font();
        let style = if matches!(self.piece.kind, PieceKind::Code(_) | PieceKind::Html) {
            body_font(self.look.scale)
        } else {
            style
        };
        let marker = text(shown)
            .font(style)
            .color(self.look.t.text)
            .pr(style.size * SPACE_WIDTH)
            // So the mouse finds the text of the item there.
            .unselectable();
        let id = self.id;
        Some(if is_task {
            marker.key(format!("box-{id}")).data(Under::Box(id))
        } else {
            marker
        })
    }

    /// The field of the piece: the one with the caret, or one that takes the caret when it is clicked.
    /// Code has its colors.
    fn field(&self, style: TextStyle) -> El {
        let drawn = if self.page.active.place == Where::Piece(self.index) {
            active_el(self.page, style, self.look)
        } else {
            let field = field(self.text, self.piece, &self.page.split.definitions);
            let start = self.piece.content.start;
            let selected = self.page.selected_in(start, field.text.len());
            let target = self.page.target(self.index);
            passive_el(&field, selected, target, style, self.look)
        };
        let s = self.pictures.s;
        s.colors
            .paint_piece(drawn, page_text(s, self.page), self.index, &self.look.t)
            .w_full()
    }

    /// The table, with a field for each cell that has text or can get some.
    fn table(&self, table: &Table) -> El {
        let Look { t, link, .. } = *self.look;
        let grid = self.page.grid(self.text, self.index);
        let grid = grid.filter(|_| self.page.has_cells(self.text, self.index));
        let cells = table_grid(
            table,
            &t,
            self.pictures,
            |cell, slot, alignment, pictures| {
                let own = grid
                    .as_ref()
                    .and_then(|grid| grid.cell(slot.row, slot.column));
                let is_field =
                    |own: &Cell| self.is_active(*own) || self.page.has_cell_text(self.text, *own);
                match own.filter(is_field) {
                    Some(own) => in_grid(self.cell(own, slot), slot, alignment, &t),
                    None => cell_el(cell, slot, alignment, &t, link, pictures).inert(),
                }
            },
        );
        el().w_full()
            .key(self.page.target(self.index).key())
            .child(cells)
    }

    /// Whether a cell has the caret.
    fn is_active(&self, cell: Cell) -> bool {
        self.page.active.place == Where::Cell(place_of(self.index, cell))
    }

    /// The field of a cell.
    fn cell(&self, cell: Cell, slot: CellSlot) -> El {
        let style = cell_font(slot, self.look.scale);
        let t = &self.look.t;
        let look = &Look {
            code: if slot.header { t.card } else { t.bg },
            ..*self.look
        };
        if self.is_active(cell) {
            let target = place_of(self.index, cell).target(self.id);
            let follow = move |s: &mut State, [left, ..]: [f32; 4], tx: &mut Tx| {
                // It changes nothing that is drawn.
                tx.live_only();
                if let Some(page) = &mut s.page {
                    page.follow_cell(target, left);
                }
            };
            return active_el(self.page, style, look).on_layout_tx(follow);
        }
        let field = self.page.field_of_cell(self.text, cell);
        let selected = self
            .page
            .selected_in(cell.content.start, field.text.len())
            // The tint over the table shows it.
            .filter(|_| !self.page.is_whole_selected(self.text, self.index));
        passive_el(
            &field,
            selected,
            place_of(self.index, cell).target(self.id),
            style,
            look,
        )
    }

    /// Code in its card. A block that was cut has one card over its pieces.
    fn code(&self) -> El {
        let style = self.font();
        let card = card(self.piece.place, &self.look.t);
        if self.page.active.place != Where::Language(self.index) {
            return card.child(self.field(style));
        }
        let line = active_el(self.page, style, self.look).w_full();
        if self.piece.content.is_empty() {
            return card.child(line);
        }
        card.child(col().w_full().child(line).child(self.field(style)))
    }

    /// The images of a paragraph or heading that has nothing else, once one of them can be shown. They look as in Read
    /// mode.
    fn images(&self) -> Option<El> {
        let is_text = matches!(
            self.piece.kind,
            PieceKind::Paragraph | PieceKind::Heading(_)
        );
        if !is_text || self.page.has_field(self.text, self.index) {
            return None;
        }
        let row = row_of(self.text, self.piece, &self.page.split.definitions)?;
        let Look { t, link, scale, .. } = *self.look;
        let indent = self.piece.levels.len() as f32 * INDENT;
        let pictures = self.pictures.within(self.pictures.width - indent);
        let colors = &pictures.s.colors;
        let drawn = || pictures.in_row(&row, row_el(&row, &t, link, scale, colors));
        pictures
            .has_any(&row.images)
            .then(|| self.without_field(drawn()))
    }

    /// What has no field. The caret goes below it.
    fn without_field(&self, drawn: El) -> El {
        el().w_full()
            .key(self.page.target(self.index).key())
            .child(drawn.inert())
    }
}

/// The background of selected text.
fn highlight(range: std::ops::Range<usize>, look: &Look) -> TextHighlight {
    TextHighlight::new(range, selection_fill(&look.t))
        .pad(0.0)
        .radius(0.0)
}

/// The height of a line, as a part of the font size.
const LINE_HEIGHT: f32 = 1.4;

/// The width of a space, as a part of the font size.
const SPACE_WIDTH: f32 = 0.27;

fn rule(depth: u32) -> Row {
    Row {
        role: Role::ThematicBreak,
        depth,
        text: String::new(),
        spans: Vec::new(),
        images: Vec::new(),
        math: Vec::new(),
        links: Vec::new(),
        name: None,
        source: nagira_core::ByteRange::default(),
        boxes: Vec::new(),
        language: None,
    }
}

/// The card of a code block, or the part of it around one piece.
fn card(place: Place, t: &tok::Theme) -> El {
    if place == Place::Only {
        return code_card(t);
    }
    let end = |is_end: bool, size: f32| if is_end { size } else { 0.0 };
    let (top, bottom) = (place == Place::First, place == Place::Last);
    let (above, below) = (end(top, CARD_RADIUS), end(bottom, CARD_RADIUS));
    let line = [
        end(top, BORDER_WIDTH),
        BORDER_WIDTH,
        end(bottom, BORDER_WIDTH),
        BORDER_WIDTH,
    ];
    el().role("code")
        .w_full()
        .fill(t.card)
        .border_sides(line, t.card_border)
        .corners([above, above, below, below])
        .px(CODE_PAD_X)
        .pt(end(top, CODE_PAD_Y))
        .pb(end(bottom, CODE_PAD_Y))
}

/// The field with the caret.
fn active_el(page: &Page, style: TextStyle, look: &Look) -> El {
    let active = &page.active;
    let id = active.id;
    let selected = page.selected_in_active();
    with_input(field_el(&active.edit, &active.field, style, look))
        .text_highlights(selected.map(|range| highlight(range, look)))
        .key(page.active_key())
        .on_edit_opt(edit_access_opt(move |s: &mut State| {
            s.on_page(Page::follow_composition);
            s.page.as_mut().and_then(|page| page.edit_mut(id))
        }))
}

/// A field that takes the caret when it is clicked.
fn passive_el(
    field: &Field,
    selected: Option<std::ops::Range<usize>>,
    target: Target,
    style: TextStyle,
    look: &Look,
) -> El {
    field_el(&edit_of(field), field, style, look)
        .text_highlights(selected.map(|range| highlight(range, look)))
        .key(target.key())
        .read_only(true)
        // Without this, Rune passes over a field that is bound to no state.
        .focusable(true)
}

fn field_el(edit: &TextEdit, field: &Field, style: TextStyle, look: &Look) -> El {
    let mut spans = rune_spans(&field.spans, look.link);
    for (span, own) in spans.iter_mut().zip(&field.spans) {
        if own.style == Style::Code {
            span.bg = Some(look.code);
        }
    }
    text_input(edit, style)
        .color(look.t.text)
        .spans(spans)
        .text_decorations(rune_decorations(&field.spans))
        .selection_color(selection_fill(&look.t))
}
