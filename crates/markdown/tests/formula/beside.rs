//! Edits of the text beside formulas: these stay formulas.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_core::replacement::is_inside_crlf;
use nagira_markdown::edit::{
    CellSpot, Edited, Kept, Spot, delete, delete_between, insert, insert_on_row, read,
};
use nagira_markdown::{CellText, Grid, InlineKind, InlineRange, Piece, PieceKind, inlines, split};
use proptest::prelude::*;

use super::document::document;
use super::{formulas, is_in_brackets, letters, undone};

/// What is typed beside a formula. The marks can make it text, or take it in.
const TYPED: [&str; 18] = [
    "s", "s", "1", "é", " ", " ", ",", "(", "$", "$", "\\", "`", "*", "[", "!", "<", "|", "$y$",
];

/// An edit beside a formula.
#[derive(Clone, Debug)]
enum Edit {
    Type(&'static str),
    /// Deletes what is shown before the caret.
    Delete,
    /// Deletes up to the place that is this share of the text away.
    DeleteTo(f64),
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        4 => prop::sample::select(TYPED.to_vec()).prop_map(Edit::Type),
        2 => Just(Edit::Delete),
        1 => (0.0..1.0).prop_map(Edit::DeleteTo),
    ]
}

/// Makes `edit` at `caret` as the page does. Also gives what of the text goes.
fn made(text: &str, caret: u32, kept: &Kept, edit: &Edit) -> Option<(Edited, ByteRange)> {
    let split = split(text);
    let ending = dominant(text);
    let here = ByteRange::new(caret, caret);
    let spot = Spot::find(text, ending, &split, caret);
    let grid = spot.and_then(|spot| Grid::of(text, &split.pieces[spot.piece]));
    let cell = match (&grid, spot) {
        (Some(grid), Some(spot)) => Some(CellSpot::new(spot, grid, grid.cell_at(caret)?)),
        _ => None,
    };
    match (edit, spot) {
        (Edit::Type(new), None) => {
            let edited = insert_on_row(text, ending, &split, caret, new, kept)?;
            Some((edited, here))
        }
        (Edit::Type(new), Some(spot)) => {
            let edited = match &cell {
                None => insert(spot, here, new, kept),
                Some(cell) => cell.insert(here, new, kept),
            };
            Some((edited?, here))
        }
        (Edit::Delete, None) => None,
        (Edit::Delete, Some(spot)) => {
            let last = |text: &str, piece: &Piece, outer: &dyn Fn(u32) -> u32| {
                let shown = read(text, piece, &split.definitions).shown.into_iter();
                let mut ranges = shown.map(|shown| {
                    ByteRange::new(
                        outer(shown.range.start as u32),
                        outer(shown.range.end as u32),
                    )
                });
                ranges.rfind(|range| range.end <= caret)
            };
            let range = match grid.as_ref().and_then(|grid| grid.cell_at(caret)) {
                None => last(text, &split.pieces[spot.piece], &|at| at)?,
                Some(cell) => {
                    let cell = CellText::new(text, cell.content);
                    last(&cell.text, &cell.piece(), &|at| cell.outer(at))?
                }
            };
            let edited = match &cell {
                None => Some(delete(spot, range, kept)),
                Some(cell) => cell.delete(range, kept),
            };
            Some((edited?, range))
        }
        (Edit::DeleteTo(share), _) => {
            let mut end = caret as usize + ((text.len() - caret as usize) as f64 * share) as usize;
            while !text.is_char_boundary(end) || is_inside_crlf(text, end) {
                end -= 1;
            }
            let range = ByteRange::new(caret, end as u32);
            let edited = delete_between(text, ending, &split, range)?;
            Some((edited, range))
        }
    }
}

/// A formula as the parser reads it.
#[derive(Clone, Debug)]
struct Read {
    /// The TeX without spaces.
    tex: String,
    range: Range<usize>,
    /// How many letters are before and behind it in the text. Another formula can have the same TeX.
    before: usize,
    behind: usize,
    /// The link that has it in its text, if that is the label of a definition too.
    label: Option<Range<usize>>,
}

/// The formulas of `text`.
fn read_all(text: &str) -> Vec<Read> {
    let split = split(text);
    let mut out = Vec::new();
    let mut add = |inlines: Vec<InlineRange>, outer: &dyn Fn(u32) -> u32| {
        let mut link = 0..0;
        for inline in inlines {
            let range = outer(inline.range.start) as usize..outer(inline.range.end) as usize;
            if let InlineKind::Link { .. } = inline.kind {
                link = range.clone();
            }
            if let InlineKind::Math { tex, .. } = inline.kind {
                let tex = letters(&tex);
                let count = |text: &str| text.chars().filter(|char| char.is_alphabetic()).count();
                let (before, behind) = (count(&text[..range.start]), count(&text[range.end..]));
                // One with an address or another label ends in that.
                let inside = &text[range.end.min(link.end)..link.end];
                let is_label =
                    !inside.contains("](") && !inside.trim_end_matches("[]").contains("][");
                let label = (range.end <= link.end && is_label).then(|| link.clone());
                out.push(Read {
                    tex,
                    range,
                    before,
                    behind,
                    label,
                });
            }
        }
    };
    for piece in &split.pieces {
        let Some(grid) = Grid::of(text, piece) else {
            add(inlines(text, piece, &split.definitions), &|at| at);
            continue;
        };
        for cell in grid.cells() {
            let cell = CellText::new(text, cell.content);
            let inlines = inlines(&cell.text, &cell.piece(), &split.definitions);
            add(inlines, &|at| cell.outer(at));
        }
    }
    out
}

/// Where each of `was` is in `is`, in this order. Those before byte `edit` are looked for from the start, and the others
/// from the end. `None` if one is missing.
fn places(was: &[&Read], is: &[Read], edit: u32) -> Option<Vec<usize>> {
    let count = was.partition_point(|was| was.range.end <= edit as usize);
    let (mut first, mut last) = (0, is.len());
    let mut out = Vec::new();
    for was in &was[..count] {
        let at = first
            + is[first..]
                .iter()
                .position(|is| is.tex == was.tex && is.before == was.before)?;
        out.push(at);
        first = at + 1;
    }
    for was in was[count..].iter().rev() {
        last = first
            + is[first..last]
                .iter()
                .rposition(|is| is.tex == was.tex && is.behind == was.behind)?;
        out.insert(count, last);
    }
    Some(out)
}

/// `text` with each way to write the formula in `range`, whose TeX is `tex` as it is written, in the signs `open` that it
/// had or in backticks.
fn forms(text: &str, range: &Range<usize>, (open, tex): (&str, &str)) -> Vec<String> {
    let ticks = (1..6).map(|count| "`".repeat(count));
    let ticks = ticks.map(|ticks| (format!("${ticks}"), format!("{ticks}$")));
    let own = (open.to_owned(), open.chars().rev().collect());
    let signs = std::iter::once(own).chain(ticks);
    let forms = signs.map(|(open, close)| {
        [&text[..range.start], &open, tex, &close, &text[range.end..]].concat()
    });
    forms.collect()
}

/// The sign that opens a formula, and its TeX as it is written.
fn parts(source: &str) -> (&str, &str) {
    let inside = source.trim_start_matches('$').trim_start_matches('`');
    let sign = source.len() - inside.len();
    let close: String = source[..sign].chars().rev().collect();
    // The TeX of `$`$` is a backtick.
    let has_both = source.len() > 2 * sign && source.ends_with(&close);
    let sign = if has_both { sign } else { 1 };
    (&source[..sign], &source[sign..source.len() - sign])
}

/// Checks that all formulas of `text` are in `after`, but those in `gone` and the one at `new`, or that no signs could keep
/// them. Only those that need it have other signs.
fn check(text: &str, new: Option<u32>, gone: ByteRange, after: &str) -> Result<(), String> {
    let (was, is) = (read_all(text), read_all(after));
    let stays = |read: &&Read| {
        let is_gone =
            read.range.start < gone.end as usize && (gone.start as usize) < read.range.end;
        !is_gone && new != Some(read.range.start as u32)
    };
    let was: Vec<&Read> = was.iter().filter(stays).collect();
    for link in was.iter().filter_map(|was| was.label.clone()) {
        let is_inside = link.start < gone.end as usize && (gone.start as usize) < link.end;
        // Blanks around a label do not count.
        let letters = |text: &str| -> String { text.split_whitespace().collect() };
        if !is_inside && !letters(after).contains(&letters(&text[link.clone()])) {
            return Err(format!("{:?} is another link in {after:?}", &text[link]));
        }
    }
    let Some(places) = places(&was, &is, gone.start) else {
        return no_form(text, &was, gone.start, after);
    };
    for (was, place) in was.iter().zip(places) {
        let (old, new) = (&text[was.range.clone()], &after[is[place].range.clone()]);
        let ((open, _), (new_open, inside)) = (parts(old), parts(new));
        if open == new_open {
            continue;
        }
        let range = &is[place].range;
        let close: String = open.chars().rev().collect();
        let own = [
            &after[..range.start],
            open,
            inside,
            &close,
            &after[range.end..],
        ]
        .concat();
        let read = read_all(&own);
        let is_there = read.iter().any(|own| own.range.start == range.start);
        if is_there && read.len() == is.len() && read.iter().zip(&is).all(|(a, b)| a.tex == b.tex) {
            return Err(format!("{new:?} needs no other signs in {after:?}"));
        }
    }
    Ok(())
}

/// Checks that no signs keep the formula of `was` that is none in `after`.
fn no_form(text: &str, was: &[&Read], edit: u32, after: &str) -> Result<(), String> {
    let is = read_all(after);
    // No other signs are tried for one in a label.
    for was in was.iter().filter(|was| was.label.is_none()) {
        let source = &text[was.range.clone()];
        // What the edit did not write is as far from the start or from the end.
        let behind = (after.len() + was.range.start).checked_sub(text.len());
        let is_before = was.range.end <= edit as usize;
        let at = if is_before {
            Some(was.range.start)
        } else {
            behind
        };
        if let Some(at) = at {
            let range = at..at + source.len();
            // What comes behind `[a]` in brackets is the label of a link, and an image shows none.
            let is_label = after
                .get(..at)
                .and_then(|before| before.rsplit_once('['))
                .is_some_and(|(before, inside)| {
                    before.ends_with([']', '!']) && !inside.contains(']')
                });
            let is_one = is_label || is.iter().any(|is| is.range.start == at);
            if is_one || after.get(range.clone()) != Some(source) {
                continue;
            }
            for form in forms(after, &range, parts(source)) {
                let with_it = read_all(&form);
                let has_it = with_it
                    .iter()
                    .any(|is| is.range.start == at && is.tex == was.tex);
                if has_it && with_it.len() > is.len() {
                    return Err(format!(
                        "{source:?} is text in {after:?}, but {form:?} works"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether the line of byte `at` has nothing but what its block starts with.
fn is_on_blank_line(text: &str, at: usize) -> bool {
    let is_blank = |part: &str| part.chars().all(|char| " \t>".contains(char));
    let (before, behind) = text.split_at(at);
    let last = before.rsplit(['\r', '\n']).next();
    let next = behind.split(['\r', '\n']).next();
    last.is_none_or(is_blank) && next.is_none_or(is_blank)
}

/// Checks that a letter or a space changes no link that it leaves in the text as it is.
fn check_links(
    text: &str,
    caret: u32,
    kept: &Kept,
    typed: &str,
    after: &str,
) -> Result<(), String> {
    // A formula that is made of text or is text again can have a link in it, a letter can make HTML of one, and an
    // empty one goes.
    let has_more = read_all(after).len() > read_all(text).len();
    // Spaces and line breaks that come back with the text can make a blank line.
    let has_spaces = !(kept.before.is_empty() && kept.after.is_empty());
    if kept.new_formula.is_some()
        || has_more
        || has_spaces
        // Text on an empty line of an item can end the item (known issue 95).
        || is_on_blank_line(text, caret as usize)
        || text.contains(['<', '!'])
        || text.contains("[](")
    {
        return Ok(());
    }
    let links = |text: &str| {
        let split = split(text);
        let inlines = |piece| inlines(text, piece, &split.definitions);
        let inlines = split.pieces.iter().flat_map(inlines);
        inlines
            .filter(|inline| matches!(inline.kind, InlineKind::Link { .. }))
            .count()
    };
    let is_plain = ["s", "1", "é", " ", ","].contains(&typed);
    let (before, behind) = text.split_at(caret as usize);
    let is_kept = links(&[before, typed, behind].concat()) == links(text);
    if is_plain && is_kept && !is_in_brackets(before) && links(text) != links(after) {
        return Err(format!("other links in {after:?}"));
    }
    Ok(())
}

/// Checks that the letters are in the order that they were typed in.
fn check_letters(text: &str, gone: ByteRange, typed: &str, after: &str) -> Result<(), String> {
    let letters =
        |text: &str| -> String { text.chars().filter(|char| char.is_alphanumeric()).collect() };
    let (before, behind) = (&text[..gone.start as usize], &text[gone.end as usize..]);
    // The caret at the end of a link is before its address, but what is typed there goes behind that.
    if text.contains(']') {
        return Ok(());
    }
    if letters(after) == letters(&[before, typed, behind].concat()) {
        Ok(())
    } else {
        Err(format!("other letters in {after:?}"))
    }
}

/// Checks that a backslash that was just typed before `caret` stands for itself.
fn check_backslash(after: &str, caret: u32) -> Result<(), String> {
    let split = split(after);
    let Some(spot) = Spot::find(after, dominant(after), &split, caret) else {
        return Ok(());
    };
    let piece = &split.pieces[spot.piece];
    let is_words = |kind| matches!(kind, PieceKind::Paragraph | PieceKind::Heading(_));
    let is_in = |text: &str, piece: &Piece, caret: u32| {
        let mut shown = read(text, piece, &split.definitions).shown.into_iter();
        let caret = caret as usize;
        let is_escape = |range: &Range<usize>| text[range.clone()].starts_with('\\');
        shown.any(|shown| {
            let range = shown.range;
            range.start < caret && caret < range.end && is_escape(&range)
        })
    };
    let is_inside = match Grid::of(after, piece) {
        None => is_words(piece.kind) && is_in(after, piece, caret),
        Some(grid) => grid.cell_at(caret).is_some_and(|cell| {
            let cell = CellText::new(after, cell.content);
            (0..cell.text.len() as u32)
                .filter(|at| cell.text.is_char_boundary(*at as usize))
                .any(|at| cell.outer(at) == caret && is_in(&cell.text, &cell.piece(), at))
        }),
    };
    if is_inside {
        Err(format!("the backslash escapes in {after:?}"))
    } else {
        Ok(())
    }
}

/// Makes the edits one after the other, from right beside the formula `number` on.
fn check_all(text: &str, number: usize, is_before: bool, edits: &[Edit]) -> Result<(), String> {
    let all = formulas(text);
    let Some((_, Some(_), (start, end))) = all.get(number % all.len().max(1)) else {
        return Ok(());
    };
    let mut caret = if is_before { *start } else { *end };
    let (mut text, mut kept) = (text.to_owned(), Kept::default());
    for edit in edits {
        let Some((edited, gone)) = made(&text, caret, &kept, edit) else {
            return Ok(());
        };
        let after = undone(&text, &edited)
            .map_err(|what| format!("{what}: {edit:?} at {caret} of {text:?}"))?;
        let has_letters = |typed| check_letters(&text, gone, typed, &after);
        check(&text, kept.new_formula, gone, &after)
            .and_then(|()| match edit {
                Edit::Type(new) => {
                    has_letters(new).and_then(|()| check_links(&text, caret, &kept, new, &after))
                }
                Edit::Delete => has_letters(""),
                // This takes whole blocks and formulas, also if it ends in one.
                Edit::DeleteTo(_) => Ok(()),
            })
            .map_err(|what| format!("{what}: {edit:?} at {caret} of {text:?}"))?;
        (_, caret) = edited.made.clone().apart_at(&text, edited.caret);
        if matches!(edit, Edit::Type(new) if new.ends_with('\\')) {
            check_backslash(&after, caret)
                .map_err(|what| format!("{what}: {edit:?} of {text:?}"))?;
        }
        (text, kept) = (after, edited.kept);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_formula_stays_one_beside_edits(
        text in document(),
        number in 0_usize..8,
        is_before: bool,
        edits in prop::collection::vec(edit(), 1..5),
    ) {
        check_all(&text, number, is_before, &edits).map_err(TestCaseError::fail)?;
    }
}
