//! The commands that change the type of blocks.

mod check;
pub(super) mod draft;
pub(super) mod items;
mod open;
mod words;
mod wrap;

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::between::{first_of_block, is_touched};
use super::join::text_start;
use super::{Edited, Kept, Shifted, Spot, State, insert_on_row, is_blank};
use crate::indent::{CODE_INDENT, Walk};
use crate::pieces::{PieceKind, Place, Split, line_end, line_start};
use draft::{Draft, Step};

/// The fence of code that starts empty.
const CODE: &str = "```";

/// Stands for the text of a line while it is written.
const LETTER: &str = "x";

/// What a block can be made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockType {
    /// A paragraph.
    Paragraph,
    /// A heading, with its level from 1 to 6.
    Heading(u8),
    /// An item of a list with bullets.
    BulletList,
    /// An item of a list with numbers.
    NumberedList,
    /// An item with a box.
    TaskList,
    /// A quote around the blocks.
    Quote,
    /// A code block with the source of the blocks.
    Code,
}

/// Makes each block that `range` touches a block of type `to`, or the one with the caret if nothing is selected.
/// Lists, quotes and code are taken off when all of the blocks are in them. A quote and code go around all from the
/// first block to the last. Otherwise tables, rules, HTML, source and front matter stay, and so does a block where the
/// change would do harm: other blocks or links would be different, or some of its text would not show. The text that
/// is selected stays selected. `None` if nothing changes.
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
    let blocks: Vec<Spot<'_>> = changeable(at, range, to).collect();
    let mut steps: Vec<Step> = match to {
        BlockType::Paragraph | BlockType::Heading(_) => {
            blocks.iter().filter_map(|block| step(*block, to)).collect()
        }
        BlockType::BulletList | BlockType::NumberedList | BlockType::TaskList => {
            items::switch(at, &blocks, to)
        }
        BlockType::Quote => wrap::switch_quote(at, &blocks).into_iter().collect(),
        BlockType::Code => wrap::switch_code(at, &blocks),
    };
    // Whether one alone does that is found when it is made.
    if steps.len() > 1 {
        steps.retain(|step| !open::takes_in_below(at, step));
    }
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
    let mut blocks = changeable(at, range, to);
    if to == BlockType::Quote {
        let blocks: Vec<Spot<'_>> = blocks.collect();
        return State {
            is_on: wrap::is_quoted(at, &blocks),
            can_apply: !blocks.is_empty(),
        };
    }
    let is_switch = !matches!(to, BlockType::Paragraph | BlockType::Heading(_));
    let mut state = State::default();
    let mut has_other = false;
    for block in &mut blocks {
        state.is_on = is_type(block, to);
        state.can_apply |= is_switch || !state.is_on && words::can_be(block, to);
        if !state.is_on && state.can_apply {
            return state;
        }
        has_other |= !state.is_on;
    }
    state.is_on &= !has_other;
    state
}

/// The type of the text in the block with the caret: a paragraph, a heading or code. `None` for another block, and
/// between blocks.
#[must_use]
pub fn block_type(text: &str, split: &Split, caret: u32) -> Option<BlockType> {
    let at = Spot::find(text, LineEnding::Lf, split, caret)?;
    match at.piece().kind {
        _ if wrap::is_code(at) => Some(BlockType::Code),
        PieceKind::Paragraph | PieceKind::Empty => Some(BlockType::Paragraph),
        PieceKind::Heading(level) => Some(BlockType::Heading(level)),
        _ => None,
    }
}

/// Writes the marker of a block of type `to` in the empty row with the caret, which is after it then. `kept` is what
/// the edit before left. `None` for a paragraph, which has no marker, and in a row with so much indent that the marker
/// would be code.
#[must_use]
pub fn set_block_on_row(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    to: BlockType,
    kept: &Kept,
) -> Option<Edited> {
    let row = &text[line_start(text, caret as usize)..caret as usize];
    let above = split
        .pieces
        .partition_point(|piece| piece.range.start < caret);
    let above = above.checked_sub(1).map(|piece| Spot {
        text,
        ending,
        split,
        piece,
    });
    let (_, mut walk) = items::levels_of_row(above, row);
    if is_blank(row) && walk.indent(CODE_INDENT) == CODE_INDENT {
        return None;
    }
    let marker = match to {
        BlockType::Paragraph => return None,
        BlockType::Heading(level) => words::marker(level),
        BlockType::Quote => "> ".to_owned(),
        BlockType::Code => [CODE, "\n", LETTER, "\n", CODE].concat(),
        BlockType::BulletList | BlockType::NumberedList | BlockType::TaskList => {
            items::marker_on_row(above, row, to)
        }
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
    if to == BlockType::Code {
        // The caret goes to the line between the fences, which had a letter so that it got its prefix.
        let line = edited.made.text.rfind(LETTER)?;
        edited.made.text.replace_range(line..=line, "");
        edited.caret = edited.made.range.start + line as u32;
    }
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
    // A drawn block is selected whole or not at all from outside of it, but its own text can be selected in part.
    let is_inside = content.start <= range.start && range.end <= content.end;
    let is_in_drawn = is_inside && at.piece().is_drawn(at.text);
    // What shows does not have to be read when all of it is in there.
    is_whole && !content.is_empty() || is_in_drawn || is_touched(at, range)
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

/// The first piece of each block that `range` touches and the command works on.
fn changeable(at: Spot<'_>, range: ByteRange, to: BlockType) -> impl Iterator<Item = Spot<'_>> {
    let blocks = touched(at, range).map(move |block| at.at_piece(block.start));
    blocks.filter(move |block| match block.piece().kind {
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => true,
        PieceKind::Code(_) => {
            let can_be = match to {
                BlockType::Heading(_) | BlockType::TaskList => false,
                // The code of a drawing is no text.
                BlockType::Paragraph => !block.piece().is_drawn(block.text),
                _ => true,
            };
            can_be && !is_front_matter(*block)
        }
        PieceKind::Html
        | PieceKind::Table
        | PieceKind::Cell
        | PieceKind::Rule
        | PieceKind::Source => {
            matches!(to, BlockType::Quote | BlockType::Code)
        }
    })
}

fn is_front_matter(at: Spot<'_>) -> bool {
    let first = at.at_piece(first_of_block(at.split, at.piece)).piece();
    matches!(first.kind, PieceKind::Code(Some(_))) && first.language(at.text).is_none()
}

/// Where the text of the block starts, after its levels and the box of a task. It can be on a line below the marker of
/// its item.
fn own_start(at: Spot<'_>) -> usize {
    let start = text_start(at);
    let mut line = line_end(at.text, start);
    let end = at.piece().range.end as usize;
    if at.piece().kind == PieceKind::Empty || !is_blank(&at.text[start..line]) {
        return start;
    }
    while line < end {
        let next = line_end(at.text, line);
        let source = &at.text[line..next];
        if !is_blank(source) {
            let mut walk = Walk::new(source);
            walk.levels(at.piece().levels.iter().copied(), false);
            return line + walk.bytes();
        }
        line = next;
    }
    start
}

/// What `find` gives for the nearest piece before this one, or else after it.
fn nearest<'a, T>(at: Spot<'a>, find: impl Fn(Spot<'a>) -> Option<T>) -> Option<T> {
    let near = |piece| find(at.at_piece(piece));
    let mut before = (0..at.piece).rev();
    let mut after = at.piece..at.split.pieces.len();
    before.find_map(near).or_else(|| after.find_map(near))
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
        BlockType::Code => wrap::is_code(at),
        BlockType::Quote => wrap::is_quoted(at, &[at]),
        _ => items::is_in(at, to),
    }
}

/// The change of the block that starts with the piece to a paragraph or heading, if it is another.
fn step(at: Spot<'_>, to: BlockType) -> Option<Step> {
    match to {
        _ if is_type(at, to) => None,
        BlockType::Heading(level) => words::heading(at, level),
        _ if wrap::is_code(at) => Some(wrap::as_markdown(at)),
        _ => words::paragraph(at),
    }
}
