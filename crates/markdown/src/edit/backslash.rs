//! A `\` that is typed or pasted. Alone it can escape what comes after it, and is not seen then.

use super::paragraph::Paragraph;
use super::{Edited, PieceKind, Split, changed};
use crate::inline::formulas;
use crate::pieces::Piece;
use crate::table::{CellText, Grid};

/// What the last `\` before the caret is after an edit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Seen {
    /// The second of two that show as one.
    Escaped,
    /// It shows as it is written.
    Bare,
    /// It escapes what comes after it, so it does not show.
    Hidden,
}

/// Puts typed text in the document with `insert`, which takes Markdown. Each `\` is written twice, so that all of them
/// are seen, whatever is typed behind them. In code, in what shows as source and in a formula they stay as they are.
/// `split` has the pieces of `text`, the document before the edit.
#[must_use]
pub fn insert_typed(
    text: &str,
    split: &Split,
    new: &str,
    insert: impl Fn(&str) -> Option<Edited>,
) -> Option<Edited> {
    if new.contains('\\')
        && let Some(edited) = insert(&new.replace('\\', "\\\\"))
    {
        let is_text = |paragraph: &Paragraph<'_>, at| {
            seen(paragraph, at) == Seen::Escaped && !is_in_tex(paragraph, at)
        };
        if with_words(text, split, &edited, is_text) == Some(true) {
            return Some(edited);
        }
    }
    insert(new)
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
    let single = without_one(text, &double);
    let is_seen = |edited: &Edited| with_words(text, split, edited, seen) != Some(Seen::Hidden);
    Some(single.filter(is_seen).unwrap_or(double))
}

/// Whether `text` ends with a `\` that is not escaped by one before it.
pub(super) fn ends_in_bare(text: &str) -> bool {
    (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
}

/// `edited` without the `\` right before the caret. Text at an end that was there before is not in the edit, and the `\`
/// can be that.
fn without_one(text: &str, edited: &Edited) -> Option<Edited> {
    let Edited { made, caret, kept } = edited;
    let (at, made_end) = (*caret as usize, made.range.start as usize + made.text.len());
    let (start, more) = (
        (made.range.start as usize).min(at - 1),
        at.saturating_sub(made_end),
    );
    let mut new = made.apply(text)?.get(start..made_end + more)?.to_owned();
    new.remove(at - 1 - start);
    let old = text.get(start..made.range.end as usize + more)?;
    Some(Edited {
        kept: kept.clone(),
        ..changed(old, start, &new, at - 1 - start)
    })
}

/// What `then` gives for the paragraph, heading or cell with the last `\` before the caret after `edited`, and the place
/// right behind that `\` in its source. `None` where it is in no such text. The edit can make another block of what it
/// is in, so the document is read again.
fn with_words<T>(
    text: &str,
    split: &Split,
    edited: &Edited,
    then: impl FnOnce(&Paragraph<'_>, usize) -> T,
) -> Option<T> {
    let text = edited.made.apply(text)?;
    let at = text.get(..edited.caret as usize)?.rfind('\\')? + 1;
    // The text of a cell is no document, and stays a cell.
    if let [cell] = split.pieces.as_slice()
        && cell.kind == PieceKind::Cell
    {
        return Some(then(&of_cell(&text, split), at));
    }
    let mut split = split.clone();
    split.update(&text, &edited.made);
    let holds =
        |piece: &Piece| (piece.content.start as usize) < at && at <= piece.content.end as usize;
    let index = split.pieces.iter().position(holds)?;
    let piece = &split.pieces[index];
    if piece.kind == PieceKind::Table {
        let cell = Grid::of(&text, piece)?.cell_at(at as u32)?;
        let cell = CellText::new(&text, cell.content);
        let at = cell.inner(at as u32) as usize;
        return Some(then(&of_cell(&cell.text, &split), at));
    }
    if !piece.kind.has_words() {
        return None;
    }
    let paragraph = Paragraph::of(&text, &split, index);
    Some(then(&paragraph, at - paragraph.start))
}

fn of_cell<'a>(text: &'a str, split: &'a Split) -> Paragraph<'a> {
    Paragraph::from_source(text, Piece::of_cell(text), &split.definitions)
}

/// What the `\` right before byte `at` is.
fn seen(paragraph: &Paragraph<'_>, at: usize) -> Seen {
    let mut shown = paragraph.reading.shown.iter();
    match shown.find(|shown| shown.range.end >= at) {
        Some(shown) if shown.range.end > at => Seen::Hidden,
        Some(shown) if &paragraph.source[shown.range.clone()] == "\\\\" => Seen::Escaped,
        _ => Seen::Bare,
    }
}

/// Whether byte `at` is inside a formula, where a `\` is TeX.
fn is_in_tex(paragraph: &Paragraph<'_>, at: usize) -> bool {
    let formulas = formulas(paragraph.source, &paragraph.piece, paragraph.definitions);
    formulas
        .iter()
        .any(|range| range.start < at && at < range.end)
}
