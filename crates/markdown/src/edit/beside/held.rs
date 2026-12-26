//! A text whose formulas have signs that hold them whatever stands beside them, and the way back from it.

use std::ops::Range;

use nagira_core::ByteRange;

use super::formula::{Formula, Given};
use super::search::{Search, Signed, is_in_label};
use super::ticks::{rows, shortest_free, ticks_to_hold};
use crate::inline::{InlineKind, InlineRange, Signs};
use crate::math::is_escaped;

/// What can stand for a `$` that is text. Marks beside them read as beside a `$`.
pub(in crate::edit) const DOLLARS: [char; 8] = ['¤', '¢', '£', '¥', '₩', '₪', '₫', '€'];

/// Where parts of a text are in another one that has the same around them.
#[derive(Clone, Debug, Default)]
pub(in crate::edit) struct Moves(Vec<(Range<usize>, Range<usize>)>);

/// A text to edit in place of another one. Its formulas are the same, but for the signs.
#[derive(Clone, Debug)]
pub(in crate::edit) struct Held {
    pub text: String,
    /// Where all is that was in the text before.
    pub moves: Moves,
    formulas: Vec<Formula>,
    /// The length of the backtick rows around the formulas. No other row has it.
    ticks: usize,
    /// What stands for a `$` of the text, so that it makes no formula while an edit is worked out.
    pub dollar: Option<char>,
    /// Where the formula starts that counts as text.
    pub new: Option<usize>,
}

/// A text with the signs that it needs.
#[derive(Clone, Debug)]
pub(in crate::edit) struct Settled {
    pub text: String,
    /// Where all is that was in the text with the held formulas.
    pub moves: Moves,
    /// The formulas that were none before.
    pub others: Vec<Range<usize>>,
}

impl Moves {
    /// Where the place `at` is. One within a part goes to its end.
    pub fn at(&self, at: usize) -> usize {
        let before = self.0.partition_point(|(old, _)| old.start < at);
        let Some((old, new)) = before.checked_sub(1).map(|last| &self.0[last]) else {
            return at;
        };
        at.max(old.end) - old.end + new.end
    }

    /// Where `range` is. One that begins or ends within a part has all of it.
    pub fn range(&self, range: ByteRange) -> ByteRange {
        let (start, end) = (range.start as usize, range.end as usize);
        let before = self.0.partition_point(|(old, _)| old.start < start);
        let within = before.checked_sub(1).map(|last| &self.0[last]);
        let within = within.filter(|(old, _)| start < old.end && start < end);
        let first = within.map_or_else(|| self.at(start), |(_, new)| new.start);
        ByteRange::new(first as u32, self.at(end) as u32)
    }

    /// The same for texts with `length` more bytes before them.
    pub fn behind(mut self, length: usize) -> Self {
        for (old, new) in &mut self.0 {
            for range in [old, new] {
                *range = range.start + length..range.end + length;
            }
        }
        self
    }
}

impl Held {
    /// `text` with other signs around the formulas of `inlines`. `typed` is what an edit is going to put in.
    pub fn new(text: &str, inlines: &[InlineRange], typed: &[&str]) -> Self {
        let mut held = Self::empty(text, typed);
        for inline in inlines {
            if let InlineKind::Math { signs, .. } = &inline.kind {
                held.hold(text, usize_range(inline.range), *signs);
            }
        }
        held.finish(text)
    }

    /// As [`Held::new`], where also each `$` of the text is none. The formula that starts at `new` is text.
    pub fn without_dollars(
        text: &str,
        inlines: &[InlineRange],
        new: Option<usize>,
        typed: &[&str],
    ) -> Self {
        let mut held = Self::empty(text, typed);
        let texts = || [&[text], typed].concat().into_iter();
        let is_free = |dollar: &char| !texts().any(|text| text.contains(*dollar));
        held.dollar = DOLLARS.into_iter().find(is_free);
        let mut link_end = 0;
        for inline in inlines {
            let range = usize_range(inline.range);
            match &inline.kind {
                InlineKind::Math { signs, .. } if new != Some(range.start) => {
                    held.hold(text, range, *signs);
                }
                // The text of a link can be the label of a definition.
                InlineKind::Link { .. } => link_end = range.end,
                InlineKind::Text | InlineKind::Math { .. } if link_end <= range.start => {
                    held.hide_dollars(text, range);
                }
                _ => {}
            }
        }
        held.new = new.map(|new| held.moves.at(new));
        held.finish(text)
    }

    fn empty(text: &str, typed: &[&str]) -> Self {
        Self {
            text: String::with_capacity(text.len()),
            moves: Moves::default(),
            formulas: Vec::new(),
            ticks: ticks_to_hold(text, typed),
            dollar: None,
            new: None,
        }
    }

    /// Writes the formula in `range` of `text`.
    fn hold(&mut self, text: &str, range: Range<usize>, signs: Signs) {
        let formula = Formula::new(&text[range.clone()], range.clone(), signs, self.ticks);
        self.put(text, range, &formula.held(self.ticks));
        self.formulas.push(formula);
    }

    /// Writes `range` of `text` without a `$`.
    fn hide_dollars(&mut self, text: &str, range: Range<usize>) {
        let Some(dollar) = self.dollar else {
            return;
        };
        for (found, _) in text[range.clone()].match_indices('$') {
            let at = range.start + found;
            if !is_escaped(text, at) {
                self.put(text, at..at + 1, dollar.encode_utf8(&mut [0; 4]));
            }
        }
    }

    /// Writes `new` in place of `range` of `text`, behind all that is before that.
    fn put(&mut self, text: &str, range: Range<usize>, new: &str) {
        let from = self.moves.0.last().map_or(0, |(old, _)| old.end);
        self.text.push_str(&text[from..range.start]);
        let start = self.text.len();
        self.text.push_str(new);
        self.moves.0.push((range, start..self.text.len()));
    }

    fn finish(mut self, text: &str) -> Self {
        let from = self.moves.0.last().map_or(0, |(old, _)| old.end);
        self.text.push_str(&text[from..]);
        self
    }

    /// `typed` as an edit of the text has to put it in.
    pub fn typed(&self, typed: &str) -> String {
        self.dollar.map_or_else(
            || typed.to_owned(),
            |dollar| typed.replace('$', dollar.encode_utf8(&mut [0; 4])),
        )
    }

    /// The labels of the links of `text` that are their text too, each with the one that it is here. `inlines` are those that
    /// the text was made of.
    pub fn labels(&self, text: &str, inlines: &[InlineRange]) -> Vec<(String, String)> {
        let mut labels = Vec::new();
        for link in inlines {
            let range = usize_range(self.moves.range(link.range));
            let (old, new) = (&text[usize_range(link.range)], &self.text[range]);
            let is_link = matches!(link.kind, InlineKind::Link { .. });
            if !is_link || old == new {
                continue;
            }
            let label = |link: &str| {
                let link = link.strip_suffix("[]").unwrap_or(link);
                let inside = link.strip_prefix('[')?.strip_suffix(']')?;
                Some(without_quote_marks(inside))
            };
            labels.extend(label(old).zip(label(new)));
        }
        labels
    }

    /// Whether the text is the one it was made of.
    pub fn is_same(&self) -> bool {
        self.moves.0.is_empty() && self.dollar.is_none()
    }

    /// `after`, which an edit made of the text, with the signs that each formula had, or with others if it is none with
    /// them. `gone` is what of the text before the edit takes out. `read` gives the formulas of a text with these signs. A
    /// formula that no signs keep is text then, if `can_lose` is set. Else there is none for the edit.
    pub fn settle(
        &self,
        after: &str,
        gone: &Range<usize>,
        can_lose: bool,
        read: impl Fn(&str, Signed) -> Vec<Range<usize>>,
    ) -> Option<Settled> {
        let places = self.places(after, gone)?;
        let given = vec![Given::Own; places.len()];
        let search = Search {
            held: self,
            after,
            is_lost: vec![false; places.len()],
            free: self.free_ticks(after),
            places,
            read,
        };
        search.run(given, can_lose)
    }

    /// The length of the shortest row of backticks that neither `after` nor the TeX in it nor the old signs have.
    fn free_ticks(&self, after: &str) -> usize {
        let own = |row: Range<usize>| row.len() - usize::from(is_escaped(after, row.start));
        let lengths = rows(after).map(own).filter(|length| *length != self.ticks);
        let signs = self
            .formulas
            .iter()
            .map(|formula| formula.open.matches('`').count());
        shortest_free(&mut lengths.chain(signs).collect())
    }

    /// Where the formulas are in `after`, and which they are. `None` if one is missing that is not in `gone`.
    fn places<'a>(
        &'a self,
        after: &str,
        gone: &Range<usize>,
    ) -> Option<Vec<(Range<usize>, &'a Formula)>> {
        let rows = rows(after).filter(|row| {
            let is_own = after[..row.start].ends_with('$') || after[row.end..].starts_with('$');
            row.len() == self.ticks && is_own
        });
        let rows: Vec<Range<usize>> = rows.collect();
        let (pairs, rest) = rows.as_chunks::<2>();
        if !rest.is_empty() {
            return None;
        }
        let stays = |formula: &&Formula| {
            let own = &formula.range;
            own.end <= gone.start || gone.end <= own.start || gone.is_empty()
        };
        let mut left: Vec<&Formula> = self.formulas.iter().collect();
        if left.len() != pairs.len() {
            left.retain(stays);
        }
        if left.len() != pairs.len() {
            // A link whose text changes gets the old one as its label, with the formulas in it once more.
            let count = pairs.len().checked_sub(left.len())?;
            let copied = |first: usize| {
                let behind = left.len() - first;
                let end = self.formulas.len().checked_sub(behind)?;
                let copied = self.formulas.get(end.checked_sub(count)?..end)?;
                let is_copy = |(pair, formula): (&[Range<usize>; 2], &Formula)| {
                    let source = pair[0].start - 1..pair[1].end + 1;
                    is_in_label(after, &pair[0])
                        && after.get(source) == Some(&formula.held(self.ticks))
                };
                pairs[first..]
                    .iter()
                    .zip(copied)
                    .all(is_copy)
                    .then_some(copied)
            };
            let mut firsts = (0..=left.len()).rev();
            let (first, copied) = firsts.find_map(|first| Some((first, copied(first)?)))?;
            left.splice(first..first, copied);
        }
        if left.len() != pairs.len() {
            return None;
        }
        let place = |pair: &[Range<usize>; 2]| {
            let is_formula =
                after[..pair[0].start].ends_with('$') && after[pair[1].end..].starts_with('$');
            is_formula.then(|| pair[0].start - 1..pair[1].end + 1)
        };
        pairs
            .iter()
            .zip(left)
            .map(|(pair, formula)| Some((place(pair)?, formula)))
            .collect()
    }

    /// `after` with the signs `given`, and where the formulas are in it.
    pub(super) fn written(
        &self,
        after: &str,
        places: &[(Range<usize>, &Formula)],
        given: &[Given],
        free: usize,
    ) -> (Settled, Vec<Range<usize>>) {
        let mut out = String::with_capacity(after.len());
        let mut moves = Moves::default();
        let mut own = Vec::with_capacity(places.len());
        let mut at = 0;
        let push_text = |out: &mut String, moves: &mut Moves, text: Range<usize>| {
            let mut from = text.start;
            let dollars = self
                .dollar
                .iter()
                .flat_map(|dollar| after[text.clone()].match_indices(*dollar));
            for (found, dollar) in dollars {
                let old = text.start + found..text.start + found + dollar.len();
                out.push_str(&after[from..old.start]);
                moves.0.push((old.clone(), out.len()..out.len() + 1));
                out.push('$');
                from = old.end;
            }
            out.push_str(&after[from..text.end]);
        };
        for ((place, formula), given) in places.iter().zip(given) {
            push_text(&mut out, &mut moves, at..place.start);
            let sign = 1 + self.ticks;
            let inside = &after[place.start + sign..place.end - sign];
            let source = formula.written(inside, *given, free);
            own.push(out.len()..out.len() + source.len());
            moves
                .0
                .push((place.clone(), out.len()..out.len() + source.len()));
            out.push_str(&source);
            at = place.end;
        }
        push_text(&mut out, &mut moves, at..after.len());
        let settled = Settled {
            text: out,
            moves,
            others: Vec::new(),
        };
        (settled, own)
    }
}

/// `label` as a definition has it: the marks of a quote at the start of a line are no part of it.
fn without_quote_marks(label: &str) -> String {
    let mut lines = label.split_inclusive(['\r', '\n']);
    let first = lines.next().unwrap_or_default();
    let rest = lines.map(|line| line.trim_start_matches([' ', '\t', '>']));
    std::iter::once(first).chain(rest).collect()
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}
