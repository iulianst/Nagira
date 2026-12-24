//! Writes the text of a paragraph in another way, and whether it is still a paragraph then.

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::newline::is_break;

use super::paragraph::Paragraph;
use crate::indent::Walk;
use crate::pieces::{Level, Piece, PieceKind, line_end, line_start, split};

/// A change of a source: what goes, and what comes there.
pub(super) type Change<'a> = (Range<usize>, Cow<'a, str>);

/// `source` with `changes`, which do not overlap. What comes at one place comes in the order of `changes`, before
/// what goes there.
pub(super) fn apply(source: &str, mut changes: Vec<Change<'_>>) -> String {
    changes.sort_by_key(|(range, _)| (range.start, range.end));
    let mut out = String::with_capacity(source.len() + 4 * changes.len());
    let mut at = 0;
    for (range, new) in changes {
        out.push_str(&source[at..range.start]);
        out.push_str(&new);
        at = range.end;
    }
    out + &source[at..]
}

/// Whether the lines `source`, in place of those of `paragraph`, are a block of the same kind with all of their
/// text. What is around the block does not matter: only blocks of text change this way.
pub(super) fn is_same_block(paragraph: &Paragraph<'_>, source: &str) -> bool {
    let piece = paragraph.piece_in(source);
    // Whatever a cell starts with, it is no block.
    if piece.kind == PieceKind::Cell {
        return !source.contains(is_break);
    }
    let text = alone(source, &piece);
    let words = |text: &str| text.trim_end().to_owned();
    let alone = split(&text);
    let [block] = alone.pieces.as_slice() else {
        return false;
    };
    block.kind == piece.kind && words(&block.unprefixed(&text)) == words(&piece.unprefixed(source))
}

/// The lines of `piece` without the quotes and items around it. They start with a line break, so that they
/// are not read as front matter. The text after the box of a task stays in one, where a `#` is only a letter.
fn alone(source: &str, piece: &Piece) -> String {
    let content = piece.content.start as usize;
    let is_task = piece.levels.last().is_some_and(
        |level| matches!(level, Level::Item(item) if item.starts && item.task.is_some()),
    );
    let (marker, indent, mut line) = if is_task {
        ("\n- [ ] ", "  ", content)
    } else {
        let first = line_start(source, content);
        let mut walk = Walk::new(&source[first..content]);
        walk.levels(piece.levels.iter().copied(), piece.has_marker());
        ("\n", "", first + walk.bytes())
    };
    let mut out = marker.to_owned();
    while line < source.len() {
        let end = line_end(source, line);
        out.push_str(&source[line..end]);
        line = end;
        if line < source.len() {
            line += piece.line_prefix(source, line);
            out.push_str(indent);
        }
    }
    out
}
