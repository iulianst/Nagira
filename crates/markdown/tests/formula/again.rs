//! A formula that went comes back when the next sign is typed in its place.

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, dominant, normalize};
use nagira_markdown::edit::{
    CellSpot, Edited, Kept, Spot, Written, insert, insert_on_row, write_new,
};
use nagira_markdown::{Grid, Signs, split};
use proptest::prelude::*;

use super::document::document;
use super::outline::Outline;
use super::{Formula, apply, formulas, is_in_brackets, letters, write};

/// The edit that types a comma at `caret`, as the page does for a letter.
fn comma(text: &str, caret: u32, kept: &Kept) -> Option<Edited> {
    let split = split(text);
    let ending = dominant(text);
    let at = ByteRange::new(caret, caret);
    let Some(spot) = Spot::find(text, ending, &split, caret) else {
        return insert_on_row(text, ending, &split, caret, ",", kept);
    };
    let Some(grid) = Grid::of(text, &split.pieces[spot.piece]) else {
        return insert(spot, at, ",", kept);
    };
    let cell = CellSpot::new(spot, &grid, grid.cell_at(caret)?);
    cell.insert(at, ",", kept)
}

/// Takes the formula `number` of `text` out and puts it in again.
fn check(text: &str, number: usize) -> Result<(), String> {
    let all = formulas(text);
    let Some((tex, Some(signs), (start, end))) = all.get(number % all.len().max(1)).cloned() else {
        return Ok(());
    };
    let number = number % all.len();
    let (before, behind) = (&text[..start as usize], &text[end as usize..]);
    let line = &before[before.rfind(['\r', '\n']).map_or(0, |at| at + 1)..];
    // Text after a label is an address, and after three backticks it is the name of a language. One `\` waits.
    let is_other = before.contains("]: ")
        || line.contains("```")
        || tex.trim() == "\\"
        || is_in_brackets(before);
    if is_other {
        return Ok(());
    }
    let Written::Emptied(gone) = write(text, number, Some(signs), "", 0) else {
        return Err("it stays".to_owned());
    };
    let left = apply(text, &gone)?;
    let (_, caret) = gone.made.apart_at(text, gone.caret);
    let Some(comma) = comma(&left, caret, &gone.kept) else {
        return Ok(());
    };
    // Where a letter would come to another place, by the rules for text, there is none for the formula either.
    let with_comma = [before, ",", behind].concat();
    if apply(&left, &comma)? != with_comma {
        return Ok(());
    }
    // Its signs can have kept text beside it from being a formula.
    let mut others = all.clone();
    others.remove(number);
    let ends = |text: &str, all: &[Formula]| -> Vec<usize> {
        let end = |formula: &Formula| match formula.2 {
            (_, end) if end <= start => end as usize,
            (start, _) => text.len() - start as usize,
        };
        all.iter().map(end).collect()
    };
    if ends(&with_comma, &formulas(&with_comma)) != ends(text, &others) {
        return Ok(());
    }
    // The first and the last line can be empty.
    let sign = if signs == Signs::Dollars { 2 } else { 1 };
    let source = normalize(&text[start as usize..end as usize], LineEnding::Lf);
    let inside = &source[sign..source.len() - sign];
    let is_empty = |line: Option<&str>| {
        line.is_some_and(|line| line.trim_matches([' ', '\t', '>']).is_empty())
    };
    let has_lines = signs == Signs::Dollars && inside.contains('\n');
    let has_first = has_lines && is_empty(inside.split('\n').next());
    let has_last = has_lines && is_empty(inside.rsplit('\n').next());
    let (first, last) = (
        if has_first { "\n" } else { "" },
        if has_last { "\n" } else { "" },
    );
    let new = [first, &tex, last].concat();
    let caret = first.len() + tex.len();
    let ending = dominant(text);
    let written = write_new(&left, ending, &split(&left), &comma, signs, &new, caret);
    let Written::Edited { edited, now, shown } = written else {
        return Err(format!("{written:?} in {left:?}"));
    };
    let again = apply(&left, &edited)?;
    // Spaces beside backticks do not come back. Each line gets the start of the first one, and can begin a block then.
    let is_same = |text: &str| (Outline::of(text, number).out, formulas(text).len());
    if again != text && shown.is_none() && is_same(&again) != is_same(text) {
        return Err(format!("{again:?} from {left:?}"));
    }
    if letters(&now) != letters(&tex) {
        return Err(format!("{now:?} was {tex:?}"));
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_formula_that_went_comes_back(text in document(), number in 0_usize..8) {
        check(&text, number).map_err(|what| TestCaseError::fail(format!("{what}: {number} of {text:?}")))?;
    }
}
