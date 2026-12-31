//! An empty row that is on the page but not in the document. Its first text is written with the line
//! breaks around it. If the caret leaves before that, nothing has changed.

use nagira_core::newline::LineEnding;
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{Edited, row_above, row_below};

use super::keys::Press;
use super::quotes::RowQuotes;
use super::{Page, Where};
use crate::document::Document;

/// What is written for the row, without its text.
#[derive(Clone, Debug)]
pub(super) struct NewRow {
    made: Replacement,
    /// Where the row is in the document with `made`.
    caret: u32,
    /// How deep in quotes it is.
    pub depth: usize,
    /// The quotes that it is shown in.
    pub quotes: RowQuotes,
}

impl Page {
    /// Shows the empty row that `made` would write, with the caret in it at `caret`.
    pub(super) fn open_row(&mut self, text: &str, made: Replacement, caret: u32) {
        let mut row = NewRow {
            made,
            caret,
            depth: 0,
            quotes: RowQuotes::default(),
        };
        let Some((page, written)) = self.with_row(text, &row) else {
            return;
        };
        let index = if let Some(piece) = page.active.place.field_piece() {
            row.depth = page.split.pieces[piece].quotes();
            let is_start = page.split.pieces.len() == self.split.pieces.len();
            row.quotes = page.quotes_of_new(&written, piece, is_start);
            Some(piece)
        } else {
            row.depth = page.row_depth(&written);
            row.quotes = page.row_quotes(&written);
            page.row_index(&written)
        };
        if let Some(index) = index {
            self.go_to(text, Where::New(index), self.caret());
            self.row = Some(row);
        }
    }

    /// The row with the caret, if it is not in the document. For a drawn block with the caret, it is the one below.
    fn new_row(&self, text: &str, ending: LineEnding) -> Option<NewRow> {
        match self.active.place {
            Where::New(_) => self.row.clone(),
            Where::Below(piece) | Where::On(piece) => {
                let mut at = self.spot(text, piece)?;
                at.ending = ending;
                let Edited { made, caret, .. } = row_below(at);
                Some(NewRow {
                    made,
                    caret,
                    depth: self.split.pieces[piece].quotes(),
                    quotes: RowQuotes::default(),
                })
            }
            _ => None,
        }
    }

    /// The row after the last block, if the caret is in it.
    fn row_at_end(&self, text: &str, ending: LineEnding) -> Option<NewRow> {
        let last = self.split.pieces.len().checked_sub(1)?;
        let mut at = self
            .spot(text, last)
            .filter(|_| self.active.place == Where::End)?;
        at.ending = ending;
        let Edited { made, caret, .. } = row_below(at);
        Some(NewRow {
            made,
            caret,
            depth: 0,
            quotes: RowQuotes::default(),
        })
    }

    /// The page and the document as they are once `row` is written.
    fn with_row(&self, text: &str, row: &NewRow) -> Option<(Self, String)> {
        let written = row.made.apply(text)?;
        let mut page = self.clone();
        page.update(&written, &row.made, row.caret);
        Some((page, written))
    }

    /// The edit that writes the row with `new` in it.
    pub(super) fn first_text(&self, text: &str, ending: LineEnding, new: &str) -> Option<Edited> {
        self.in_new_row(text, ending, |page, written, caret| {
            page.edited(written, ending, ByteRange::new(caret, caret), new)
        })
    }

    /// The edit that writes a row that is not in the document and then makes `edit` there. That gets the page and the text with the row,
    /// and the caret in it.
    pub(super) fn in_new_row(
        &self,
        text: &str,
        ending: LineEnding,
        edit: impl FnOnce(&Self, &str, u32) -> Option<Edited>,
    ) -> Option<Edited> {
        let row = self
            .new_row(text, ending)
            .or_else(|| self.row_at_end(text, ending))?;
        let (mut page, written) = self.with_row(text, &row)?;
        page.kept.formats = self.kept.formats;
        let edited = edit(&page, &written, row.caret)?;
        Some(Edited {
            made: together(text, &row.made, &edited.made)?,
            ..edited
        })
    }

    /// Handles a key on a row that is not in the document. Returns whether it was on one.
    pub(super) fn press_on_new_row(&mut self, doc: &Document, press: Press) -> bool {
        let (text, ending) = (doc.text(), doc.ending());
        let is_new = matches!(self.active.place, Where::New(_));
        match press {
            Press::Enter => {
                let Some(row) = self.new_row(text, ending) else {
                    return false;
                };
                if row.depth > 0
                    && let Some((made, caret)) = self.outside(text, ending, &row)
                {
                    self.open_row(text, made, caret);
                }
                true
            }
            Press::Backspace if is_new => {
                self.set_caret(text, self.active.caret);
                true
            }
            Press::Delete if is_new => {
                if let Some(piece) = self.beside(text, true) {
                    self.go_into(text, piece, true);
                }
                true
            }
            _ => is_new,
        }
    }

    /// The row one quote further out.
    fn outside(&self, text: &str, ending: LineEnding, row: &NewRow) -> Option<(Replacement, u32)> {
        // Above the first line of a quote, the row goes above the whole quote.
        if let Where::New(index) = self.active.place
            && let Some(mut at) = self.spot(text, index)
            && row.made.range.end <= self.split.pieces[index].content.start
        {
            at.ending = ending;
            if let Some(edited) = row_above(at, row.depth - 1) {
                return Some((edited.made, edited.caret));
            }
        }
        let (page, written) = self.with_row(text, row)?;
        let edited = page.pressed(&written, ending, Press::Enter)?;
        Some((together(text, &row.made, &edited.made)?, edited.caret))
    }
}

/// `first`, made in `text`, and `next`, made after it, as one.
fn together(text: &str, first: &Replacement, next: &Replacement) -> Option<Replacement> {
    let ByteRange { start, end } = first.range;
    let new_end = start + first.text.len() as u32;
    let from = start.min(next.range.start);
    let to = end + next.range.end.saturating_sub(new_end);
    let before = text.get(from as usize..start as usize)?;
    let after = text.get(end as usize..to as usize)?;
    let whole = Replacement {
        range: ByteRange::new(from, to),
        text: [before, &first.text, after].concat(),
    };
    whole.then(next)
}

#[cfg(test)]
mod tests;
