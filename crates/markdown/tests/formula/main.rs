//! Random edits of formulas: they change only the formula, and it stays one.

use nagira_core::history::Change;
use nagira_core::newline::{LineEnding, dominant, normalize};
use nagira_markdown::edit::{Edited, FormulaSpot, Spot, Written};
use nagira_markdown::{Cell, Grid, Signs, split};
use proptest::prelude::*;

mod again;
mod document;
mod looks;
mod outline;
mod typing;

use document::{changed, changes, document};
use outline::Outline;

/// The most formulas of a block that are looked for.
const MOST: usize = 12;

/// Calls `act` with each formula of `text`, by its number in the document.
fn each(text: &str, mut act: impl FnMut(usize, &FormulaSpot<'_>)) {
    let split = split(text);
    let mut count = 0;
    let ending = dominant(text);
    for piece in 0..split.pieces.len() {
        let at = Spot {
            text,
            ending,
            split: &split,
            piece,
        };
        let grid = Grid::of(text, &split.pieces[piece]);
        let cells: Vec<Option<Cell>> = match &grid {
            Some(grid) => grid.cells().map(Some).collect(),
            None => vec![None],
        };
        for cell in cells {
            let cell = grid.as_ref().zip(cell);
            for index in 0..MOST {
                let Some(formula) = FormulaSpot::new(at, cell, index) else {
                    break;
                };
                act(count, &formula);
                count += 1;
            }
        }
    }
}

/// `tex` without spaces and line breaks.
fn letters(tex: &str) -> String {
    tex.split_whitespace().collect()
}

/// The TeX of a formula, its signs and its place.
type Formula = (String, Option<Signs>, (u32, u32));

/// The formulas of `text`.
fn formulas(text: &str) -> Vec<Formula> {
    let mut all = Vec::new();
    each(text, |_, formula| {
        let range = formula.range();
        all.push((
            formula.tex().to_owned(),
            formula.signs(),
            (range.start, range.end),
        ));
    });
    all
}

/// Makes the edits of formula `number` one after the other, and checks each.
fn check(
    text: &str,
    number: usize,
    first: Option<Signs>,
    edits: &[document::Change],
) -> Result<(), String> {
    let mut text = text.to_owned();
    let all = formulas(&text);
    let number = number % all.len().max(1);
    let Some((mut tex, signs, _)) = all.get(number).cloned() else {
        return Ok(());
    };
    let first = signs.and(first.or(signs));
    for edit in edits {
        let (new, caret) = changed(&tex, edit);
        let written = write(&text, number, first, &new, caret);
        let after = check_one(&text, number, (&tex, &new, caret), written)
            .map_err(|what| format!("{what}: {new:?} (first {first:?}) in {text:?}, {number}"))?;
        match after {
            After::Same => {}
            After::Gone => return Ok(()),
            After::Changed(after, shown) => (text, tex) = (after, shown),
        }
    }
    Ok(())
}

/// Whether `after` is `text` without `range`, and at most without the marks and spaces right beside it. What is beside it
/// can read otherwise then, as it can without a letter.
fn is_cut(text: &str, (start, end): (u32, u32), after: &str) -> bool {
    let (before, rest) = (&text[..start as usize], &text[end as usize..]);
    // A quote mark goes with a line that is empty then.
    let is_mark = |char: char| "*_~> \t\r\n".contains(char);
    let (first, last) = (
        before.trim_end_matches(is_mark),
        rest.trim_start_matches(is_mark),
    );
    let has_ends = after.starts_with(first) && after.ends_with(last);
    let between = after.get(first.len()..after.len().saturating_sub(last.len()));
    has_ends && between.is_some_and(|between| between.chars().all(is_mark))
}

/// What an edit left.
enum After {
    Same,
    Gone,
    /// The text, and the TeX that shows.
    Changed(String, String),
}

/// Writes `tex` in the formula `number` of `text`.
fn write(text: &str, number: usize, first: Option<Signs>, tex: &str, caret: usize) -> Written {
    let mut written = None;
    each(text, |index, formula| {
        if index == number {
            written = Some(formula.write(first, tex, caret));
        }
    });
    written.expect("the formula is there")
}

/// Checks an edit that was to make `new` of the TeX, where `old` was shown, with the caret at byte `caret` of `new`.
fn check_one(
    text: &str,
    number: usize,
    (old, new, caret): (&str, &str, usize),
    written: Written,
) -> Result<After, String> {
    let (edited, now, shown) = match written {
        Written::Refused => return Ok(After::Same),
        Written::Edited { edited, now, shown } => (edited, now, shown),
        Written::Emptied(edited) => {
            let after = undone(text, &edited)?;
            let is_right = has_all_others(text, &after, number)
                || is_cut(text, formulas(text)[number].2, &after);
            return if is_right {
                Ok(After::Gone)
            } else {
                Err(format!("other formulas in {after:?}"))
            };
        }
    };
    let after = undone(text, &edited)?;
    let (tex, signs, (start, end)) = formulas(text)[number].clone();
    let made = &edited.made;
    let is_empty = made.text.is_empty() && made.range.is_empty();
    let is_inside = start <= made.range.start && made.range.end <= end;
    // An edit of a `math` block can make its fences longer.
    if !is_empty && !is_inside && signs.is_some() {
        return Err(format!("{made:?} is outside"));
    }
    let written = formulas(&after).get(number).cloned();
    let written = written.filter(|written| written.0 == now);
    let Some((_, signs_now, place)) = written else {
        return Err(format!("not {now:?} in {after:?}"));
    };
    // The lines that stay keep what they start with. Beside backticks a space can come or go, and what waited can come
    // along.
    let sign = match signs {
        Some(Signs::Dollar) => 1,
        Some(Signs::Dollars) => 2,
        _ => 0,
    };
    if sign > 0 && signs == signs_now && shown.is_none() && old == tex {
        let source = |text: &str, (start, end): (u32, u32)| {
            text[start as usize + sign..end as usize - sign].to_owned()
        };
        let (before, behind) = same_lines(&tex, new);
        let (written, written_behind) = same_lines(&tex, &now);
        let (first, last) = same_lines(&source(text, (start, end)), &source(&after, place));
        // The first line has nothing before it that could stay.
        let later = tex.matches('\n').count().min(now.matches('\n').count());
        if first < before.min(written) || last < behind.min(written_behind).min(later) {
            return Err(format!("{made:?} is more than what changed"));
        }
    }
    let (was, is) = (Outline::of(text, number), Outline::of(&after, number));
    if was.out != is.out {
        return Err(format!("{:?} was {:?} in {after:?}", is.out, was.out));
    }
    let (tex, caret) = shown.unwrap_or_else(|| {
        let before = normalize(&new[..caret], LineEnding::Lf);
        (normalize(new, LineEnding::Lf), before.len())
    });
    let (_, place) = edited.made.clone().apart_at(text, edited.caret);
    let mut is_right = now != tex;
    each(&after, |index, formula| {
        is_right |= index == number && formula.at(place) == caret && formula.place(caret) == place;
    });
    if !is_right {
        return Err(format!("the caret is at {place} of {after:?}"));
    }
    if signs.is_none() && now != tex {
        return Err(format!("{now:?} waits"));
    }
    Ok(After::Changed(after, tex))
}

/// How many lines of two texts are the same from their start, and from their end.
fn same_lines(old: &str, new: &str) -> (usize, usize) {
    let lines = |text: &str| -> Vec<String> {
        let text = normalize(text, LineEnding::Lf);
        text.split('\n').map(str::to_owned).collect()
    };
    let (old, new) = (lines(old), lines(new));
    let same = |pair: &(&String, &String)| pair.0 == pair.1;
    let before = old.iter().zip(&new).take_while(same).count();
    let ends = old.iter().rev().zip(new.iter().rev());
    (before, ends.take_while(same).count())
}

/// The text after `edited`, which can be taken back.
fn undone(text: &str, edited: &Edited) -> Result<String, String> {
    let after = apply(text, edited)?;
    let mut back = after.clone();
    let is_back = Change::between(text, &after, 0).is_none_or(|change| change.revert(&mut back));
    if is_back && back == text {
        Ok(after)
    } else {
        Err("cannot be taken back".to_owned())
    }
}

/// Whether `after` still has all formulas of `text` but the one that went.
fn has_all_others(text: &str, after: &str, number: usize) -> bool {
    let (was, is) = (formulas(text), formulas(after));
    let mut left = is.iter();
    let mut others = was.iter().enumerate().filter(|(at, _)| *at != number);
    others.all(|(_, (tex, ..))| left.any(|found| found.0 == *tex))
}

fn apply(text: &str, edited: &Edited) -> Result<String, String> {
    let (made, caret) = edited.made.clone().apart_at(text, edited.caret);
    let after = made.apply(text).ok_or("the range does not fit")?;
    if after.is_char_boundary(caret as usize) {
        Ok(after)
    } else {
        Err(format!("caret {caret} in {after:?}"))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn writing_the_same_changes_nothing(text in document()) {
        each(&text, |_, formula| {
            for first in [None, Some(Signs::Dollar), Some(Signs::Dollars), Some(Signs::Ticks(1))] {
                let Written::Edited { edited, now, .. } = formula.write(first, formula.tex(), 0) else {
                    panic!("{:?} in {text:?}", formula.tex());
                };
                assert!(edited.made.range.is_empty() && edited.made.text.is_empty(), "{text:?}");
                assert_eq!(now, formula.tex(), "{text:?}");
            }
        });
    }

    #[test]
    fn an_edit_changes_only_its_formula(
        text in document(),
        number in 0_usize..8,
        first in prop::sample::select(vec![None, None, Some(Signs::Dollar), Some(Signs::Dollars), Some(Signs::Ticks(1))]),
        edits in changes(4),
    ) {
        check(&text, number, first, &edits).map_err(TestCaseError::fail)?;
    }
}
