//! What copying takes from the formatted page: the Markdown source, with its marks in pairs.

use nagira_core::ByteRange;

use super::shown::read;
use super::{Spot, is_in_words};
use crate::pieces::line_end;

/// The source of `range` in the piece of `at`. Marks around all of it come with it, and one that is
/// only partly in it gets its other half, so that the copy has the format of what is copied. Its lines
/// come without the syntax of the quotes and items around them.
#[must_use]
pub fn source(at: Spot<'_>, range: ByteRange) -> String {
    let (start, end) = (range.start as usize, range.end as usize);
    if start >= end {
        return String::new();
    }
    if !is_in_words(at.piece(), range) {
        return lines(at, start, end);
    }
    let Some(picked) = pick(at, range, false) else {
        return String::new();
    };
    let lines = lines(at, picked.start, picked.end);
    [
        picked.before.as_str(),
        without_indent(&lines).as_str(),
        picked.after.as_str(),
    ]
    .concat()
}

/// The lines of a text without the indent of the first one that is not blank, if blank ones are before it.
/// After them it would make the line code.
fn without_indent(lines: &str) -> String {
    let words = lines.trim_start_matches([' ', '\t', '\r', '\n']);
    let blank = &lines[..lines.len() - words.len()];
    let start = blank.rfind(['\r', '\n']).map_or(blank.len(), |at| at + 1);
    [&blank[..start], words].concat()
}

/// What copying takes of a paragraph or heading: the text from `start` to `end`, between marks that the
/// rest of it leaves open.
pub(super) struct Picked {
    pub before: String,
    pub start: usize,
    pub end: usize,
    pub after: String,
}

/// `None` if nothing in `range` shows. With `has_start`, what is before the first letter comes too.
pub(super) fn pick(at: Spot<'_>, range: ByteRange, has_start: bool) -> Option<Picked> {
    let (start, end) = (range.start as usize, range.end as usize);
    let reading = read(at.text, at.piece(), &at.split.definitions);
    let picked = |place: &std::ops::Range<usize>| place.start < end && start < place.end;
    let mut places = reading.shown.iter().map(|shown| &shown.range);
    let first = places.clone().find(|place| picked(place))?;
    let last = places.rfind(|place| picked(place)).unwrap_or(first);
    let from = if has_start { start } else { first.start };
    let (mut start, mut end) = (from, last.end);
    let (mut before, mut after) = (String::new(), String::new());
    for marks in reading.marks.iter().rev() {
        let (open, close) = (&marks.open, &marks.close);
        if end <= open.start || close.end <= start {
            continue;
        }
        let is_from_start = start <= open.end;
        let has_end = close.start <= end;
        match (is_from_start, has_end) {
            (true, true) => (start, end) = (start.min(open.start), end.max(close.end)),
            (false, true) if end > close.start => before.insert_str(0, &at.text[open.clone()]),
            (true, false) if start < open.end => after.push_str(&at.text[close.clone()]),
            _ => {}
        }
    }
    Some(Picked {
        before,
        start,
        end,
        after,
    })
}

/// The text from `start` to `end`, without the prefix of the lines that start in it.
fn lines(at: Spot<'_>, start: usize, end: usize) -> String {
    let mut out = String::new();
    let mut line = at.after_prefix(start);
    while line < end {
        let next = line_end(at.text, line);
        out.push_str(&at.text[line..next.min(end)]);
        if next >= end || next == line {
            break;
        }
        line = next + at.piece().line_prefix(at.text, next);
    }
    out
}
