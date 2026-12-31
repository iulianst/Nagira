//! The caret on a block that is drawn in place of its code: a `math` block. It has no text on the page, so the whole
//! block has the caret, and a frame shows it.

use std::convert::identity;

use nagira_core::ByteRange;
use nagira_i18n::Message;
use nagira_render::math_row;
use rune::tok::Theme;
use rune::{Color, El, el, text};

use super::draw::{Drawn, active_el};
use super::float::owner;
use super::selected::Selected;
use super::{Page, Where};
use crate::view::formulas::alone_el;
use crate::view::items::{CARD_RADIUS, INDENT, code_card, indented};

/// How wide the line of the frame is, in points.
const FRAME_WIDTH: f32 = 2.0;

/// How far the frame is outside the block, in points. It is in the gap between the rows, so it moves nothing.
const FRAME_GAP: f32 = 3.0;

/// The least contrast of the frame to the page.
const FRAME_CONTRAST: f32 = 3.0;

/// The color of the frame: the accent, with as much of the color of the text as it needs to be seen on the page.
fn frame_color(accent: Color, t: &Theme) -> Color {
    let mut mixed = (0..10_u8).map(|part| accent.mix(t.text, f32::from(part) / 10.0));
    let is_seen = |color: &Color| contrast(*color, t.bg) >= FRAME_CONTRAST;
    mixed.find(is_seen).unwrap_or(t.text)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
    a.max(b) / a.min(b)
}

impl Page {
    /// Whether a piece is drawn in place of its code.
    pub(super) fn is_drawn(&self, text: &str, piece: usize) -> bool {
        self.split.pieces[piece].is_drawn(text)
    }

    /// Whether the page shows the drawing of a piece. While its language is typed, it shows the code.
    pub(super) fn shows_drawing(&self, text: &str, piece: usize) -> bool {
        self.active.place != Where::Language(piece) && self.is_drawn(text, piece)
    }

    /// Whether the caret stops at a piece: in its text or on all of it.
    pub(super) fn has_stop(&self, text: &str, piece: usize) -> bool {
        self.is_drawn(text, piece) || self.has_field(text, piece)
    }

    /// Whether the caret is in the language of a piece, and `range` too. While `math` is typed there, the block shows as
    /// code.
    pub(super) fn is_in_language(&self, text: &str, piece: usize, range: ByteRange) -> bool {
        let is_own =
            matches!(self.active.place, Where::Language(_)) && self.ids[piece] == self.active.id;
        let language = self.split.pieces[piece].language(text);
        is_own && language.is_some_and(|own| own.start <= range.start && range.end <= own.end)
    }

    /// The drawn block with the caret, unless something is selected.
    pub(super) fn own_drawn(&self) -> Option<usize> {
        match self.active.place {
            Where::On(piece) if self.selected.is_none() => Some(piece),
            _ => None,
        }
    }

    /// Whether the caret is on a drawn block, in its language or in an item just emptied above it, unless something is
    /// selected.
    pub(super) fn is_at_drawn(&self, text: &str) -> bool {
        let piece = self.active.place.piece();
        self.selected.is_none() && piece.is_some_and(|piece| self.is_drawn(text, piece))
    }

    /// Whether `at` is behind the marker of an item that starts with a drawn block, and before the fence of that.
    pub(super) fn is_above_fence(&self, text: &str, piece: usize, at: u32) -> bool {
        let is_behind = self.bounds(text, piece).is_some_and(|own| own.start < at);
        let language = self.split.pieces[piece].language(text);
        is_behind
            && self.is_drawn(text, piece)
            && language.is_some_and(|language| {
                let fence = text[..language.start as usize].trim_end_matches(['`', '~']);
                at as usize <= fence.len()
            })
    }

    /// Where the drawn block with the caret starts and ends, unless something is selected.
    pub(super) fn own_bounds(&self, text: &str) -> Option<ByteRange> {
        self.own_drawn().and_then(|piece| self.bounds(text, piece))
    }

    /// Whether what is selected, or the block with the caret, has a drawn block in it.
    pub(super) fn takes_drawn(&self, text: &str) -> bool {
        let selected = self.selected.map(Selected::range);
        let Some(range) = selected.or_else(|| self.own_bounds(text)) else {
            return false;
        };
        let holds = |own: ByteRange| range.start <= own.start && own.end <= range.end;
        let mut pieces = self.split.pieces.iter();
        pieces.any(|piece| holds(piece.content) && piece.is_drawn(text))
    }

    /// Whether a drawn block is exactly at `range`.
    pub(super) fn is_drawn_at(&self, text: &str, range: ByteRange) -> bool {
        let pieces = &self.split.pieces;
        let after = pieces.partition_point(|piece| piece.range.start <= range.start);
        let piece = after.checked_sub(1);
        piece.is_some_and(|piece| {
            self.is_drawn(text, piece) && self.bounds(text, piece) == Some(range)
        })
    }

    /// Whether a key that deletes does nothing: it is held down, and has come to a drawn block or has deleted one. Only
    /// a new press deletes the next thing.
    pub(super) fn is_spent(&mut self, is_repeat: bool, deletes: bool) -> bool {
        if !is_repeat {
            self.is_press_spent = false;
        }
        deletes && is_repeat && (self.is_press_spent || self.own_drawn().is_some())
    }
}

impl Drawn<'_> {
    /// A block that is drawn in place of its code, with a frame if it has the caret.
    pub(super) fn block(&self) -> El {
        let row = math_row(self.text, self.piece);
        let t = &self.look.t;
        let drawn = if let Some(math) = row.math.first() {
            alone_el(&row, math, t, self.pictures, |card| self.with_head(card))
        } else {
            let source = text(row.text.as_str()).w_full().font(self.font()).wrap();
            indented(self.with_head(code_card(t).child(source.inert())), &row)
        };
        let name = self.pictures.s.localizer.text(Message::Formula);
        if self.page.active.place != Where::On(self.index) {
            let place = el().w_full().child(drawn);
            return place
                .key(self.page.target(self.index).key())
                .role("figure")
                .label(name)
                .description(row.text);
        }
        let indent = row.depth as f32 * INDENT;
        // It has the keyboard, and nothing of it is seen.
        let look = self.look;
        let field = active_el(
            self.page,
            self.text,
            self.font(),
            look,
            self.pictures,
            identity,
        )
        .caret_color(Color::TRANSPARENT)
        .caret_blink(false)
        .label(name)
        .description(row.text)
        .w_full();
        let edge = Some(-FRAME_GAP);
        let frame = el()
            .pin(Some(indent - FRAME_GAP), edge, edge, edge)
            .border(FRAME_WIDTH, frame_color(self.look.link, &self.look.t))
            .radius(CARD_RADIUS)
            .child(field);
        // It is below the block, whose tag and button can be clicked then.
        owner(el().w_full().child(frame).child(drawn))
    }
}

#[cfg(test)]
mod tests;
