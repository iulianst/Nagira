//! How the formulas of lines are read.

use std::ops::Range;

use nagira_core::ByteRange;

use super::search::Signed;
use crate::inline::{InlineKind, InlineRange, inlines_with_math};
use crate::pieces::{Definitions, PIECE_BYTES, Piece, PieceKind, Place, split};
use crate::table::{CellText, Grid};

/// `piece` as the only one of lines that are `length` bytes long. What is after its text stays.
pub(super) fn longer(piece: &Piece, length: usize) -> Piece {
    let mut own = piece.clone();
    let start = own.range.start as usize;
    (own.range, own.content) = (back(own.range, start), back(own.content, start));
    let behind = own.range.end - own.content.end;
    own.range.end = length as u32;
    own.content.end = own.range.end.saturating_sub(behind).max(own.content.start);
    own
}

/// The formulas and links that the parser finds in a text, each in order.
#[derive(Clone, Debug, Default)]
pub(in crate::edit) struct Found {
    pub formulas: Vec<Range<usize>>,
    pub links: Vec<Range<usize>>,
}

impl Found {
    /// Those of `piece`.
    pub fn of(text: &str, piece: &Piece, definitions: &Definitions) -> Self {
        let mut found = Self::default();
        found.add(text, piece, definitions);
        found
    }

    fn add(&mut self, text: &str, piece: &Piece, definitions: &Definitions) {
        for inline in inlines_of(text, piece, definitions) {
            match inline.kind {
                InlineKind::Math { .. } => self.formulas.push(usize_range(inline.range)),
                InlineKind::Link { .. } => self.links.push(usize_range(inline.range)),
                _ => {}
            }
        }
    }

    /// Those of all blocks of `text` behind byte `before`, from there on.
    pub fn below(before: usize, text: &str, definitions: &Definitions) -> Self {
        let mut found = Self::default();
        for piece in &whole_blocks(split(text).pieces) {
            found.add(text, piece, definitions);
        }
        for all in [&mut found.formulas, &mut found.links] {
            all.retain(|range| before <= range.start);
            for range in all {
                *range = range.start - before..range.end - before;
            }
        }
        found
    }
}

/// The inline constructs of `piece` with its formulas, also of the cells of a table.
pub(super) fn inlines_of(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<InlineRange> {
    let Some(grid) = Grid::of(text, piece) else {
        return inlines_with_math(text, piece, definitions);
    };
    let cells = grid.cells().flat_map(|cell| {
        let cell = CellText::new(text, cell.content);
        let mut inlines = inlines_with_math(&cell.text, &cell.piece(), definitions);
        let outer =
            |range: ByteRange| ByteRange::new(cell.outer(range.start), cell.outer(range.end));
        for inline in &mut inlines {
            inline.range = outer(inline.range);
            if let InlineKind::Code { content } = &mut inline.kind {
                *content = outer(*content);
            }
        }
        inlines
    });
    cells.collect()
}

/// `pieces` with each block in one of them. One that is too long to be edited is a paragraph with its formulas too.
fn whole_blocks(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let is_more = matches!(piece.place, Place::Middle | Place::Last);
        if let Some(first) = out.last_mut().filter(|_| is_more) {
            first.range.end = piece.range.end;
            first.content.end = piece.content.end;
            continue;
        }
        out.push(piece);
    }
    for piece in &mut out {
        // A definition is source too.
        if piece.kind == PieceKind::Source && piece.content.len() as usize > PIECE_BYTES {
            piece.kind = PieceKind::Paragraph;
        }
    }
    out
}

/// Whether the signs of a formula can tell which blocks the lines are. A row of three backticks opens a fence if no other
/// one is in its line, and TeX in backticks can begin a line with them. A `]:` can be of a definition, which the edit made
/// or ended. The text of a cell is no block.
pub(super) fn can_be_blocks(piece: &Piece, lines: &str, signs: Signed) -> bool {
    let has_lines = signs != Signed::Own && lines.contains(['\r', '\n']);
    let has_blocks = has_lines || lines.contains("```") || lines.contains("]:");
    has_blocks && piece.kind != PieceKind::Cell
}

pub(super) fn back(range: ByteRange, by: usize) -> ByteRange {
    ByteRange::new(range.start - by as u32, range.end - by as u32)
}

pub(super) fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}
