//! The source of a formula as lines, and what an edit of its TeX makes of them.

use std::ops::Range;

use nagira_core::newline::{LineEnding, is_break};

use crate::edit::signs::{Line, Tex, is_blank_line};
use crate::inline::Signs;
use crate::pieces::{Piece, line_end, trim_break};

/// How many lines are looked through for one that stayed, among those that changed.
const NEAR: usize = 64;

/// Where the TeX of a formula is in its source.
#[derive(Clone, Debug)]
pub(super) struct Source {
    /// All its lines, with the empty ones at its ends.
    lines: Vec<Place>,
    /// The lines that show: all but those.
    shown: Range<usize>,
    /// Where each of the lines that show starts in the TeX.
    starts: Vec<usize>,
    /// The TeX, with `\n` between its lines.
    pub tex: String,
    /// How many backticks are around it, if they have a space beside them that is not read.
    pub padded: Option<u32>,
}

/// A line of the source.
#[derive(Clone, Debug)]
struct Place {
    /// The line break before it and the quote marks and indents behind that. The first line has none.
    start: Range<usize>,
    text: Range<usize>,
}

/// The bytes that differ between two texts.
pub(super) struct Difference {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

impl Difference {
    pub fn of(old: &str, new: &str) -> Self {
        let same = |pair: &(char, char)| pair.0 == pair.1;
        let length = |pair: (char, char)| pair.0.len_utf8();
        let pairs = old.chars().zip(new.chars());
        let before: usize = pairs.take_while(same).map(length).sum();
        let pairs = old[before..].chars().rev().zip(new[before..].chars().rev());
        let after: usize = pairs.take_while(same).map(length).sum();
        Self {
            old: before..old.len() - after,
            new: before..new.len() - after,
        }
    }
}

impl Source {
    /// The lines of `source`, a formula in `piece` with these signs. Without signs, it is the code of a `math` block.
    pub fn new(source: &str, piece: &Piece, signs: Option<Signs>) -> Self {
        let (sign, ticks) = match signs {
            None => (0, 0),
            Some(Signs::Dollar) => (1, 0),
            Some(Signs::Dollars) => (2, 0),
            Some(Signs::Ticks(count)) => (1, count as usize),
        };
        let from = sign + ticks;
        let mut lines = lines(source, from..source.len() - from, piece, signs.is_none());
        let has_spaces = ticks > 0 && is_padded(source, &lines);
        if let [first, ..] = lines.as_mut_slice()
            && has_spaces
        {
            first.text.start += 1;
        }
        if let [.., last] = lines.as_mut_slice()
            && has_spaces
        {
            last.text.end -= 1;
        }
        let is_empty = |line: Option<&Place>| {
            line.is_some_and(|line| is_blank_line(&source[line.text.clone()]))
        };
        let mut shown = 0..lines.len();
        if signs.is_some() && shown.len() > 1 && is_empty(lines.first()) {
            shown.start += 1;
        }
        if signs.is_some() && shown.len() > 1 && is_empty(lines.last()) {
            shown.end -= 1;
        }
        let (mut tex, mut starts) = (String::new(), Vec::new());
        for line in &lines[shown.clone()] {
            if !starts.is_empty() {
                tex.push('\n');
            }
            starts.push(tex.len());
            tex.push_str(&source[line.text.clone()]);
        }
        Self {
            lines,
            shown,
            starts,
            tex,
            padded: has_spaces.then_some(ticks as u32),
        }
    }

    /// Where byte `at` of the TeX is in the source.
    pub fn place(&self, at: usize) -> usize {
        let line = self.line_of(at);
        self.lines[self.shown.start + line].text.start + at - self.starts[line]
    }

    /// The byte of the TeX that is at `place` of the source, or the next one before or after it.
    pub fn at(&self, place: usize) -> usize {
        let lines = &self.lines[self.shown.clone()];
        let line = lines.partition_point(|line| line.text.start <= place);
        let Some(line) = line.checked_sub(1) else {
            return 0;
        };
        self.starts[line] + place.min(lines[line].text.end) - lines[line].text.start
    }

    /// Whether the TeX starts on the line of the sign before it.
    pub fn is_beside_sign(&self) -> bool {
        self.shown.start == 0
    }

    /// Which line of the source each line of `tex` is. One that is written anew in the place of another counts as that.
    fn lines_of(&self, tex: &str) -> Vec<Option<usize>> {
        let old: Vec<&str> = self.tex.split('\n').collect();
        let mut new: Vec<&str> = tex.split('\n').collect();
        if let (Some(old), Some(new)) = (old.last(), new.last_mut())
            && new.strip_prefix(old).is_some_and(is_waiting)
        {
            *new = old;
        }
        let same = |(old, new): &(&&str, &&str)| old == new;
        let before = old.iter().zip(&new).take_while(same).count();
        let ends = old[before..].iter().rev().zip(new[before..].iter().rev());
        let after = ends.take_while(same).count();
        let mut next = before;
        let end = old.len() - after;
        let mut out: Vec<Option<usize>> = Vec::with_capacity(new.len());
        for (index, line) in new.iter().enumerate() {
            let left = new.len() - index;
            let own = if index < before {
                Some(index)
            } else if left <= after {
                Some(old.len() - left)
            } else {
                let near = &old[next..end.min(next + NEAR)];
                let found = near.iter().position(|old| old == line);
                let is_deleted = end - next >= left - after;
                let is_like = |old: &&str| is_deleted || has_same_end(old, line);
                let is_changed = near.first().is_some_and(is_like);
                found.or(is_changed.then_some(0)).map(|far| next + far)
            };
            if let Some(own) = own.filter(|_| left > after) {
                next = next.max(own + 1);
            }
            out.push(own.map(|own| self.shown.start + own));
        }
        out
    }

    fn line_of(&self, at: usize) -> usize {
        self.starts.partition_point(|&start| start <= at) - 1
    }

    /// The lines of `source` with `tex` in place of the TeX, with the caret at byte `caret` of that. The lines that stay
    /// keep what they start with. A new one gets `ending` and what the line before it starts with, or `prefix` below the
    /// first.
    pub fn with(
        &self,
        source: &str,
        tex: &str,
        caret: usize,
        ending: LineEnding,
        prefix: &str,
    ) -> Tex {
        let (tex, caret) = without_empty_lines(tex, caret);
        let start_of = |line: usize| &source[self.lines[line].start.clone()];
        let empty = |line: usize| Line {
            start: start_of(line).to_owned(),
            text: source[self.lines[line].text.clone()].to_owned(),
            is_edited: false,
        };
        let stayed = self.lines_of(&tex);
        let end = stayed.len() - 1;
        let mut lines: Vec<Line> = Vec::with_capacity(stayed.len());
        let mut place = (0, 0);
        let mut at = 0;
        // The line of the source that the last one is.
        let mut above = self.shown.start.checked_sub(1);
        for (text, own) in tex.split('\n').zip(stayed) {
            let start = match (lines.last(), own) {
                (None, _) => start_of(self.shown.start).to_owned(),
                (_, Some(own)) if own > self.shown.start => start_of(own).to_owned(),
                (Some(above), _) => {
                    let above = Some(&*above.start).filter(|start| !start.is_empty());
                    let above = above.unwrap_or(prefix).trim_start_matches(is_break);
                    [ending.as_str(), above].concat()
                }
            };
            if (at..=at + text.len()).contains(&caret) {
                place = (lines.len(), caret - at);
            }
            // What waits at the end is not in the source, and was not written by this edit.
            let is_same = own.is_some_and(|own| {
                let more = text.strip_prefix(&source[self.lines[own].text.clone()]);
                more.is_some_and(|more| {
                    more.is_empty() || lines.len() == end && ["\\", "$", "$\\"].contains(&more)
                })
            });
            // What was between it and the line above is gone.
            let is_moved = own.zip(above).is_some_and(|(own, above)| own != above + 1);
            lines.push(Line {
                start,
                text: text.to_owned(),
                is_edited: !is_same || is_moved,
            });
            above = own;
            at += text.len() + 1;
        }
        let mut out = Tex {
            lines,
            caret: place,
        };
        out.caret.0 += self.shown.start;
        out.lines.splice(0..0, (0..self.shown.start).map(empty));
        let last = self.shown.end..self.lines.len();
        out.lines.extend(last.map(empty));
        out
    }
}

/// Whether signs that are not in the source yet can be all of `text`, the end of the last line.
fn is_waiting(text: &str) -> bool {
    text.chars().all(|char| matches!(char, ' ' | '\\' | '$'))
}

/// Whether two lines start or end with the same character.
fn has_same_end(old: &str, new: &str) -> bool {
    old.chars().next() == new.chars().next() || old.chars().next_back() == new.chars().next_back()
}

/// `tex` without its empty lines, and where byte `caret` of it is then. They wait, so they are not in the source.
fn without_empty_lines(tex: &str, caret: usize) -> (String, usize) {
    let mut out = String::with_capacity(tex.len());
    let mut place = 0;
    let mut at = 0;
    for line in tex.split('\n') {
        let end = at + line.len();
        let is_empty = is_blank_line(line);
        if !is_empty {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
        if (at..=end).contains(&caret) {
            place = out.len() - if is_empty { 0 } else { end - caret };
        }
        at = end + 1;
    }
    (out, place)
}

/// The lines in `range` of `source`. The first one can have a prefix only if `is_whole` is set.
fn lines(source: &str, range: Range<usize>, piece: &Piece, is_whole: bool) -> Vec<Place> {
    let after_prefix = |line: usize| (line + piece.line_prefix(source, line)).min(range.end);
    let mut out = Vec::new();
    let mut start = range.start;
    let mut at = if is_whole {
        after_prefix(range.start)
    } else {
        range.start
    };
    loop {
        let next = line_end(source, at).min(range.end);
        let stop = trim_break(source, next).max(at);
        out.push(Place {
            start: start..at,
            text: at..stop,
        });
        if stop == next {
            return out;
        }
        start = stop;
        at = after_prefix(next);
    }
}

/// Whether inline code with these lines has a space at each end that is not read.
fn is_padded(source: &str, lines: &[Place]) -> bool {
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return false;
    };
    let is_long = if lines.len() > 1 {
        // The spaces at the start of a later line are not read, so one that has nothing else ends in none.
        !is_blank_line(&source[last.text.clone()])
    } else {
        first.text.len() > 1
    };
    is_long
        && source[first.text.clone()].starts_with(' ')
        && source[last.text.clone()].ends_with(' ')
}
