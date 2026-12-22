//! Draws the page of Edit mode as Read mode draws the document, with a field for each piece.

use std::borrow::Cow;

use nagira_core::BlockId;
use nagira_markdown::edit::toggle_task;
use nagira_markdown::{Level, Piece, PieceKind, Place};
use nagira_render::{Field, Role, Row, Style, field, item_marker, table_of};
use rune::tok::{self, TextStyle};
use rune::{
    El, GrowthSpec, InputPress, TextEdit, Tx, col, edit_access_opt, el, row, text, text_input,
};

use super::input::with_input;
use super::{Page, Slot, Where, edit_of};
use crate::State;
use crate::style::{BORDER_WIDTH, body_font, code_font, font, selection_fill};
use crate::view::items::{
    CARD_RADIUS, CODE_PAD_X, CODE_PAD_Y, INDENT, code_card, row_el, rune_decorations, rune_spans,
    table_el,
};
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
    scale: f32,
}

/// The page. Only the rows near the viewport are built, as in Read mode.
pub(crate) fn page_el(s: &State, page: &Page, t: &tok::Theme, link: rune::Color, scale: f32) -> El {
    let look = Look { t: *t, link, scale };
    let count = page.row_count(text_of(s));
    let rows = col()
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows_version((s.page_count, page.revision, scale.to_bits()))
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
        .on_background_press(press_below);
    col()
        .key(PAGE_KEY)
        .w_full()
        .grow(1.0)
        .child(rows)
        .child(end)
}

/// The key of the field with this id.
pub(crate) fn field_key(id: BlockId) -> String {
    format!("field-{id}")
}

fn text_of(s: &State) -> &str {
    s.doc.as_ref().map_or("", |doc| doc.text())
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
                page,
                text,
                index: piece,
                piece: &page.split.pieces[piece],
                id,
                look,
            };
            el().w_full().pb(gap).child(drawn.piece_el())
        }
        Slot::Row => {
            let depth = page.row_depth(text);
            let field = active_el(page, body_font(look.scale), look);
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
    /// Whether it shows code below the line of its fence, which has the caret and so a field of its own.
    pub(crate) is_below_fence: bool,
}

impl Target {
    /// The field with the caret.
    pub(crate) fn active(id: BlockId) -> Self {
        Self {
            id,
            is_below_fence: false,
        }
    }

    pub(crate) fn key(self) -> String {
        if self.is_below_fence {
            format!("code-{}", self.id)
        } else {
            field_key(self.id)
        }
    }
}

/// A piece being drawn.
struct Drawn<'a> {
    page: &'a Page,
    text: &'a str,
    index: usize,
    piece: &'a Piece,
    id: BlockId,
    look: &'a Look,
}

impl Drawn<'_> {
    fn piece_el(&self) -> El {
        let Look { t, link, scale } = *self.look;
        let depth = self.piece.levels.len() as u32;
        let indent = depth as f32 * INDENT;
        let marker = self.marker();
        let block = match self.piece.kind {
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => {
                let field = self.field(self.font());
                let line = match marker {
                    Some(marker) => row().w_full().child(marker).child(field.grow(1.0).shrink()),
                    None => field,
                };
                return el().w_full().pl(indent).child(line);
            }
            PieceKind::Source => el().w_full().pl(indent).child(self.field(self.font())),
            PieceKind::Code(_) | PieceKind::Html => el().w_full().pl(indent).child(self.code()),
            PieceKind::Rule => row_el(&rule(depth), &t, link, scale),
            PieceKind::Table => {
                let table = table_of(self.text, self.piece, &self.page.split.definitions);
                table.map_or_else(el, |table| self.table(table_el(&table, &t, link, scale)))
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
            .pr(style.size * SPACE_WIDTH);
        let id = self.id;
        Some(if is_task {
            marker.key(format!("box-{id}")).on_background_press(
                move |s: &mut State, tx: &mut Tx| {
                    press_box(s, tx, id);
                },
            )
        } else {
            marker
        })
    }

    /// The field of the piece: the one with the caret, or one that takes the caret when it is clicked.
    fn field(&self, style: TextStyle) -> El {
        if self.page.active.place == Where::Piece(self.index) {
            return active_el(self.page, style, self.look);
        }
        let field = field(self.text, self.piece, &self.page.split.definitions);
        let target = self.page.target(self.index);
        field_el(&edit_of(&field), &field, style, self.look)
            .key(target.key())
            .read_only(true)
            // Without this, Rune passes over a field that is bound to no state.
            .focusable(true)
            .on_input_press(move |s: &mut State, press: &InputPress, tx: &mut Tx| {
                press_field(s, tx, target, press.offset().unwrap_or_default());
                true
            })
    }

    /// Code in its card. A block that was cut has one card over its pieces.
    fn code(&self) -> El {
        let style = self.font();
        let card = card(self.piece.place, &self.look.t);
        if self.page.active.place != Where::Language(self.index) {
            return card.child(self.field(style));
        }
        let line = active_el(self.page, style, self.look);
        if self.piece.content.is_empty() {
            return card.child(line);
        }
        card.child(col().w_full().child(line).child(self.field(style)))
    }

    /// A table, which has no field. The caret goes below it.
    fn table(&self, table: El) -> El {
        let target = self.page.target(self.index);
        el().w_full()
            .key(target.key())
            .on_background_press(move |s: &mut State, tx: &mut Tx| {
                press_field(s, tx, target, 0);
            })
            .child(table.inert())
    }
}

/// The width of a space, as a part of the font size.
const SPACE_WIDTH: f32 = 0.27;

fn rule(depth: u32) -> Row {
    Row {
        role: Role::ThematicBreak,
        depth,
        text: String::new(),
        spans: Vec::new(),
        source: nagira_core::ByteRange::default(),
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
    with_input(field_el(&active.edit, &active.field, style, look))
        .key(field_key(id))
        .on_edit_opt(edit_access_opt(move |s: &mut State| {
            s.page.as_mut().and_then(|page| page.edit_mut(id))
        }))
}

fn field_el(edit: &TextEdit, field: &Field, style: TextStyle, look: &Look) -> El {
    let mut spans = rune_spans(&field.spans, look.link);
    for (span, own) in spans.iter_mut().zip(&field.spans) {
        if own.style == Style::Code {
            span.bg = Some(look.t.card);
        }
    }
    text_input(edit, style)
        .w_full()
        .color(look.t.text)
        .spans(spans)
        .text_decorations(rune_decorations(&field.spans))
        .selection_color(selection_fill(&look.t))
}

/// Puts the caret at byte `offset` of the field that was clicked.
fn press_field(s: &mut State, tx: &mut Tx, target: Target, offset: usize) {
    // Text that is written first moves the place.
    s.on_page(|page, doc| page.aim = page.caret_at(doc.text(), target, offset));
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| {
            if let Some(aim) = page.aim.take() {
                page.set_caret(doc.text(), aim);
            }
            page.take_focus();
        });
    });
}

/// A click between two blocks, or beside them, goes to the nearest text.
pub(crate) fn press_between(_: &mut State, tx: &mut Tx) {
    let Some(press) = tx.press_point() else {
        return;
    };
    let (x, y) = (press.window_x, press.window_y);
    tx.text_at_in(PAGE_KEY, x, y, true, move |_: &mut State, hit, tx| {
        let Some([_, top, _, height]) = hit.map(|hit| hit.rect()) else {
            return;
        };
        // Beside the text and not above or below it, where the answer is its start or its end.
        let y = y.clamp(top + 1.0, (top + height - 1.0).max(top + 1.0));
        tx.text_at_in(PAGE_KEY, x, y, true, |s: &mut State, hit, tx| {
            if let Some(hit) = hit {
                press_text(s, tx, hit.key(), hit.offset());
            }
        });
    });
}

/// Puts the caret at byte `offset` of the field with this key.
fn press_text(s: &mut State, tx: &mut Tx, key: Option<&str>, offset: usize) {
    let target = s.page.as_ref().and_then(|page| {
        let fields = (0..page.ids.len()).map(|piece| page.target(piece));
        let active = std::iter::once(Target::active(page.active.id));
        let mut fields = active.chain(fields);
        fields.find(|target| key == Some(target.key().as_str()))
    });
    if let Some(target) = target {
        press_field(s, tx, target, offset);
    } else if let Some(page) = &mut s.page {
        page.take_focus();
    }
}

/// A click below the last block.
fn press_below(s: &mut State, tx: &mut Tx) {
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| {
            page.set_caret_at_end(doc.text());
            page.take_focus();
        });
    });
}

/// Checks the box of a task, or clears it. The caret stays.
fn press_box(s: &mut State, tx: &mut Tx, id: BlockId) {
    s.when_written(tx, move |s, _| {
        s.on_page(|page, doc| {
            let piece = page.ids.iter().position(|other| *other == id);
            let spot = piece.and_then(|piece| page.spot(doc.text(), piece));
            let made = spot.and_then(toggle_task);
            if let Some(made) = made.and_then(|made| doc.replace(made)) {
                let caret = made.moved(page.caret());
                let place = page.active.place;
                page.update(doc.text(), &made, caret);
                // In a row below a block, text goes on in a paragraph of its own.
                match place {
                    Where::Below(_) => page.set_caret(doc.text(), caret),
                    Where::End => page.set_caret_at_end(doc.text()),
                    _ => {}
                }
            }
            page.take_focus();
        });
    });
}
