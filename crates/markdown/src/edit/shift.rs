//! Moving items of a list one level in or out.

use std::ops::Range;

use nagira_core::ByteRange;

use super::levels::Relevel;
use super::{Edited, Spot};
use crate::pieces::Level;

/// What moving items makes of the text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shifted {
    /// The change, with the caret at the end of `range`.
    pub edited: Edited,
    /// Where the text that was selected is after it.
    pub range: ByteRange,
}

/// Pieces that are written again with other levels.
struct Part {
    /// The blank line that they need above them.
    above: String,
    pieces: Range<usize>,
    change: Relevel,
}

/// Nests the items at `level` that start in the pieces `items` under the item above them. They follow each
/// other in one list.
pub(super) fn nest(
    at: Spot<'_>,
    level: usize,
    items: &[usize],
    selected: ByteRange,
) -> Option<Shifted> {
    let first = at.at_piece(*items.first()?);
    let above = first.at_piece(first.item_before(level)?);
    let Level::Item(parent) = above.piece().levels[level] else {
        return None;
    };
    let parent = " ".repeat(parent.width);
    // The list at the end of the item above goes on.
    let end = first.at_piece(first.piece - 1);
    let list = matches!(end.piece().levels.get(level + 1), Some(Level::Item(_)));
    let list = list.then(|| end.at_piece(end.item_pieces(level + 1).start));
    let mut parts = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let item = at.at_piece(*item);
        let marker = match list {
            Some(below) => below.marker_below(level + 1, index as u64 + 1)?,
            None => item.marker(level)?.first().further(index as u64),
        };
        parts.push(Part {
            above: String::new(),
            pieces: item.item_pieces(level),
            change: Relevel {
                at: level,
                drop: 1,
                first: [parent.as_str(), &marker.write()].concat(),
                rest: [parent.as_str(), &" ".repeat(marker.width())].concat(),
            },
        });
    }
    // `- a` over `  -` is a heading.
    let needs_blank = first.is_marker_alone(level) && list.is_none() && !first.is_apart();
    if needs_blank {
        parts[0].above = first.line_above(level);
    }
    let blank = parts[0].above.len() as u32;
    let mut shifted = write(at, &parts, selected);
    let start = first.block_start() as u32;
    shifted.edited.kept.blank = needs_blank.then(|| ByteRange::new(start, start + blank));
    Some(shifted)
}

/// Makes the items at `level` that start in the pieces `items` the ones after the item they are in. They
/// follow each other in one list.
pub(super) fn raise(
    at: Spot<'_>,
    level: usize,
    items: &[usize],
    selected: ByteRange,
) -> Option<Shifted> {
    let outer = level.checked_sub(1)?;
    let first = at.at_piece(*items.first()?);
    let Level::Item(parent) = first.piece().levels[outer] else {
        return None;
    };
    let around = first.item_pieces(outer);
    if around.start == first.piece {
        return None;
    }
    let mut parts = Vec::with_capacity(items.len() + 1);
    let mut end = first.piece;
    let mut width = parent.width;
    for (index, item) in items.iter().enumerate() {
        let marker = at
            .at_piece(around.start)
            .marker_below(outer, index as u64 + 1)?;
        let pieces = at.at_piece(*item).item_pieces(level);
        (end, width) = (pieces.end, marker.width());
        parts.push(Part {
            above: String::new(),
            pieces,
            change: Relevel {
                at: outer,
                drop: 2,
                first: marker.write(),
                rest: " ".repeat(width),
            },
        });
    }
    // What follows in the outer item goes on in the last one.
    if end < around.end {
        let runs_on = at.at_piece(end).runs_on_at(level);
        let change = Relevel {
            at: outer,
            drop: 1,
            first: " ".repeat(width),
            rest: " ".repeat(width),
        };
        parts.push(Part {
            above: if runs_on {
                at.line_above(outer)
            } else {
                String::new()
            },
            pieces: end..around.end,
            // With the same indent it stays as it is.
            change: if width == parent.width {
                Relevel::default()
            } else {
                change
            },
        });
    }
    Some(write(at, &parts, selected))
}

/// The change that writes `parts`, which follow each other.
fn write(at: Spot<'_>, parts: &[Part], selected: ByteRange) -> Shifted {
    let start = parts
        .first()
        .map_or(0, |part| at.at_piece(part.pieces.start).block_start());
    let mut end = start;
    let mut new = String::new();
    let ends = [selected.start as usize, selected.end as usize];
    let mut places = ends;
    for part in parts {
        new.push_str(&part.above);
        let next = at.split.pieces[part.pieces.end - 1].range.end as usize;
        let relevel = |place| at.relevel(end, part.pieces.clone(), place, |_| part.change.clone());
        for (place, was) in places.iter_mut().zip(ends) {
            if (end..next).contains(&was) {
                *place = start + new.len() + relevel(was).1;
            }
        }
        new.push_str(&relevel(end).0);
        end = next;
    }
    for (place, was) in places.iter_mut().zip(ends).filter(|(_, was)| *was >= end) {
        *place = start + new.len() + (was - end);
    }
    let [first, last] = places;
    Shifted {
        edited: Edited {
            caret: last as u32,
            ..at.changed(start..end, &new, 0)
        },
        range: ByteRange::new(first as u32, last as u32),
    }
}
