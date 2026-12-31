//! Code in Edit mode: its card, with the line that has its language and the button that copies it.

use std::convert::identity;

use nagira_core::BlockId;
use nagira_i18n::Message;
use nagira_markdown::{Piece, PieceKind, Place, code_of};
use nagira_render::tag_of_piece;
use rune::tok;
use rune::{El, Tx, el, row};

use super::draw::{Drawn, active_el};
use super::mouse::Under;
use super::tag::open_tag;
use super::{Page, Where};
use crate::State;
use crate::copied::{CodeAt, copy_code};
use crate::style::BORDER_WIDTH;
use crate::view::code_head::{copy_el, tag_el, with_head};
use crate::view::items::{CARD_RADIUS, CODE_PAD_X, CODE_PAD_Y, code_card};

impl Drawn<'_> {
    /// Code in its card. A block that was cut has one card over its pieces, and its line is in the first.
    pub(super) fn code(&self) -> El {
        let place = self.piece.place;
        let card = card(place, &self.look.t).child(self.lines());
        if matches!(place, Place::Only | Place::First) {
            self.with_head(card)
        } else {
            card
        }
    }

    /// `card`, which has the code in it, with the line at its top.
    pub(super) fn with_head(&self, card: El) -> El {
        let id = self.id;
        let s = self.pictures.s;
        let is_under_mouse = self.page.mouse.icon == Some(id);
        let copy = copy_el(s, CodeAt::Block(id), &self.look.t)
            .key(format!("copy-{id}"))
            // The card of a block that was cut does not cut off its corners.
            .corners([0.0, CARD_RADIUS, 0.0, 0.0])
            .data(Under::Copy(id))
            // The mouse is with the layer over the page. This is for a screen reader.
            .on_press(move |s: &mut State, tx: &mut Tx| copy_code(s, tx, CodeAt::Block(id)));
        let copy = if is_under_mouse {
            copy.fill(self.look.t.hover)
        } else {
            copy
        };
        with_head(card, Some(self.tag()), copy, self.look.scale)
    }

    /// The field of the code. Without a line of code it has none while the caret is in the tag.
    fn lines(&self) -> El {
        if self.is_tag_open() && self.piece.content.is_empty() {
            let room = el().w_full().h(self.font().line_height);
            return room.data(Under::Head(self.id));
        }
        self.field()
    }

    /// Whether the caret is in the tag.
    fn is_tag_open(&self) -> bool {
        self.page.active.place == Where::Language(self.index)
    }

    /// What is beside the button: the tag, which is a field while it has the caret, and the space after it.
    fn tag(&self) -> El {
        let id = self.id;
        let place = row().h_full().min_w(0.0).grow(1.0).items_center();
        if self.is_tag_open() {
            let s = self.pictures.s;
            let (page, look) = (self.page, self.look);
            let field = active_el(page, self.text, self.font(), look, self.pictures, identity)
                .single_line()
                .min_w(0.0)
                .grow(1.0)
                .label(s.localizer.text(Message::CodeLanguage));
            return place.pl(CODE_PAD_X).child(field);
        }
        let space = el().h_full().grow(1.0).data(Under::Head(id));
        let Some(name) = tag_of_piece(self.text, self.piece) else {
            return place.child(space);
        };
        let tag = tag_el(self.pictures.s, &name, &self.look.t, self.look.scale)
            .key(format!("tag-{id}"))
            .role("button")
            .data(Under::Tag(id))
            .on_press(move |s: &mut State, tx: &mut Tx| open_tag(s, tx, id));
        place.child(tag).child(space)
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

impl Page {
    /// The first piece of the block with the caret in its text or tag. `None` in a row.
    pub(super) fn own_block(&self) -> Option<usize> {
        self.first_of(self.active.place.field_piece()?)
    }

    /// The first piece of the block that `piece` is in.
    fn first_of(&self, piece: usize) -> Option<usize> {
        let is_first = |piece: &Piece| matches!(piece.place, Place::Only | Place::First);
        self.split.pieces[..=piece].iter().rposition(is_first)
    }

    /// The first piece of the code or HTML that gets what is typed, also from the row right below it: after a closing
    /// fence just typed, and on a new line. From an item without text above the code, the item gets it.
    pub(crate) fn own_code(&self) -> Option<BlockId> {
        let piece = match self.active.place {
            Where::Piece(piece) | Where::Language(piece) | Where::After(piece) => piece,
            Where::Row if self.kept.is_in_block => {
                let is_above = |piece: &Piece| piece.range.start < self.active.caret;
                let count = self.split.pieces.partition_point(is_above);
                count.checked_sub(1)?
            }
            Where::Row
            | Where::Cell(_)
            | Where::On(_)
            | Where::Part(_)
            | Where::Below(_)
            | Where::New(_)
            | Where::End => return None,
        };
        let first = self.first_of(piece)?;
        (self.is_code(first) && self.kept.above.is_none()).then(|| self.ids[first])
    }

    /// The code or HTML that starts at `start` in the text.
    pub(crate) fn code_from(&self, start: u32) -> Option<BlockId> {
        let mut pieces = self.split.pieces.iter();
        let piece = pieces.position(|piece| piece.range.start == start)?;
        self.is_code(piece).then(|| self.ids[piece])
    }

    /// Where the piece `id` starts in the text.
    pub(crate) fn start_of(&self, id: BlockId) -> Option<u32> {
        let piece = self.ids.iter().position(|other| *other == id)?;
        Some(self.split.pieces[piece].range.start)
    }

    fn is_code(&self, piece: usize) -> bool {
        let kind = self.split.pieces[piece].kind;
        matches!(kind, PieceKind::Code(_) | PieceKind::Html)
    }

    /// The code of the block that starts with the piece `id`.
    pub(crate) fn code_text(&self, text: &str, id: BlockId) -> Option<String> {
        let first = self.ids.iter().position(|other| *other == id)?;
        Some(code_of(text, &self.split.pieces, first))
    }

    /// Where the code of a piece starts, behind the marks and the indent of its first line. A fence with no line after it
    /// has no such place but its own line.
    pub(super) fn code_start(&self, text: &str, piece: usize) -> u32 {
        let own = &self.split.pieces[piece];
        let start = own.content.start;
        let prefix = own.line_prefix(text, start as usize) as u32;
        self.caret_in(text, piece, (start + prefix).min(own.content.end))
    }
}

#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
