//! How lines are written when the quotes and items around them change.

use std::ops::Range;

use super::super::Spot;
use super::starts;
use crate::indent::{TAB, Walk};
use crate::pieces::{Level, Piece, line_end, line_start};

/// A change of the levels around a piece: `drop` of them, from the one at `at`, go. The line that an
/// item starts on gets `first` in their place, and the other lines get `rest`.
#[derive(Clone, Debug, Default)]
pub(in crate::edit) struct Relevel {
    pub at: usize,
    pub drop: usize,
    pub first: String,
    pub rest: String,
}

impl Spot<'_> {
    /// The text from byte `from` to the end of `pieces`, with their levels changed. Also gives where
    /// byte `caret` is in it. When `from` is not the start of a line, the rest of that line stays.
    pub(in crate::edit) fn relevel(
        self,
        from: usize,
        pieces: Range<usize>,
        caret: usize,
        change: impl Fn(&Piece) -> Relevel,
    ) -> (String, usize) {
        let mut out = String::new();
        let mut place = 0;
        for at in pieces {
            let spot = self.at_piece(at);
            let change = change(spot.piece());
            let (start, end) = (spot.block_start(), spot.piece().range.end as usize);
            let mut line = from.max(spot.piece().range.start as usize);
            while line < end {
                let next = line_end(self.text, line);
                let source = &self.text[line..next];
                let written = out.len();
                if line == line_start(self.text, line) {
                    out.push_str(&relevel_line(source, spot.piece(), &change, line == start));
                } else {
                    out.push_str(source);
                }
                if (line..next).contains(&caret) || caret == next {
                    // In an indent that got shorter, the caret stays on the line.
                    place = out.len().saturating_sub(next - caret).max(written);
                }
                line = next;
            }
        }
        (out, place)
    }
}

/// `line` of `piece` with its levels changed. `is_first` is set for the line that items start on.
fn relevel_line(line: &str, piece: &Piece, change: &Relevel, is_first: bool) -> String {
    let (outer, inner) = piece.levels.split_at(change.at.min(piece.levels.len()));
    let gone = &inner[..change.drop.min(inner.len())];
    let mut walk = Walk::new(line);
    // A line of a paragraph can be without the levels, and stays so.
    let has_marker = is_first && piece.has_marker();
    if !walk.levels(outer.iter().copied(), has_marker) {
        return line.to_owned();
    }
    let before = walk.taken(line);
    let has_all = walk.levels(gone.iter().copied(), has_marker);
    let written = if is_first {
        &change.first
    } else {
        &change.rest
    };
    let mut column = Walk::new(&before);
    column.go_to(before.len());
    let is_shifted = (column.column() + written.len()) % TAB != walk.column() % TAB;
    // A tab in the indent is as wide as its place on the line says.
    let rest = if is_shifted {
        walk.rest_in_spaces(line, walk.column())
    } else {
        walk.rest(line)
    };
    let is_empty = rest.trim_matches([' ', '\t', '\r', '\n']).is_empty();
    if !has_marker && is_empty {
        let is_quote = gone.contains(&Level::Quote) && has_all;
        return if is_quote {
            // A quote that comes in its place goes on through a blank line.
            before + change.rest.trim_end() + &rest
        } else {
            line.to_owned()
        };
    }
    if !has_all && !has_marker {
        return line.to_owned();
    }
    let levels = change.at..change.at + gone.len();
    let is_marker = has_marker && levels.into_iter().any(|level| starts(piece, level));
    let new = if is_marker {
        &change.first
    } else {
        &change.rest
    };
    // The gap after a marker without text goes with it.
    let rest = if is_marker && is_empty && new.is_empty() {
        rest.trim_start_matches([' ', '\t'])
    } else {
        &rest
    };
    [before.as_str(), new, rest].concat()
}
