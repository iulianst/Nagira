//! Finding the changes after which a block is open at its end, such as code without a closing fence. It would take in the
//! blocks below it, so that nothing could be said about the changes of those.

use std::ops::Range;

use super::super::Spot;
use super::draft::{Becomes, Step};
use crate::pieces::{Level, Piece, PieceKind, split};

/// Whether the last block of `step` would go on in what is below it, even if all items around it are gone.
pub(super) fn takes_in_below(at: Spot<'_>, step: &Step) -> bool {
    if step.pieces.end >= at.split.pieces.len() {
        return false;
    }
    let first = &at.split.pieces[step.pieces.start];
    let quotes = first
        .levels
        .iter()
        .rposition(|level| *level == Level::Quote);
    let quotes = quotes.map_or(0, |last| last + 1);
    if at.at_piece(step.pieces.end).shared_with_above() < quotes {
        return false;
    }
    match step.becomes {
        Becomes::Markdown => is_open(at, &step.pieces),
        _ => {
            step.level
                .as_ref()
                .is_some_and(|change| change.into.is_none())
                && at.is_open_at_end(&step.pieces)
        }
    }
}

/// Whether the text of the code in `pieces` has a block that is open at its end, such as `<!--`.
fn is_open(at: Spot<'_>, pieces: &Range<usize>) -> bool {
    let lines = at.split.pieces[pieces.clone()].iter().map(|piece| {
        let mut content = piece.content;
        let start = content.start as usize;
        let start = start + piece.line_prefix(at.text, start);
        content.start = content.end.min(start as u32);
        let own = Piece {
            content,
            ..piece.clone()
        };
        own.unprefixed(at.text)
    });
    let lines: Vec<_> = lines.collect();
    let below = "a";
    let text = [lines.join("\n").as_str(), "\n\n", below].concat();
    split(&text).pieces.last().is_none_or(|last| {
        last.kind != PieceKind::Paragraph || last.content.start as usize + below.len() != text.len()
    })
}
