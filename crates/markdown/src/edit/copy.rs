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
    let reading = read(at.text, at.piece(), &at.split.definitions);
    let picked = |place: &std::ops::Range<usize>| place.start < end && start < place.end;
    let mut places = reading.shown.iter().map(|shown| &shown.range);
    let Some(first) = places.clone().find(|place| picked(place)) else {
        return String::new();
    };
    let last = places.rfind(|place| picked(place)).unwrap_or(first);
    let (mut start, mut end) = (first.start, last.end);
    let (mut before, mut after) = (String::new(), String::new());
    for marks in reading.marks.iter().rev() {
        let (open, close) = (&marks.open, &marks.close);
        if end <= open.start || close.end <= start {
            continue;
        }
        let has_start = start <= open.end;
        let has_end = close.start <= end;
        match (has_start, has_end) {
            (true, true) => (start, end) = (start.min(open.start), end.max(close.end)),
            (false, true) if end > close.start => before.insert_str(0, &at.text[open.clone()]),
            (true, false) if start < open.end => after.push_str(&at.text[close.clone()]),
            _ => {}
        }
    }
    [before, lines(at, start, end), after].concat()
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
