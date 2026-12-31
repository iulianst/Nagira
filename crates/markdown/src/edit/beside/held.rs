//! A text whose formulas have signs that hold them whatever stands beside them, and the way back from it.

use std::ops::Range;

use nagira_core::ByteRange;

use super::blocks::Found;
use super::formula::{Formula, Given};
use super::labels::{
    Hold, LabelLink, Touched, brackets, label_links, private, without_quote_marks,
};
use super::search::{Search, Signed};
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
    /// What stands for a sign, each with that sign: also in the labels that no rule may read.
    pub stand_ins: Vec<(char, char)>,
    /// The labels of definitions whose links have another one here, which is the second one.
    pub labels: Vec<(String, String)>,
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
    pub links: Vec<Range<usize>>,
}

impl Settled {
    /// Whether it has the links that the text with the held formulas has: `held`.
    pub fn has_links(&self, held: &[Range<usize>]) -> bool {
        let here = held
            .iter()
            .map(|link| self.moves.at(link.start)..self.moves.at(link.end));
        here.eq(self.links.iter().cloned())
    }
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
    /// `text` with other signs around the formulas of `inlines`. `typed` is what an edit is going to put in, and `touched` is
    /// what it changes.
    pub fn new(text: &str, inlines: &[InlineRange], touched: Touched, typed: &[&str]) -> Self {
        Self::empty(text, typed).with(text, inlines, touched, None)
    }

    /// As [`Held::new`], where also each `$` of the text is none. The formula that starts at `new` is text.
    pub fn without_dollars(
        text: &str,
        inlines: &[InlineRange],
        touched: Touched,
        new: Option<usize>,
        typed: &[&str],
    ) -> Self {
        let mut held = Self::empty(text, typed);
        let texts = std::iter::once(&text).chain(typed);
        let is_free = |dollar: &char| !texts.clone().any(|text| text.contains(*dollar));
        held.dollar = DOLLARS.into_iter().find(is_free);
        held.stand_ins
            .extend(held.dollar.map(|dollar| (dollar, '$')));
        held.with(text, inlines, touched, new)
    }

    fn empty(text: &str, typed: &[&str]) -> Self {
        let private = private(&[&[text], typed].concat());
        let signs = private.map(|signs| signs.into_iter().zip(['$', '`']));
        Self {
            text: String::with_capacity(text.len()),
            moves: Moves::default(),
            labels: Vec::new(),
            formulas: Vec::new(),
            ticks: ticks_to_hold(text, typed),
            dollar: None,
            stand_ins: signs.into_iter().flatten().collect(),
            new: None,
        }
    }

    /// Writes all of `text`.
    fn with(
        mut self,
        text: &str,
        inlines: &[InlineRange],
        touched: Touched,
        new: Option<usize>,
    ) -> Self {
        let links = label_links(text, inlines, touched);
        let mut next = links.iter().peekable();
        // The link that the next text can be in.
        let mut link: Option<&LabelLink> = None;
        // Where the last link ends whose text no `$` is hidden in, or that is held as one.
        let mut closed = 0;
        for inline in inlines {
            let range = usize_range(inline.range);
            if let Some(last) = link.take_if(|link| link.marks.close.start <= range.start) {
                self.put_label(text, last);
            }
            if range.start < closed {
                continue;
            }
            match &inline.kind {
                InlineKind::Link { .. } => {
                    match next.next_if(|link| link.marks.open.start == range.start) {
                        Some(own) if own.hold != Hold::Whole => link = Some(own),
                        Some(own) => {
                            self.hold_link(text, own);
                            closed = range.end;
                        }
                        // The text of this one is its address.
                        None if !text[range.clone()].starts_with('[') => closed = range.end,
                        None => {}
                    }
                }
                InlineKind::Math { signs, .. } if new != Some(range.start) => {
                    self.hold(text, range, *signs);
                }
                InlineKind::Text | InlineKind::Math { .. } => {
                    if new == Some(range.start) {
                        self.new = new;
                    }
                    self.hide_dollars(text, range);
                }
                _ => {}
            }
        }
        if let Some(last) = link {
            self.put_label(text, last);
        }
        self.finish(text, &links)
    }

    /// Writes what is left of `text` behind the last part.
    fn finish(mut self, text: &str, links: &[LabelLink]) -> Self {
        let from = self.moves.0.last().map_or(0, |(old, _)| old.end);
        self.text.push_str(&text[from..]);
        self.new = self.new.map(|new| self.moves.at(new));
        self.labels = self.labels(text, links);
        self
    }

    /// Writes the formula in `range` of `text`.
    fn hold(&mut self, text: &str, range: Range<usize>, signs: Signs) {
        let formula = Formula::new(&text[range.clone()], range.clone(), signs, self.ticks);
        self.put(text, range, &formula.held(self.ticks));
        self.formulas.push(formula);
    }

    /// Writes `link` of `text` with a formula for its text. What is beside that text is beside all of the link then.
    fn hold_link(&mut self, text: &str, link: &LabelLink) {
        let marks = &link.marks;
        let formula = Formula::label(&text[link.label.clone()], marks.whole(), self.ticks);
        let [open, close] = [&marks.open, &marks.close].map(|mark| &text[mark.clone()]);
        self.put(text, marks.open.clone(), "");
        let held = [open, &formula.held(self.ticks), close].concat();
        self.put(text, link.label.clone(), &held);
        self.put(text, marks.close.clone(), "");
        self.formulas.push(formula);
    }

    /// Writes the end of `link` with a label that no rule reads, if it has one behind its text.
    fn put_label(&mut self, text: &str, link: &LabelLink) {
        if link.hold == Hold::Labeled {
            let label = ["][", &self.unread(&text[link.label.clone()]), "]"].concat();
            self.put(text, link.marks.close.clone(), &label);
        }
    }

    /// `label` without a sign that a formula has.
    fn unread(&self, label: &str) -> String {
        let of_labels = self
            .stand_ins
            .iter()
            .filter(|(own, _)| Some(*own) != self.dollar);
        of_labels.fold(label.to_owned(), |label, (own, sign)| {
            label.replace(*sign, own.encode_utf8(&mut [0; 4]))
        })
    }

    /// All that could be the label of a definition, as that has it, and what it is here. Text in brackets that is no link can
    /// become one.
    fn labels(&self, text: &str, links: &[LabelLink]) -> Vec<(String, String)> {
        let kept = links.iter().filter_map(|link| {
            let label = &text[link.label.clone()];
            let own = match link.hold {
                Hold::Open => return None,
                Hold::Labeled => self.unread(label),
                Hold::Whole => {
                    Formula::label(label, link.label.clone(), self.ticks).held(self.ticks)
                }
            };
            Some((label, own))
        });
        let is_read = |inside: &Range<usize>| {
            let before = links.partition_point(|link| link.marks.open.start < inside.start);
            let link = before.checked_sub(1).map(|last| &links[last]);
            link.is_none_or(|link| match link.hold {
                Hold::Whole => link.marks.close.end <= inside.start,
                // The text of a short one is its label too.
                Hold::Labeled => link.label != *inside || inside.end <= link.marks.close.start,
                Hold::Open => true,
            })
        };
        let open = brackets(text).filter(is_read).map(|inside| {
            let here = self.moves.at(inside.start)..self.moves.at(inside.end);
            (&text[inside], self.text[here].to_owned())
        });
        let labels = kept.chain(open);
        labels
            .map(|(old, new)| (without_quote_marks(old), without_quote_marks(&new)))
            .collect()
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

    /// `typed` as an edit of the text has to put it in.
    pub fn typed(&self, typed: &str) -> String {
        self.dollar.map_or_else(
            || typed.to_owned(),
            |dollar| typed.replace('$', dollar.encode_utf8(&mut [0; 4])),
        )
    }

    /// Whether the text is the one it was made of.
    pub fn is_same(&self) -> bool {
        self.moves.0.is_empty() && self.dollar.is_none()
    }

    /// `after`, which an edit made of the text, with the signs that each formula had, or with others if it is none with
    /// them. `gone` is what of the text before the edit takes out. `read` gives the formulas and links of a text with these signs.
    /// A formula that no signs keep is text then, if `can_lose` is set. Else there is none for the edit.
    pub fn settle(
        &self,
        after: &str,
        gone: &Range<usize>,
        can_lose: bool,
        read: impl Fn(&str, Signed) -> Found,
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

    /// Where the formulas and held links are in `text`, and which they are. `None` if one is missing that is not in `gone`.
    fn places<'a>(
        &'a self,
        text: &str,
        gone: &Range<usize>,
    ) -> Option<Vec<(Range<usize>, &'a Formula)>> {
        let rows = rows(text).filter(|row| {
            let is_own = text[..row.start].ends_with('$') || text[row.end..].starts_with('$');
            row.len() == self.ticks && is_own
        });
        let rows: Vec<Range<usize>> = rows.collect();
        let (pairs, rest) = rows.as_chunks::<2>();
        if !rest.is_empty() {
            return None;
        }
        let all = &self.formulas;
        let mut left: Vec<&Formula> = all.iter().collect();
        if left.len() != pairs.len() {
            let before = all.partition_point(|formula| formula.range.end <= gone.start);
            let after = all.partition_point(|formula| formula.range.start < gone.end);
            let after = after.max(before);
            let (rest, last) = (all.len() - after, pairs.len());
            let within = pairs.get(before..last.checked_sub(rest)?)?;
            // A block that `gone` has only a part of can stay whole, with its formulas.
            let mut touched = all[before..after].iter();
            let mut stay = within.iter().map(|pair| {
                let source = letters(&text[pair[0].start..pair[1].end]);
                touched.find(|formula| letters(&formula.held(self.ticks)) == source)
            });
            let stay: Option<Vec<&Formula>> = stay.by_ref().collect();
            left.splice(before..after, stay?);
        }
        let place = |pair: &[Range<usize>; 2]| {
            let is_formula =
                text[..pair[0].start].ends_with('$') && text[pair[1].end..].starts_with('$');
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
            let sign_of = |sign: char| self.stand_ins.iter().find(|(own, _)| *own == sign);
            for (found, own) in after[text.clone()].char_indices() {
                let Some((_, sign)) = sign_of(own) else {
                    continue;
                };
                let old = text.start + found..text.start + found + own.len_utf8();
                out.push_str(&after[from..old.start]);
                moves.0.push((old.clone(), out.len()..out.len() + 1));
                out.push(*sign);
                from = old.end;
            }
            out.push_str(&after[from..text.end]);
        };
        for ((place, formula), given) in places.iter().zip(given) {
            push_text(&mut out, &mut moves, at..place.start);
            let sign = 1 + self.ticks;
            let inside = &after[place.start + sign..place.end - sign];
            let source = formula.written(inside, *given, free);
            let new = out.len()..out.len() + source.len();
            moves.0.push((place.clone(), new.clone()));
            own.push(new);
            out.push_str(&source);
            at = place.end;
        }
        push_text(&mut out, &mut moves, at..after.len());
        let settled = Settled {
            text: out,
            moves,
            others: Vec::new(),
            links: Vec::new(),
        };
        (settled, own)
    }
}

/// The held formula `source` without what its lines start with, and without the dollar signs at its ends.
fn letters(source: &str) -> String {
    let is_letter = |sign: &char| !sign.is_whitespace() && *sign != '>';
    let letters: String = source.chars().filter(is_letter).collect();
    letters.trim_matches('$').to_owned()
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}
