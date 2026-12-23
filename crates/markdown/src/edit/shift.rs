//! Moving items of a list one level in or out.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::between::is_touched;
use super::levels::Relevel;
use super::lists::shows_the_same;
use super::{Edited, Kept, Spot, edited};
use crate::pieces::{Level, Split};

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

/// Items of one list, one after the other, that are selected.
struct Siblings {
    level: usize,
    /// The piece that each of them starts in.
    items: Vec<usize>,
}

/// Nests each item that `range` touches under the item above it, as Tab does. An item is touched when some of
/// its text is, or its place if it has none. What is nested in it goes with it, selected or not. Items next to
/// each other in a list stay so: when the first of them has no item above it, none of them moves. Blocks
/// outside of items stay. `None` if nothing moves.
#[must_use]
pub fn indent_between(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
) -> Option<Shifted> {
    shift_between(text, ending, split, range, nest)
}

/// Takes each item that `range` touches out of the item it is in, as Shift+Tab does. Which items those are is
/// as in [`indent_between`]. `None` if nothing moves.
#[must_use]
pub fn unindent_between(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
) -> Option<Shifted> {
    shift_between(text, ending, split, range, raise)
}

/// Makes `shift` of each list that `range` touches, from the top. Where an item comes to depends on the ones
/// above it, so each list is moved in the text that the ones before it left.
fn shift_between(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
    shift: impl Fn(Spot<'_>, usize, &[usize], ByteRange) -> Option<Shifted>,
) -> Option<Shifted> {
    let mut new = text.to_owned();
    let mut pieces = split.clone();
    let mut range = range;
    let mut blank = None;
    // The bytes before and after what changes.
    let mut same: Option<(usize, usize)> = None;
    let whole = Spot {
        text,
        ending,
        split,
        piece: 0,
    };
    for Siblings { level, items } in selected(whole, range) {
        // Moving items keeps the number of pieces, so `items` are the same ones in the new text.
        let at = Spot {
            text: &new,
            split: &pieces,
            piece: items[0],
            ..whole
        };
        let shifted = shift(at, level, &items, range);
        let Some(shifted) = shifted.filter(|shifted| shows_the_same(at, &shifted.edited)) else {
            continue;
        };
        let made = shifted.edited.made;
        let Some(next) = made.apply(&new) else {
            continue;
        };
        let (before, after) = same.unwrap_or((usize::MAX, usize::MAX));
        same = Some((
            before.min(made.range.start as usize),
            after.min(new.len() - made.range.end as usize),
        ));
        pieces.update(&next, &made);
        new = next;
        range = shifted.range;
        blank = blank.or(shifted.edited.kept.blank);
    }
    let (before, after) = same?;
    let changed = ByteRange::new(before as u32, (text.len() - after) as u32);
    let kept = Kept {
        blank,
        ..Kept::default()
    };
    Some(Shifted {
        edited: Edited {
            caret: range.end,
            ..edited(changed, new[before..new.len() - after].to_owned(), kept)
        },
        range,
    })
}

/// The items that `range` touches, without the ones nested in another of them.
fn selected(at: Spot<'_>, range: ByteRange) -> Vec<Siblings> {
    let pieces = &at.split.pieces;
    let before = pieces.partition_point(|piece| piece.range.end <= range.start);
    let after = pieces.partition_point(|piece| piece.range.start < range.end);
    let mut items: Vec<(usize, Range<usize>)> = Vec::new();
    for here in (before..after).map(|piece| at.at_piece(piece)) {
        let is_inside = items.last().is_some_and(|(_, last)| here.piece < last.end);
        if is_inside || !is_touched(here, range) {
            continue;
        }
        let is_item = |level: &Level| matches!(level, Level::Item(_));
        let Some(level) = here.piece().levels.iter().rposition(is_item) else {
            continue;
        };
        let item = here.item_pieces(level);
        // Text further down in an item can come after one that is nested in it.
        while items.pop_if(|(_, last)| last.start >= item.start).is_some() {}
        items.push((level, item));
    }
    let is_next = |(level, above): &(usize, Range<usize>),
                   (other, item): &(usize, Range<usize>)| {
        level == other && at.at_piece(item.start).item_before(*level) == Some(above.start)
    };
    let lists = items.chunk_by(is_next);
    lists
        .map(|list| Siblings {
            level: list[0].0,
            items: list.iter().map(|(_, item)| item.start).collect(),
        })
        .collect()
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
    if end < around.end {
        let has_moved = width != parent.width;
        parts.push(Part {
            above: if at.at_piece(end).runs_on_at(level) {
                at.line_above(outer)
            } else {
                String::new()
            },
            pieces: end..around.end,
            change: if has_moved {
                goes_on(outer, width)
            } else {
                Relevel::default()
            },
        });
    }
    Some(write(at, &parts, selected))
}

/// The change of what follows in the item at `outer`, which goes on in an item of `width` that came out of it.
fn goes_on(outer: usize, width: usize) -> Relevel {
    let indent = " ".repeat(width);
    Relevel {
        at: outer,
        drop: 1,
        first: indent.clone(),
        rest: indent,
    }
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
