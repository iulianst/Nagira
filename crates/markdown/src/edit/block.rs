//! The commands that change the type of blocks.

mod check;
mod draft;
mod words;

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::between::{first_of_block, is_touched};
use super::{Edited, Kept, Shifted, Spot, State, insert_on_row};
use crate::pieces::{PieceKind, Place, Split};
use draft::{Draft, Step};

/// What a block can be made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockType {
    /// A paragraph.
    Paragraph,
    /// A heading, with its level from 1 to 6.
    Heading(u8),
}

/// Makes each block that `range` touches a block of type `to`, or the one with the caret if nothing is selected.
/// Tables, rules, HTML, source and front matter stay, and so does a block where the change would do harm: other
/// blocks or links would be different, or some of its text would not show. The text that is selected stays selected.
/// `None` if nothing changes.
#[must_use]
pub fn set_block(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
    to: BlockType,
) -> Option<Shifted> {
    let at = Spot {
        text,
        ending,
        split,
        piece: 0,
    };
    let blocks = touched(at, range);
    let blocks = blocks.map(|block| at.at_piece(block.start));
    let steps: Vec<Step> = blocks.filter_map(|block| step(block, to)).collect();
    Draft::new(at, steps).make(range)
}

/// Whether the blocks that `range` touches are of type `to`, and whether [`set_block`] could change one of them.
/// That the change would do harm is only found when it is made.
#[must_use]
pub fn block_state(text: &str, split: &Split, range: ByteRange, to: BlockType) -> State {
    let at = Spot {
        text,
        ending: LineEnding::Lf,
        split,
        piece: 0,
    };
    let mut state = State::default();
    for block in touched(at, range).map(|block| at.at_piece(block.start)) {
        if !is_changeable(block) {
            continue;
        }
        state.is_on = true;
        if !is_type(block, to) {
            state.is_on = false;
            state.can_apply = words::can_be(block, to);
            if state.can_apply {
                break;
            }
        }
    }
    state
}

/// The type of the block with the caret. `None` in a block that has none of them, and between blocks.
#[must_use]
pub fn block_type(text: &str, split: &Split, caret: u32) -> Option<BlockType> {
    match Spot::find(text, LineEnding::Lf, split, caret)?.piece().kind {
        PieceKind::Paragraph | PieceKind::Empty => Some(BlockType::Paragraph),
        PieceKind::Heading(level) => Some(BlockType::Heading(level)),
        _ => None,
    }
}

/// Writes the marker of a block of type `to` in the empty row with the caret, which is after it then. `kept` is what
/// the edit before left. `None` for a paragraph, which has no marker.
#[must_use]
pub fn set_block_on_row(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    to: BlockType,
    kept: &Kept,
) -> Option<Edited> {
    let marker = match to {
        BlockType::Paragraph => return None,
        BlockType::Heading(level) => words::marker(level),
    };
    if kept.is_in_block {
        return None;
    }
    // The format is for the text, not for the marker.
    let plain = Kept {
        formats: None,
        ..kept.clone()
    };
    let mut edited = insert_on_row(text, ending, split, caret, &marker, &plain)?;
    edited.kept.formats = kept.formats;
    Some(edited)
}

/// The blocks that `range` touches, or the one with the caret, as the pieces that each is cut into.
fn touched(at: Spot<'_>, range: ByteRange) -> impl Iterator<Item = Range<usize>> {
    let pieces = &at.split.pieces;
    let (mut piece, after) = if range.is_empty() {
        let spot = Spot::find(at.text, at.ending, at.split, range.start);
        spot.map_or((0, 0), |spot| (spot.piece, spot.piece + 1))
    } else {
        let after = pieces.partition_point(|piece| piece.range.start < range.end);
        (
            pieces.partition_point(|piece| piece.range.end <= range.start),
            after,
        )
    };
    std::iter::from_fn(move || {
        while piece < after {
            let block = block_around(at.split, piece);
            let inside = piece..block.end.min(after);
            piece = block.end;
            if range.is_empty()
                || inside
                    .into_iter()
                    .any(|piece| is_in(at.at_piece(piece), range))
            {
                return Some(block);
            }
        }
        None
    })
}

/// Whether something of the piece is in `range`.
fn is_in(at: Spot<'_>, range: ByteRange) -> bool {
    let content = at.piece().content;
    let is_whole = range.start <= content.start && content.end <= range.end;
    // What shows does not have to be read when all of it is in there.
    is_whole && !content.is_empty() || is_touched(at, range)
}

/// The pieces of the block that `piece` was cut from.
fn block_around(split: &Split, piece: usize) -> Range<usize> {
    let is_last = |piece: &usize| {
        let place = split.pieces[*piece].place;
        matches!(place, Place::Only | Place::Last)
    };
    let last = (piece..split.pieces.len()).find(is_last).unwrap_or(piece);
    first_of_block(split, piece)..last + 1
}

/// Whether the commands work on the block that starts with the piece.
fn is_changeable(at: Spot<'_>) -> bool {
    matches!(
        at.piece().kind,
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty
    )
}

/// Whether the block is of type `to` already.
fn is_type(at: Spot<'_>, to: BlockType) -> bool {
    match to {
        // The first paragraph of an item is that item.
        BlockType::Paragraph => {
            matches!(at.piece().kind, PieceKind::Paragraph | PieceKind::Empty)
                && !at.item().is_some_and(|(_, item)| item.starts)
        }
        BlockType::Heading(level) => at.piece().kind == PieceKind::Heading(level),
    }
}

/// The change of the block that starts with the piece to `to`, if it is another.
fn step(at: Spot<'_>, to: BlockType) -> Option<Step> {
    if !is_changeable(at) || is_type(at, to) {
        return None;
    }
    match to {
        BlockType::Paragraph => words::paragraph(at),
        BlockType::Heading(level) => words::heading(at, level),
    }
}
