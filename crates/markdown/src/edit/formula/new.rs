//! A formula that is not in the document yet, or not any more.

use nagira_core::Replacement;
use nagira_core::newline::LineEnding;

use super::Written;
use crate::edit::signs::{Around, Choice, Tex, choose};
use crate::edit::{CellSpot, Edited, Spot, changed};
use crate::inline::Signs;
use crate::pieces::Split;
use crate::table::Grid;

/// What makes a new formula with the TeX `tex`, with the caret at byte `caret` of that. `comma` is the edit of `text` that
/// types a comma in its place, by the rules for typed text: they say what else changes there. `tex` has the empty first
/// and last lines that the formula gets. `Emptied` changes nothing: all of the TeX waits.
#[must_use]
pub fn write_new(
    text: &str,
    ending: LineEnding,
    split: &Split,
    comma: &Edited,
    first: Signs,
    tex: &str,
    caret: usize,
) -> Written {
    write(text, ending, split, comma, first, (tex, caret)).unwrap_or(Written::Refused)
}

fn write(
    text: &str,
    ending: LineEnding,
    split: &Split,
    comma: &Edited,
    first: Signs,
    (tex, caret): (&str, usize),
) -> Option<Written> {
    let (made, end) = comma.made.clone().apart_at(text, comma.caret);
    let with_comma = made.apply(text)?;
    let mut split = split.clone();
    split.update(&with_comma, &made);
    let place = (end as usize).checked_sub(1)?..end as usize;
    let at = Spot::find(&with_comma, ending, &split, end)?;
    let grid = Grid::of(&with_comma, at.piece());
    let cell = grid
        .as_ref()
        .and_then(|grid| Some(CellSpot::new(at, grid, grid.cell_at(end)?)));
    let around = match &cell {
        None => Around { at, place },
        Some(cell) => {
            let start = cell.inner(place.start as u32) as usize;
            let place = start..start + place.len();
            let at = cell.spot();
            Around { at, place }
        }
    };
    if around.at.text.get(around.place.clone()) != Some(",") {
        return None;
    }
    let tex = Tex::new(tex, ending, &around.prefix(), caret);
    let (given, at) = tex.shown();
    let form = match choose(&around, first, tex, None) {
        Choice::Written(form) => form,
        Choice::Empty => return Some(Written::Emptied(Edited::moved(made.range.start as usize))),
        Choice::None => return None,
    };
    let mut edited = around
        .at
        .changed(around.place.clone(), &form.source, form.caret);
    if let Some(cell) = &cell {
        edited = cell.write(edited)?;
    }
    let mut edited = as_one(text, &made, &with_comma, &edited)?;
    edited.kept = comma.kept.clone();
    Some(Written::of(edited, &form, around.at, (&given, at)))
}

/// The change of `text` that `first` and then `next` make. `between` is the text that `first` gives.
fn as_one(text: &str, first: &Replacement, between: &str, next: &Edited) -> Option<Edited> {
    let after = next.made.apply(between)?;
    let first_end = first.range.start + first.text.len() as u32;
    let start = first.range.start.min(next.made.range.start) as usize;
    let end = first_end.max(next.made.range.end) as usize;
    let rest = between.len() - end;
    let new = &after[start..after.len() - rest];
    Some(changed(
        &text[start..text.len() - rest],
        start,
        new,
        next.caret as usize - start,
    ))
}
