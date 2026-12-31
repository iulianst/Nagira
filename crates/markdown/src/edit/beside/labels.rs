//! Links whose text or label is the label of a definition. The definition has the signs of the formulas in it, so these
//! never change there.

use std::ops::Range;

use nagira_core::ByteRange;

use crate::edit::shown::{MarkKind, Marks, marks};
use crate::inline::InlineRange;
use crate::math::is_escaped;

/// Stand for a `$` and a backtick in a label that no rule may read, if the text has none of them.
const PRIVATE: std::ops::RangeInclusive<char> = '\u{e000}'..='\u{f8ff}';

/// What an edit is going to change, which tells how a link that is its own label is held.
#[derive(Clone, Copy, Debug)]
pub(super) enum Touched {
    /// Text in this range, or beside it if it is empty. A link with only a part of it is opened: it can get another label.
    Text(ByteRange),
    /// The links with some of this range. They keep their labels, written behind their text.
    Links(ByteRange),
}

/// How a link is held.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hold {
    /// As one unit, which no rule opens.
    Whole,
    /// With its text open. Its label is its text.
    Open,
    /// With its text open, and with a label behind it that no rule reads.
    Labeled,
}

/// A link with a dollar sign in its label.
#[derive(Clone, Debug)]
pub(super) struct LabelLink {
    pub marks: Marks,
    pub hold: Hold,
    /// The label as it is written.
    pub label: Range<usize>,
}

/// The links of `text` with a dollar sign in their labels, in order. `inlines` are those of the text.
pub(super) fn label_links(text: &str, inlines: &[InlineRange], touched: Touched) -> Vec<LabelLink> {
    if !text.contains('$') {
        return Vec::new();
    }
    let links = marks(text, inlines).into_iter();
    let links = links.filter(|marks| marks.kind == MarkKind::Link);
    links
        .filter_map(|marks| {
            let inside = marks.open.end..marks.close.start;
            let (label, hold) = match text.get(marks.close.clone())? {
                _ if !text[marks.open.clone()].starts_with('[') => return None,
                "]" | "][]" => (inside.clone(), touched.hold(&inside)),
                close if close.starts_with("][") => {
                    let label = marks.close.start + "][".len()..marks.close.end - "]".len();
                    (label, Hold::Labeled)
                }
                _ => return None,
            };
            let link = LabelLink { marks, hold, label };
            text[link.label.clone()].contains('$').then_some(link)
        })
        .collect()
}

impl Touched {
    /// How the link with the text `inside` is held, which is its label too.
    fn hold(self, inside: &Range<usize>) -> Hold {
        let (Self::Text(range) | Self::Links(range)) = self;
        let (start, end) = (range.start as usize, range.end as usize);
        let is_all = start <= inside.start && inside.end <= end;
        match self {
            Self::Links(_) if start < inside.end && inside.start < end => Hold::Labeled,
            Self::Text(_) if start < inside.end && inside.start < end && !is_all => Hold::Open,
            _ => Hold::Whole,
        }
    }
}

/// What is between brackets in `text` and has a dollar sign, where a label could be, in order.
pub(super) fn brackets(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut open = None;
    let signs = text.match_indices(['[', ']']);
    let pairs = signs.filter_map(move |(at, sign)| {
        if is_escaped(text, at) {
            return None;
        }
        if sign == "[" {
            open = Some(at + 1);
            return None;
        }
        open.take().map(|open| open..at)
    });
    pairs.filter(|inside| text[inside.clone()].contains('$'))
}

/// Two characters that none of `texts` has.
pub(super) fn private(texts: &[&str]) -> Option<[char; 2]> {
    let mut free = PRIVATE.filter(|sign| !texts.iter().any(|text| text.contains(*sign)));
    Some([free.next()?, free.next()?])
}

/// `label` as a definition has it: the marks of a quote at the start of a line are no part of it.
pub(super) fn without_quote_marks(label: &str) -> String {
    let mut lines = label.split_inclusive(['\r', '\n']);
    let first = lines.next().unwrap_or_default();
    let rest = lines.map(|line| line.trim_start_matches([' ', '\t', '>']));
    std::iter::once(first).chain(rest).collect()
}
