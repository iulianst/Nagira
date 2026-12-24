//! The blocks below the last one, once they are below the first.

use super::super::between::{fence, shared_with};
use super::super::levels::{Relevel, starts};
use super::super::{Spot, push_apart};
use super::{Cut, line_between, shared_between};
use crate::pieces::{Level, Piece, PieceKind};

impl Cut<'_> {
    /// The lines below the last block as they are below the first one, up to where they stay as they are.
    /// They follow `above`. Also gives where they end in the document.
    pub(super) fn below(&self, above: &str) -> (String, usize) {
        let (first, last) = (self.first, self.last);
        let pieces = &first.split.pieces;
        let from = last.block_end();
        let mut shared = shared_between(first, first.piece + 1, last.piece);
        let mut around = last.piece().levels.len();
        let moved_lines = |index: usize, change: Relevel| {
            let change = |_: &Piece| change.clone();
            first.relevel(from, index..index + 1, from, change).0
        };
        let mut out = moved_lines(last.piece, Moved::of(first, last, shared, around).blank);
        let mut to = last.piece().range.end as usize;
        // How many levels the piece above has together with the first.
        let mut above_shared = 0;
        for (index, piece) in pieces.iter().enumerate().skip(last.piece + 1) {
            shared = shared_with(first.piece(), piece, shared);
            around = shared_with(last.piece(), piece, around);
            let moved = Moved::of(first, last, shared, around);
            let is_moved = around > shared;
            let lines = moved_lines(index, moved.change.clone());
            let is_first = index == last.piece + 1;
            if is_first || !is_moved {
                // The items around the text above can be gone, and a list below them runs on with it then.
                let is_in_item = is_first || above_shared > moved.shared;
                let blank = line_between(
                    if is_first {
                        first
                    } else {
                        first.at_piece(index - 1)
                    },
                    &[above, &out].concat(),
                    &lines,
                    moved.shared,
                    is_in_item && starts(piece, around.max(shared)),
                );
                push_apart(&mut out, &blank);
            }
            above_shared = moved.shared;
            if !is_moved {
                break;
            }
            out.push_str(&lines);
            to = piece.range.end as usize;
            // The end of the item closed the code, and it is not there any more.
            let is_open = matches!(piece.kind, PieceKind::Code(Some(fence)) if !fence.closed);
            let is_last = index + 1 == pieces.len();
            let is_in_item = matches!(piece.levels.last(), Some(Level::Item(_)));
            if is_open && !is_last && is_in_item && piece.levels.len() == around {
                out.push_str(&closing_line(first.at_piece(index), &moved));
            }
        }
        (out, to)
    }
}

/// How the lines of a block that was in the containers of the last one are below the first.
pub(super) struct Moved {
    change: Relevel,
    /// The change for the blank lines right below the first block, which are only in the quotes that it is
    /// in too.
    blank: Relevel,
    /// How many levels it has together with the first.
    pub(super) shared: usize,
}

impl Moved {
    /// The levels from `shared` to `around` began in what is deleted. An item gives way to the one of the
    /// first block at its place, or goes. A quote stays.
    pub(super) fn of(first: Spot<'_>, last: Spot<'_>, shared: usize, around: usize) -> Self {
        let levels = &last.piece().levels;
        let is_item = |&index: &usize| matches!(levels[index], Level::Item(_));
        // The quotes around those items stay as they are.
        let at = (shared..around).find(is_item).unwrap_or(around.max(shared));
        let end = (shared..around)
            .rfind(is_item)
            .map_or(at, |index| index + 1);
        let (mut rest, mut own) = (String::new(), String::new());
        let mut same = shared;
        for (index, level) in levels.iter().enumerate().take(around).skip(shared) {
            let first_level = first.piece().levels.get(index).filter(|_| same == index);
            let written = match (level, first_level) {
                (Level::Item(_), Some(Level::Item(item))) => " ".repeat(item.width),
                (Level::Item(_), _) => String::new(),
                (Level::Quote, _) => "> ".to_owned(),
            };
            let is_same = first_level.is_some_and(|first| {
                matches!(first, Level::Quote) == matches!(level, Level::Quote)
            });
            if is_same {
                same += 1;
                own.push_str(&written);
            }
            if (at..end).contains(&index) {
                rest.push_str(&written);
            }
        }
        let relevel = |at, end: usize, rest| Relevel {
            at,
            drop: end.saturating_sub(at),
            first: String::new(),
            rest,
        };
        Self {
            change: relevel(at, end, rest),
            blank: relevel(shared, around, own),
            shared: same,
        }
    }
}

/// The closing fence of open code that is moved, as a line.
fn closing_line(at: Spot<'_>, moved: &Moved) -> String {
    let Some((_, closing)) = fence(at) else {
        return String::new();
    };
    let own = at.piece().level_prefix(at.text, moved.change.at);
    [&own, &moved.change.rest, &closing, at.ending.as_str()].concat()
}
