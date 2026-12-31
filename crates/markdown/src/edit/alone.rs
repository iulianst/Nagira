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
/// are not read as front matter. A tab that is only partly theirs leaves the rest of its columns as spaces, since
/// a whole one would make code of a line. The text after the box of a task stays in one, where a `#` is only a letter.
fn alone(source: &str, piece: &Piece) -> String {
    let content = piece.content.start as usize;
    let is_task = piece.levels.last().is_some_and(
        |level| matches!(level, Level::Item(item) if item.starts && item.task.is_some()),
    );
    let without_levels = |line: usize, has_marker: bool| {
        let line = &source[line..line_end(source, line)];
        let mut walk = Walk::new(line);
        walk.levels(piece.levels.iter().copied(), has_marker);
        walk.rest_in_spaces(line, walk.column())
    };
    let first = line_start(source, content);
    let (mut out, indent) = if is_task {
        let text = &source[content..line_end(source, content)];
        (format!("\n- [ ] {text}"), "  ")
    } else {
        (
            format!("\n{}", without_levels(first, piece.has_marker())),
            "",
        )
    };
    let mut line = line_end(source, first);
    while line < source.len() {
        out.push_str(indent);
        out.push_str(&without_levels(line, false));
        line = line_end(source, line);
    }
    out
}
