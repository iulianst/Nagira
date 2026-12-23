//! How lines are written when the quotes and items around them change.

use std::ops::Range;

use super::super::{Spot, is_blank};
use super::starts;
use crate::indent::{TAB, Walk};
use crate::pieces::{Level, Piece, line_end, line_start};

/// A change of the levels around a piece: `drop` of them, from the one at `at`, go. The line that an
/// item starts on gets `first` in their place, and the other lines get `rest`. When none go, these are a new
/// level, and the first line of each piece gets `first`.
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
                    out.push_str(&spot.relevel_line(source, &change, line == start));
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

    /// `line` of the piece with its levels changed. `is_first` is set for the first line of its block.
    pub(in crate::edit) fn relevel_line(
        self,
        line: &str,
        change: &Relevel,
        is_first: bool,
    ) -> String {
        if change.drop == 0 && !change.first.is_empty() {
            self.with_level(line, change, is_first)
        } else {
            relevel_line(line, self.piece(), change, is_first)
        }
    }

    /// `line` of the piece in the new level of `change`.
    fn with_level(self, line: &str, change: &Relevel, is_first: bool) -> String {
        let piece = self.piece();
        let outer = &piece.levels[..change.at];
        let mut walk = Walk::new(line);
        let has_marker = is_first && piece.has_marker();
        let has_outer = walk.levels(outer.iter().copied(), has_marker);
        let own = if has_outer {
            walk.rest(line)
        } else {
            line.trim_start_matches([' ', '\t']).to_owned()
        };
        let is_empty = is_blank(&own);
        let is_quote = change.rest.contains('>');
        // Only a quote needs its marker on a blank line. A line of a paragraph can be without the levels.
        let stays = if is_empty && !is_first {
            !is_quote
        } else {
            !has_outer
        };
        if stays {
            return line.to_owned();
        }
        let mut before = if has_outer {
            walk.taken(line)
        } else {
            piece.level_prefix(self.text, change.at)
        };
        if is_empty && before.ends_with('>') {
            before.push(' ');
        }
        let new = if is_first {
            &change.first
        } else if is_empty && !own.starts_with([' ', '\t']) {
            change.rest.trim_end()
        } else {
            &change.rest
        };
        let mut column = Walk::new(&before);
        column.go_to(before.len());
        let is_shifted = (column.column() + new.len()) % TAB != walk.column() % TAB;
        let own = if has_outer && is_shifted {
            walk.rest_in_spaces(
                line,
                text_column(walk, &piece.levels[change.at..], has_marker),
            )
        } else {
            own
        };
        [before.as_str(), new, &own].concat()
    }
}

/// The column after `levels`, which `walk` is in front of. A tab after a marker there is as wide as its place says too.
fn text_column(mut walk: Walk<'_>, levels: &[Level], has_marker: bool) -> usize {
    walk.levels(levels.iter().copied(), has_marker);
    walk.column()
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
        walk.rest_in_spaces(line, text_column(walk, &inner[gone.len()..], has_marker))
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
