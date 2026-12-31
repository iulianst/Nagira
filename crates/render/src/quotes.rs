//! Which of the levels around a block are quotes. Items of lists are levels too and take the same indent, so how deep a
//! block is does not say where its quotes begin.

use nagira_markdown::Level;

use crate::Item;

/// The quotes around a display item. A quote is known by its level: how many quotes and list items are around it. Those
/// from the 65th level on are left out: they begin far to the right of the page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Quotes {
    /// A bit for each level that is a quote, the outermost first.
    levels: u64,
    /// Those of them that the next display item is in too.
    goes_on: u64,
}

impl Quotes {
    /// The quotes among `levels`, as if nothing was below.
    #[must_use]
    pub fn of(levels: &[Level]) -> Self {
        let bits = levels.iter().zip(0..u64::BITS);
        let quotes = bits.filter(|(level, _)| matches!(level, Level::Quote));
        Self {
            levels: quotes.fold(0, |all, (_, bit)| all | 1 << bit),
            goes_on: 0,
        }
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.levels == 0
    }

    /// How many levels there are up to the innermost quote, with that one.
    #[must_use]
    pub fn depth(self) -> u32 {
        self.levels.bit_width()
    }

    /// The outermost `count` of these quotes, as if nothing was below.
    #[must_use]
    pub fn outermost(self, count: usize) -> Self {
        let bits = (0..u64::BITS).map(|bit| 1 << bit);
        let quotes = bits.filter(|bit| self.levels & bit != 0).take(count);
        Self {
            levels: quotes.fold(0, |all, bit| all | bit),
            goes_on: 0,
        }
    }

    /// These quotes with `below` right under them. The two are in the same quotes and items in the outermost `shared`
    /// levels.
    #[must_use]
    pub fn above(self, below: Self, shared: usize) -> Self {
        let shared = u32::try_from(shared).ok();
        let bits = shared.and_then(|shared| 1_u64.checked_shl(shared));
        let shared = bits.map_or(u64::MAX, |bit| bit - 1);
        Self {
            goes_on: self.levels & below.levels & shared,
            ..self
        }
    }

    /// The same, but none of them goes on that `below` is not in.
    #[must_use]
    pub fn up_to(self, below: Self) -> Self {
        Self {
            goes_on: self.goes_on & below.levels,
            ..self
        }
    }

    /// The level of each quote, counted from 0, and whether it goes on in the next display item.
    pub fn iter(self) -> impl Iterator<Item = (u32, bool)> {
        let has = |bits: u64, level: u32| bits & (1 << level) != 0;
        let levels = (0..self.depth()).filter(move |level| has(self.levels, *level));
        levels.map(move |level| (level, has(self.goes_on, level)))
    }
}

/// Puts a quote at `level` around `items`, which are all that is in it.
pub(crate) fn surround(items: &mut [Item], level: u32) {
    let Some(bit) = 1_u64.checked_shl(level) else {
        return;
    };
    let last = items.len().saturating_sub(1);
    for (index, item) in items.iter_mut().enumerate() {
        let quotes = match item {
            Item::Row(row) => &mut row.quotes,
            Item::Table(table) => &mut table.quotes,
        };
        quotes.levels |= bit;
        if index < last {
            quotes.goes_on |= bit;
        }
    }
}

#[cfg(test)]
mod tests;
