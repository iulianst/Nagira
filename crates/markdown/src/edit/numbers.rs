//! Numbering a list again.

use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;

use super::block::draft::Draft;
use super::block::items::numbered;
use super::{Shifted, Spot};
use crate::pieces::{Item, Level, Split};

/// The largest number that Markdown reads.
const MAX_NUMBER: u64 = 999_999_999;

/// Gives the items of the numbered list with the caret the numbers from 1. Only the digits change, and the indent of
/// what is in an item whose marker gets longer or shorter. A list right under text gets a blank line above it when it
/// needs one. The text that is selected in `range` stays selected. `None` if the caret is in no numbered list, or nothing
/// changes.
#[must_use]
pub fn restart_numbers(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    range: ByteRange,
) -> Option<Shifted> {
    let list = List::find(text, ending, split, caret)?;
    list.count_from(1, range)
}

/// Whether [`restart_numbers`] could change something. That it would do harm is only found when it is made.
#[must_use]
pub fn can_restart(text: &str, split: &Split, caret: u32) -> bool {
    List::find(text, LineEnding::Lf, split, caret).is_some_and(|list| list.can_count_from(1))
}

/// As [`restart_numbers`], from the number after the last one that shows in the numbered list before this one, at the
/// same level and in the same quote or item. `None` also if there is no such list.
#[must_use]
pub fn continue_numbers(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    range: ByteRange,
) -> Option<Shifted> {
    let list = List::find(text, ending, split, caret)?;
    list.count_from(list.number_before()? + 1, range)
}

/// Whether [`continue_numbers`] could change something. That it would do harm is only found when it is made.
#[must_use]
pub fn can_continue(text: &str, split: &Split, caret: u32) -> bool {
    List::find(text, LineEnding::Lf, split, caret).is_some_and(|list| {
        let before = list.number_before();
        before.is_some_and(|number| list.can_count_from(number + 1))
    })
}

/// A numbered list.
#[derive(Clone, Copy, Debug)]
struct List<'a> {
    /// The piece that its first item starts in.
    first: Spot<'a>,
    /// Which of the levels around its text it is.
    level: usize,
    /// What follows its numbers. Another sign makes another list.
    sign: &'a str,
}

impl<'a> List<'a> {
    /// The innermost list with the caret.
    fn find(text: &'a str, ending: LineEnding, split: &'a Split, caret: u32) -> Option<Self> {
        let at = Spot::find(text, ending, split, caret)?;
        let mut levels = at.piece().levels.iter();
        let level = levels.rposition(|level| matches!(level, Level::Item(_)))?;
        number(at, level)?;
        let first = at.at_piece(at.item_pieces(level).start);
        let sign = first.marker(level)?.sign;
        let mut list = Self { first, level, sign };
        while list.has_item_above(list.first) {
            let above = first.at_piece(list.first.piece - 1);
            let above = first.at_piece(above.item_pieces(level).start);
            if above.marker(level)?.sign != sign {
                break;
            }
            list.first = above;
        }
        Some(list)
    }

    /// Whether an item at the same level, in the same quotes and items, ends above the one that starts in the piece.
    fn has_item_above(self, item: Spot<'_>) -> bool {
        let above = item.piece.checked_sub(1).map(|above| item.at_piece(above));
        above.is_some_and(|above| number(above, self.level).is_some())
            && item.shared_with_above() >= self.level
    }

    /// The first piece of each item, with the number that is written there.
    fn items(self) -> impl Iterator<Item = (Spot<'a>, Option<u64>)> {
        let mut item = Some(self.first);
        std::iter::from_fn(move || {
            let at = item.take()?;
            let marker = at.marker(self.level)?;
            if marker.sign != self.sign {
                return None;
            }
            let next = at.item_pieces(self.level).end;
            let next = (next < at.split.pieces.len()).then(|| at.at_piece(next));
            item = next
                .filter(|next| number(*next, self.level).is_some() && self.has_item_above(*next));
            Some((at, marker.number))
        })
    }

    /// The last number that shows in the list before this one.
    fn number_before(self) -> Option<u64> {
        let mut at = self.first;
        while at.piece > 0 && at.shared_with_above() >= self.level {
            at = at.at_piece(at.piece - 1);
            if let Some(number) = number(at, self.level) {
                return Some(number);
            }
        }
        None
    }

    /// Whether the items have other numbers than those from `first`, which can all be written.
    fn can_count_from(self, first: u64) -> bool {
        let mut is_other = false;
        let mut last = first;
        for ((_, written), number) in self.items().zip(first..) {
            is_other |= written != Some(number);
            last = number;
            // The number of items is not needed when it is small enough for sure.
            if is_other && number + self.first.split.pieces.len() as u64 <= MAX_NUMBER {
                return true;
            }
        }
        is_other && last <= MAX_NUMBER
    }

    fn count_from(self, first: u64, range: ByteRange) -> Option<Shifted> {
        if !self.can_count_from(first) {
            return None;
        }
        let mut steps = Vec::new();
        for ((item, written), number) in self.items().zip(first..) {
            if written != Some(number) {
                steps.push(numbered(item, self.level, number)?);
            }
        }
        Draft::whole(self.first, steps).make(range)
    }
}

/// The number that shows at the item at `level` around the piece.
fn number(at: Spot<'_>, level: usize) -> Option<u64> {
    match at.piece().levels.get(level)? {
        Level::Item(Item { number, .. }) => *number,
        Level::Quote => None,
    }
}
