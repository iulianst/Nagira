//! How the formulas of lines are read.

use std::ops::Range;

use nagira_core::ByteRange;

use super::search::Signed;
use crate::inline::{InlineKind, inlines_with_math};
use crate::pieces::{Definitions, PIECE_BYTES, Piece, PieceKind, Place};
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

/// The formulas of `piece`.
pub(super) fn formulas_of(
    text: &str,
    piece: &Piece,
    definitions: &Definitions,
) -> Vec<Range<usize>> {
    if let Some(grid) = Grid::of(text, piece) {
        let formulas = grid.cells().flat_map(|cell| {
            let cell = CellText::new(text, cell.content);
            let own = formulas_of(&cell.text, &cell.piece(), definitions).into_iter();
            let outer = move |at: usize| cell.outer(at as u32) as usize;
            own.map(move |range| outer(range.start)..outer(range.end))
        });
        return formulas.collect();
    }
    let inlines = inlines_with_math(text, piece, definitions).into_iter();
    let formulas = inlines.filter(|inline| matches!(inline.kind, InlineKind::Math { .. }));
    formulas.map(|formula| usize_range(formula.range)).collect()
}

/// `pieces` with each block in one of them. One that is too long to be edited is a paragraph with its formulas too.
pub(super) fn whole_blocks(pieces: Vec<Piece>) -> Vec<Piece> {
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
