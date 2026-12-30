//! A `\` at the end of what an edit puts in. Alone it can escape what comes after it, and is not seen then.

use std::ops::Range;

use super::paragraph::Paragraph;
use super::shown::{IMAGE, Shown};
use super::{Edited, PieceKind, Split, changed};
use crate::inline::literals;
use crate::pieces::Piece;
use crate::table::{CellText, Grid};

/// What a `\` is in a text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Seen {
    /// The second of two that show as one.
    Escaped,
    /// It shows as it is written.
    Bare,
    /// It escapes what comes after it, so it does not show.
    Hidden,
}

/// Puts Markdown that ends with a `\` in the document with `insert`. Where that `\` would escape what comes after it, it
/// gets another one.
pub(super) fn insert_apart(
    text: &str,
    split: &Split,
    new: &str,
    insert: impl Fn(&str) -> Option<Edited>,
) -> Option<Edited> {
    // The rules look for another place or format for one that would not show. Two show, so they come where a letter does.
    let double = insert(&[new, "\\"].concat())?;
    let caret = double.caret as usize;
    let single = after(text, &double, caret - 1..caret, "", caret - 1);
    let is_seen = |edited: &Edited| {
        in_words(text, split, edited, edited.caret as usize, seen) != Some(Seen::Hidden)
    };
    Some(single.filter(is_seen).unwrap_or(double))
}

/// Whether `text` ends with a `\` that is not escaped by one before it.
pub(super) fn ends_in_bare(text: &str) -> bool {
    (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
}

/// `edited`, with `new` in place of `range` of the text after it. The caret is at `caret` then.
pub(super) fn after(
    text: &str,
    edited: &Edited,
    range: Range<usize>,
    new: &str,
    caret: usize,
) -> Option<Edited> {
    let Edited { made, kept, .. } = edited;
    // The edit leaves out text at its ends that was there before. `range` can have that, and the caret can be in it.
    let made_end = made.range.start as usize + made.text.len();
    let (start, end) = (
        range.start.min(made.range.start as usize).min(caret),
        range.end.max(made_end),
    );
    let text_after = made.apply(text)?;
    let (above, below) = (
        text_after.get(start..range.start)?,
        text_after.get(range.end..end)?,
    );
    let old = text.get(start..made.range.end as usize + end - made_end)?;
    let moved = |at: u32| {
        let at = at as usize;
        let is_behind = at >= range.end;
        (if is_behind {
            at - range.len() + new.len()
        } else {
            at
        }) as u32
    };
    Some(Edited {
        kept: kept.moved(moved),
        ..changed(old, start, &[above, new, below].concat(), caret - start)
    })
}

/// A paragraph, heading or cell, and a place in it.
pub(super) struct Words<'a> {
    pub paragraph: Paragraph<'a>,
    /// The place in the source of `paragraph`.
    pub at: usize,
    /// Set for the text of a cell in its table.
    cell: Option<&'a CellText>,
}

impl Words<'_> {
    /// The place in the document of `at`, a place in the source of the paragraph.
    pub fn outer(&self, at: usize) -> usize {
        let cell = self.cell.map(|cell| cell.outer(at as u32) as usize);
        cell.unwrap_or(self.paragraph.start + at)
    }

    /// The place in the source of the paragraph of `at`, a place in the document. `None` if it is in no such text.
    pub fn inner(&self, at: usize) -> Option<usize> {
        let inner = match self.cell {
            Some(cell) => cell.inner(at as u32) as usize,
            None => at.checked_sub(self.paragraph.start)?,
        };
        (self.outer(inner) == at).then_some(inner)
    }
}

/// What `then` gives for the paragraph, heading or cell with the place `at` of the text after `edited`. `None` where
/// that is in no such text. The edit can make another block of what it is in, so the document is read again.
pub(super) fn in_words<T>(
    text: &str,
    split: &Split,
    edited: &Edited,
    at: usize,
    then: impl FnOnce(&Words<'_>) -> T,
) -> Option<T> {
    let text = edited.made.apply(text)?;
    // The text of a cell is no document, and stays a cell.
    if let [cell] = split.pieces.as_slice()
        && cell.kind == PieceKind::Cell
    {
        let paragraph = of_cell(&text, split);
        return Some(then(&Words {
            paragraph,
            at,
            cell: None,
        }));
    }
    let mut split = split.clone();
    split.update(&text, &edited.made);
    let holds =
        |piece: &Piece| piece.content.start as usize <= at && at <= piece.content.end as usize;
    let index = split.pieces.iter().position(holds)?;
    let piece = &split.pieces[index];
    if piece.kind == PieceKind::Table {
        let cell = Grid::of(&text, piece)?.cell_at(at as u32)?;
        let cell = CellText::new(&text, cell.content);
        return Some(then(&Words {
            paragraph: of_cell(&cell.text, &split),
            at: cell.inner(at as u32) as usize,
            cell: Some(&cell),
        }));
    }
    if !piece.kind.has_words() {
        return None;
    }
    let paragraph = Paragraph::of(&text, &split, index);
    Some(then(&Words {
        at: at - paragraph.start,
        paragraph,
        cell: None,
    }))
}

fn of_cell<'a>(text: &'a str, split: &'a Split) -> Paragraph<'a> {
    Paragraph::from_source(text, Piece::of_cell(text), &split.definitions)
}

/// What the `\` right before the place in `words` is.
pub(super) fn seen(words: &Words<'_>) -> Seen {
    let Words { paragraph, at, .. } = words;
    let mut shown = paragraph.reading.shown.iter();
    let is_formula = |shown: &Shown<'_>| {
        shown.text == IMAGE && paragraph.source[shown.range.clone()].starts_with('$')
    };
    match shown.find(|shown| shown.range.end >= *at) {
        // A formula shows it. An image starts with `!`.
        Some(shown) if shown.range.end > *at && is_formula(shown) => Seen::Bare,
        Some(shown) if shown.range.end > *at => Seen::Hidden,
        Some(shown) if &paragraph.source[shown.range.clone()] == "\\\\" => Seen::Escaped,
        _ => Seen::Bare,
    }
}

/// Whether the place in `words` is inside a formula or a plain web address, which have no escapes.
pub(super) fn is_in_literal(words: &Words<'_>) -> bool {
    let Words { paragraph, at, .. } = words;
    let literals = literals(paragraph.source, &paragraph.piece, paragraph.definitions);
    literals
        .iter()
        .any(|range| range.start < *at && *at < range.end)
}
