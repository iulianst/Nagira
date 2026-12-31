//! The quotes around the rows of the page.

use nagira_markdown::edit::Spot;
use nagira_render::Quotes;

use super::{Page, Slot, Where};

/// The quotes around the empty row with the caret.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RowQuotes {
    pub(super) own: Quotes,
    /// How many of its levels the row above is in too.
    above: usize,
}

/// All levels are shared with a row that is in the same place.
const ALL: usize = usize::MAX;

impl Page {
    /// Whether the piece is in a quote.
    pub(super) fn is_quoted(&self, piece: usize) -> bool {
        !self.quotes_around(piece).is_empty()
    }

    fn quotes_around(&self, piece: usize) -> Quotes {
        let piece = self.split.pieces.get(piece);
        piece.map_or_else(Quotes::default, |piece| Quotes::of(&piece.levels))
    }

    /// How many levels the piece is in together with the one above it.
    fn shared_with_above(&self, text: &str, piece: usize) -> usize {
        self.spot(text, piece).map_or(0, Spot::shared_with_above)
    }

    /// The quotes around a row, and which of them go on in the row below.
    pub(super) fn quotes_of(&self, text: &str, slot: Slot) -> Quotes {
        let Slot::Piece(piece) = slot else {
            return self.row_quotes(text).own;
        };
        let own = self.quotes_around(piece);
        if own.is_empty() {
            return own;
        }
        let below = piece + 1;
        if self.row_index(text) == Some(below) {
            let row = self.row_quotes(text);
            return own.above(row.own, row.above);
        }
        own.above(
            self.quotes_around(below),
            self.shared_with_above(text, below),
        )
    }

    /// The quotes around the empty row with the caret.
    pub(super) fn row_quotes(&self, text: &str) -> RowQuotes {
        let index = self.row_index(text);
        match self.active.place {
            Where::After(piece) | Where::Below(piece) => {
                let own = self.quotes_around(piece);
                self.row_beside(text, piece, own, index == Some(piece))
            }
            Where::New(index) => {
                let row = self.row.as_ref().map(|row| row.quotes).unwrap_or_default();
                // Writing the row can add an empty quote below it, which is not on the page yet.
                RowQuotes {
                    own: row.own.up_to(self.quotes_around(index)),
                    ..row
                }
            }
            Where::Row => {
                let index = index.unwrap_or_default();
                let below = self.split.pieces.get(index);
                // The blank line is in the piece above, or at the start of the one below.
                let is_above = below.is_some_and(|own| own.range.start <= self.active.caret);
                let piece = if is_above {
                    index
                } else {
                    index.saturating_sub(1)
                };
                let own = self.quotes_around(piece).outermost(self.row_depth(text));
                self.row_beside(text, piece, own, is_above)
            }
            _ => RowQuotes::default(),
        }
    }

    /// The quotes `own` of an empty row directly above `piece`, or directly below it, in the same place.
    fn row_beside(&self, text: &str, piece: usize, own: Quotes, is_above: bool) -> RowQuotes {
        if is_above {
            return RowQuotes {
                own: own.above(self.quotes_around(piece), ALL),
                above: self.shared_with_above(text, piece),
            };
        }
        let below = piece + 1;
        RowQuotes {
            own: own.above(
                self.quotes_around(below),
                self.shared_with_above(text, below),
            ),
            above: ALL,
        }
    }

    /// The quotes of an empty row that `piece` stands for, which is the row once it is written. If that `is_start`, the
    /// text below the row is in the same piece.
    pub(super) fn quotes_of_new(&self, text: &str, piece: usize, is_start: bool) -> RowQuotes {
        let own = self.quotes_of(text, Slot::Piece(piece));
        RowQuotes {
            own: if is_start { own.above(own, ALL) } else { own },
            above: self.shared_with_above(text, piece),
        }
    }
}

#[cfg(test)]
mod tests;
