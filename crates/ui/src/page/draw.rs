//! Draws the page of Edit mode as Read mode draws the document, with a field for each piece.

use std::borrow::Cow;
use std::convert::identity;

use nagira_core::BlockId;
use nagira_markdown::{Cell, Level, Piece, PieceKind};
use nagira_render::{
    Field, Image, Quotes, Role, Row, Style, Table, field, item_marker, row_of, table_of,
};
use rune::tok::{self, TextStyle};
use rune::{
    Align, El, GrowthSpec, TextEdit, TextHighlight, Tx, col, edit_access_opt, el, row, text,
    text_input,
};

use super::cells::place_of;
use super::float::{owner, show_rows};
use super::formula::drawing::{self, GROUND_MARGIN};
use super::input::with_input;
use super::mouse::Under;
use super::pictures::{Drawings, Showing, edit_of, size_alone};
use super::{Page, Slot, Where};
use crate::State;
use crate::colors::PageText;
use crate::math::Around;
use crate::style::{body_font, code_font, font, selection_fill, text_color};
use crate::view::formulas::{Inks, PAD_Y};
use crate::view::items::{
    CellSlot, INDENT, LEAST_ROOM, cell_el, cell_font, in_grid, row_el, rune_decorations,
    rune_spans, table_grid,
};
use crate::view::pictures::Pictures;
use crate::view::quotes::{BAR_GAP, bars};
use crate::view::{ESTIMATED_ITEM_HEIGHT, ITEM_GAP, PAGE_PAD_Y};

/// The key of the page.
pub(crate) const PAGE_KEY: &str = "page";

/// The key of the space below the last block.
const END_KEY: &str = "page-end";

/// Colors and size of what is drawn.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) t: tok::Theme,
    /// The color of the text.
    ink: rune::Color,
    pub(super) link: rune::Color,
    /// The background of code in a line of text. In a table it is another one, as that has the color of a card.
    code: rune::Color,
    pub(super) scale: f32,
    /// How wide the text of the page is, in points.
    width: f32,
    /// How many pixels a formula gets for a point.
    pixels: f32,
}

/// The page. Only the rows near the viewport are built, as in Read mode.
pub(crate) fn page_el(
    s: &State,
    page: &Page,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
    width: f32,
    pixels: f32,
) -> El {
    s.formulas.page_is_built();
    let look = Look {
        t: *t,
        ink: t.text,
        link,
        code: t.card,
        scale,
        width,
        pixels,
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
            s.formulas.revision,
            s.diagrams.revision,
            width.to_bits(),
            pixels.to_bits(),
        ))
        .virtual_rows(
            count,
            ESTIMATED_ITEM_HEIGHT * scale,
            move |s: &State, i| Cow::Owned(key_of_row(s, i)),
            move |s: &State, i| page_row(s, i, &look),
        )
        .on_visible_rows(show_rows);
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
    s.diagrams.row_built();
    let text = text_of(s);
    let slot = page.slot(text, index);
    let quotes = page.quotes_of(text, slot);
    match slot {
        Slot::Piece(piece) => {
            let gap = if page.goes_on(piece) { 0.0 } else { ITEM_GAP };
            let id = page.ids[piece];
            let kind = page.split.pieces[piece].kind;
            // Code has a card and colors of its own.
            let is_code = matches!(kind, PieceKind::Code(_) | PieceKind::Html);
            let look = &look.inked(!is_code && !quotes.is_empty());
            let drawn = Drawn {
                pictures: Pictures {
                    s,
                    scale: look.scale,
                    width: look.width,
                    pixels: look.pixels,
                    at: (index, None),
                    are_links_followed: false,
                },
                page,
                text,
                index: piece,
                piece: &page.split.pieces[piece],
                id,
                quotes,
                look,
            };
            let is_drawing = page.shows_drawing(text, piece);
            // The bars are over the indent of the drawing, and a press there is one on the block. Below it they are not.
            let indent = (is_drawing && !quotes.is_empty()).then(|| {
                el().pin(Some(0.0), Some(0.0), None, Some(gap))
                    .w(quotes.depth() as f32 * INDENT - BAR_GAP)
                    .data(Under::Block(id))
                    .a11y_hidden()
            });
            let row = el()
                .w_full()
                .pb(gap)
                .child(drawn.selectable_el())
                .children(bars(quotes, gap, 0.0, &look.t))
                .children(indent);
            if page.is_open_in(piece) && !is_drawing {
                owner(row)
            } else {
                row
            }
        }
        Slot::Row => {
            // Right behind its bar, also where an item is around the quote.
            let depth = page.row_depth(text).max(quotes.depth() as usize);
            let look = &look.inked(!quotes.is_empty());
            let pictures = Pictures {
                s,
                scale: look.scale,
                width: look.width,
                pixels: look.pixels,
                at: (index, None),
                are_links_followed: false,
            };
            let field = active_el(
                page,
                text,
                body_font(look.scale),
                look,
                pictures,
                El::w_full,
            );
            let row = el()
                .w_full()
                .pb(ITEM_GAP)
                .pl(depth as f32 * INDENT)
                .child(field)
                .children(bars(quotes, ITEM_GAP, 0.0, &look.t));
            if page.is_formula_open() {
                owner(row)
            } else {
                row
            }
        }
    }
}

impl Look {
    /// The same with the color of text that is in a quote, or not.
    fn inked(self, is_quoted: bool) -> Self {
        Self {
            ink: text_color(is_quoted, &self.t),
            ..self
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
    /// The text of the box of a diagram that is selected.
    Diagram,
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
            "part" => Part::Diagram,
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
            Part::Diagram => format!("part-{}", self.id),
            Part::Cell { row, column } => format!("cell-{}-{row}-{column}", self.id),
        }
    }
}

/// A piece being drawn.
pub(super) struct Drawn<'a> {
    pub(super) pictures: Pictures<'a>,
    pub(super) page: &'a Page,
    pub(super) text: &'a str,
    pub(super) index: usize,
    pub(super) piece: &'a Piece,
    pub(super) id: BlockId,
    pub(super) quotes: Quotes,
    pub(super) look: &'a Look,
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
                let field = images.unwrap_or_else(|| self.field());
                let line = match marker {
                    Some(marker) => row().w_full().child(marker).child(field.grow(1.0).shrink()),
                    None => field,
                };
                return el().w_full().pl(indent).child(line);
            }
            PieceKind::Source => el().w_full().pl(indent).child(self.field()),
            _ if self.page.shows_drawing(self.text, self.index) => self.block(),
            PieceKind::Code(_) | PieceKind::Html => el().w_full().pl(indent).child(self.code()),
            PieceKind::Rule => row_el(&rule(depth), &t, link, scale),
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
        let has_no_text = images.is_some()
            || matches!(self.piece.kind, PieceKind::Table | PieceKind::Rule)
            || self.page.shows_drawing(self.text, self.index);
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

    pub(super) fn font(&self) -> TextStyle {
        self.font_at(self.look.scale)
    }

    fn font_at(&self, scale: f32) -> TextStyle {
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
            // That of code is gray too.
            .color(text_color(!self.quotes.is_empty(), &self.look.t))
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

    /// The field of the piece: the one with the caret, or one that takes the caret when it is clicked. Code has its colors.
    pub(super) fn field(&self) -> El {
        let style = self.font();
        let indent = self.piece.levels.len() as f32 * INDENT;
        let pictures = self.pictures.within(self.pictures.width - indent);
        let s = self.pictures.s;
        let paint = |field: El| {
            let of = page_text(s, self.page);
            s.colors.paint_piece(field, of, self.index, &self.look.t)
        };
        if self.page.active.place == Where::Piece(self.index) {
            let active = &self.page.active;
            let is_drawn = active.showing == [Showing::Drawn];
            let size = self.size_alone(&active.field).filter(|_| is_drawn);
            return alone_in(pictures, size, |pictures, fit| {
                let (page, look) = (self.page, self.look);
                paint(active_el(page, self.text, style, look, pictures, fit))
            });
        }
        let field = field(self.text, self.piece, &self.page.split.definitions);
        let size = self.size_alone(&field);
        let start = self.piece.content.start;
        let selected = self.page.selected_in(start, field.text.len());
        let target = self.page.target(self.index);
        alone_in(pictures, size, |pictures, fit| {
            paint(fit(passive_el(
                &field,
                selected,
                target,
                (style, self.around()),
                self.look,
                pictures,
            )))
        })
    }

    /// The text of the piece, for the formulas in it.
    fn around(&self) -> Around {
        Around {
            size: self.font_at(1.0).size,
            is_quoted: !self.quotes.is_empty(),
        }
    }

    /// How large the picture of the formula is that is all of this paragraph, whose field is `field`.
    fn size_alone(&self, field: &Field) -> Option<[f32; 2]> {
        let is_paragraph = self.piece.kind == PieceKind::Paragraph;
        let formulas = &self.pictures.s.formulas;
        let size = is_paragraph.then(|| size_alone(field, self.around(), formulas));
        size.flatten()
            .map(|size| size.map(|side| side * self.look.scale))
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
                    Some(own) => in_grid(self.cell(own, slot, pictures), slot, alignment, &t),
                    // A screen reader gets nothing of what is inert, so only its text cannot be selected.
                    None => cell_el(cell, slot, alignment, &t, link, pictures).selectable(false),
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
    fn cell(&self, cell: Cell, slot: CellSlot, pictures: Pictures<'_>) -> El {
        let pictures = pictures.within(pictures.width.max(LEAST_ROOM * pictures.scale));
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
            return active_el(self.page, self.text, style, look, pictures, identity)
                .on_layout_tx(follow);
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
            (style, slot.around()),
            look,
            pictures,
        )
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
        let row = Row {
            quotes: self.quotes,
            ..row
        };
        let Look { t, link, scale, .. } = *self.look;
        let indent = self.piece.levels.len() as f32 * INDENT;
        let pictures = self.pictures.within(self.pictures.width - indent);
        let drawn = || pictures.in_row(&row, row_el(&row, &t, link, scale));
        pictures
            .has_any(&row.images)
            .then(|| self.without_field(&row.images, drawn()))
    }

    /// Images without a field. The caret goes below them. A screen reader gets nothing of what is inert, so it has their
    /// alt texts from what is around it.
    fn without_field(&self, images: &[Image], drawn: El) -> El {
        let alts: Vec<_> = images.iter().map(|image| image.alt.as_str()).collect();
        el().w_full()
            .key(self.page.target(self.index).key())
            .role("figure")
            .label(alts.join(" "))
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
        quotes: Quotes::default(),
        text: String::new(),
        spans: Vec::new(),
        images: Vec::new(),
        math: Vec::new(),
        links: Vec::new(),
        name: None,
        source: nagira_core::ByteRange::default(),
        boxes: Vec::new(),
        language: None,
        tag: None,
    }
}

/// The field that `draw` makes, which gives it its width with the function that it gets. If it is a formula alone, whose picture has this `size`, that is centred, in a place as high
/// as in Read mode. One without room scrolls sideways.
fn alone_in(
    pictures: Pictures<'_>,
    size: Option<[f32; 2]>,
    draw: impl FnOnce(Pictures<'_>, &dyn Fn(El) -> El) -> El,
) -> El {
    let Some([width, height]) = size else {
        return draw(pictures, &El::w_full);
    };
    let place = |height: f32| row().min_h(height + 2.0 * PAD_Y).items_center();
    if width <= pictures.width {
        let fit = |field: El| field.w_full().align(Align::Center);
        let field = draw(pictures.within(f32::INFINITY), &fit);
        return place(height).w_full().child(field);
    }
    let fit = |field: El| field.w(width + CARET_ROOM);
    let field = draw(pictures.within(f32::INFINITY), &fit);
    // What scrolls is cut off at the edges of its place. So that reaches as far as the ground of an open formula, and the
    // caret stops where it did without. A caret can be taller than the formula, the more the larger the text is.
    let reach = GROUND_MARGIN * (1.0 + pictures.scale);
    let place = place(height + 2.0 * reach)
        .px(GROUND_MARGIN)
        .py(reach)
        .mx(-GROUND_MARGIN)
        .my(-reach);
    col()
        .w_full()
        .child(place.scroll_x().scroll_margin(GROUND_MARGIN).child(field))
}

/// The room for the caret behind a formula, in points.
const CARET_ROOM: f32 = 4.0;

/// The field with the caret. `fit` gives it its width.
pub(super) fn active_el(
    page: &Page,
    text: &str,
    style: TextStyle,
    look: &Look,
    pictures: Pictures<'_>,
    fit: impl Fn(El) -> El,
) -> El {
    let active = &page.active;
    let inks = inks(page.around_active(), look);
    // It shows what was there when the field changed. The rest is asked for, and comes into the field when it arrives.
    let (drawings, _) = Drawings::ask(&active.field, Some(&active.showing), inks, pictures);
    let id = active.id;
    let open = page.open_range();
    let em = open.as_ref().and_then(|(index, _)| drawings.em_of(*index));
    // Keys come before the first drawing too. The field is out of sight then.
    let over = drawing::over(pictures.s, em.unwrap_or(style.size), &look.t);
    let over = over.filter(|_| open.is_some());
    let marked = |(_, range)| {
        let mark = highlight(range, look);
        if em.is_some() {
            drawing::spot(pictures.s, mark)
        } else {
            mark
        }
    };
    let selected = page.selected_in_active(text);
    let selected = selected.map(|range| highlight(range, look));
    let selected = selected.or_else(|| open.map(marked));
    let field = with_input(drawings.on(field_el(&active.edit, &active.field, style, look)))
        .text_highlights(selected)
        .key(page.active_target().key())
        // While a formula is open, what is typed goes into its field only.
        .focusable(!page.is_formula_open())
        .on_edit_opt(edit_access_opt(move |s: &mut State| {
            s.on_page(Page::follow_composition);
            s.page.as_mut().and_then(|page| page.edit_mut(id))
        }));
    let ground = em.and_then(|em| drawing::ground(pictures.s, em, &look.t));
    let em = em.unwrap_or(style.size);
    drawing::with_over(pictures.s, field, ground, over, em, fit)
}

/// A field that takes the caret when it is clicked.
fn passive_el(
    field: &Field,
    selected: Option<std::ops::Range<usize>>,
    target: Target,
    (style, around): (TextStyle, Around),
    look: &Look,
    pictures: Pictures<'_>,
) -> El {
    let (drawings, showing) = Drawings::ask(field, None, inks(around, look), pictures);
    drawings
        .on(field_el(&edit_of(field, &showing), field, style, look))
        .text_highlights(selected.map(|range| highlight(range, look)))
        .key(target.key())
        .read_only(true)
        // Without this, Rune passes over a field that is bound to no state.
        .focusable(true)
}

/// How the formulas are drawn in a field with this text.
fn inks(around: Around, look: &Look) -> Inks {
    Inks::new(around, &look.t, look.link)
}

fn field_el(edit: &TextEdit, field: &Field, style: TextStyle, look: &Look) -> El {
    let mut spans = rune_spans(&field.spans, look.link);
    for (span, own) in spans.iter_mut().zip(&field.spans) {
        if own.style == Style::Code {
            span.bg = Some(look.code);
        }
    }
    text_input(edit, style)
        .color(look.ink)
        .caret_color(look.t.text)
        .spans(spans)
        .text_decorations(rune_decorations(&field.spans))
        .selection_color(selection_fill(&look.t))
}
