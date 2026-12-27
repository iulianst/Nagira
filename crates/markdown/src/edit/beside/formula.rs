//! A formula with the signs that it had, with those that hold it, and with others.

use std::ops::Range;

use crate::edit::signs::is_blank_line;
use crate::inline::Signs;

/// Goes on both sides of TeX that signs of backticks alone would not hold.
const PAD: &str = ",";

/// A formula as it was, or the text of a link that is held as one.
#[derive(Clone, Debug)]
pub(super) struct Formula {
    pub range: Range<usize>,
    /// Whether it is the text of a link that is its label too. It has no other signs, since they would be another label.
    pub is_label: bool,
    pub open: String,
    /// The TeX as it is written, with the spaces beside backticks that are not read.
    inside: String,
    has_spaces: bool,
    is_padded: bool,
}

/// Which signs a formula gets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Given {
    Own,
    OneTick,
    /// Three at the start of a line could be a fence.
    TwoTicks,
    FreeTicks,
}

impl Formula {
    pub fn new(source: &str, range: Range<usize>, signs: Signs, ticks: usize) -> Self {
        let sign = match signs {
            Signs::Dollar => 1,
            Signs::Dollars => 2,
            Signs::Ticks(count) => 1 + count as usize,
        };
        let inside = &source[sign..source.len() - sign];
        Self {
            range,
            is_label: false,
            open: source[..sign].to_owned(),
            inside: inside.to_owned(),
            has_spaces: matches!(signs, Signs::Ticks(_))
                && !is_blank_line(inside)
                && has_both(inside, ' '),
            is_padded: needs_pad(inside, ticks),
        }
    }

    /// The text of a link, which is its label too, with a formula or a dollar sign in it.
    pub fn label(source: &str, range: Range<usize>, ticks: usize) -> Self {
        Self {
            range,
            is_label: true,
            open: String::new(),
            inside: source.to_owned(),
            has_spaces: false,
            is_padded: needs_pad(source, ticks),
        }
    }

    /// The formula within `ticks` backticks.
    pub fn held(&self, ticks: usize) -> String {
        let pad = if self.is_padded { PAD } else { "" };
        in_ticks(ticks, pad, &self.inside)
    }

    /// The formula with the signs `given`. `inside` is what is between the backticks: an edit can have given its lines
    /// other starts.
    pub fn written(&self, inside: &str, given: Given, free: usize) -> String {
        let pad = if self.is_padded { PAD.len() } else { 0 };
        let inside = &inside[pad..inside.len() - pad];
        let count = match given {
            Given::Own => {
                let close: String = self.open.chars().rev().collect();
                return [&self.open, inside, &close].concat();
            }
            Given::OneTick => 1,
            Given::TwoTicks => 2,
            Given::FreeTicks => free,
        };
        if self.has_spaces {
            return in_ticks(count, "", inside);
        }
        let has_tick = inside.starts_with('`') || inside.ends_with('`');
        let space = if has_tick || has_both(inside, ' ') {
            " "
        } else {
            ""
        };
        in_ticks(count, space, inside)
    }
}

/// Whether backticks beside `inside` would not be read as signs of their own. Three at the start of a line can be a fence.
fn needs_pad(inside: &str, ticks: usize) -> bool {
    let is_alone = ends_with_start(inside);
    inside.starts_with('`') || inside.ends_with('`') || is_alone && ticks > 2
}

fn in_ticks(count: usize, pad: &str, inside: &str) -> String {
    let ticks = "`".repeat(count);
    ["$", &ticks, pad, inside, pad, &ticks, "$"].concat()
}

/// Whether TeX starts and ends with `sign`. What the last line starts with is no end of it.
fn has_both(inside: &str, sign: char) -> bool {
    inside.starts_with(sign) && inside.ends_with(sign) && !ends_with_start(inside)
}

/// Whether the last line of `inside` has nothing but what a line starts with, so that the sign behind it is the first text
/// of that line.
fn ends_with_start(inside: &str) -> bool {
    let last = inside.rsplit(['\r', '\n']).next().unwrap_or(inside);
    last.len() < inside.len() && last.trim_start_matches([' ', '\t', '>']).is_empty()
}
