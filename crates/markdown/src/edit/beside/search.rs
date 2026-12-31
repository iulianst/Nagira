//! The search for the signs with which the parser reads each formula.

use std::ops::Range;

use super::blocks::Found;
use super::formula::{Formula, Given};
use super::held::{Held, Settled};

/// A text with more bytes is read less often.
const LONG: usize = 4096;
/// How many formulas get other signs one by one, for which a text is read a few times each. If more need some, all get the
/// last ones, and then as many as can get their own back.
const MOST_MENDED: usize = 3;
/// How many formulas are tried in place of the first one.
const MOST_TRIED: usize = 3;
/// How many formulas are given up one by one. After these it is half of the ones left each time.
const MOST_LOST: usize = 8;
/// How often a text is read to find which of several changed formulas can have shorter signs.
const MOST_READINGS: usize = 60;

/// Which signs the formulas of a text have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::edit) enum Signed {
    /// The ones that they had.
    Own,
    /// Some have other ones.
    Other,
}

/// The search for signs that keep all formulas.
pub(super) struct Search<'a, R> {
    pub held: &'a Held,
    pub after: &'a str,
    /// Where the formulas are in `after`.
    pub places: Vec<(Range<usize>, &'a Formula)>,
    /// Which of them no signs keep.
    pub is_lost: Vec<bool>,
    /// The shortest row of backticks that nothing has.
    pub free: usize,
    pub read: R,
}

/// A text with some signs, and which formulas are none in it that could be some.
struct Look {
    settled: Settled,
    missing: Vec<usize>,
}

impl<R: Fn(&str, Signed) -> Found> Search<'_, R> {
    /// The text after the edit with the signs `given`, or with others for as few formulas as it needs. If `can_lose` is set, a
    /// formula that none keep is text. Else there is none then.
    pub fn run(mut self, mut given: Vec<Given>, can_lose: bool) -> Option<Settled> {
        let mut look = self.look(&given);
        let is_needy: Vec<bool> = (0..given.len())
            .map(|index| look.missing.contains(&index))
            .collect();
        for _ in 0..MOST_MENDED {
            if look.missing.is_empty() {
                break;
            }
            // One can stand in the way of the one before it.
            let mut next = look.missing.iter().take(MOST_TRIED);
            let mended = next.find_map(|&index| Some((index, self.mend(&given, index)?)));
            let Some((index, (signs, better))) = mended else {
                break;
            };
            given[index] = signs;
            look = better;
        }
        if !look.missing.is_empty() {
            (given, look) = self.strongest(&is_needy, can_lose)?;
        } else if given.iter().filter(|given| **given != Given::Own).count() < 2 {
            // Shorter ones were tried for it.
            return Some(look.settled);
        }
        let settled = self.with_lost(&mut given, look.settled);
        let (_, settled) = self.with_fewer(given, settled);
        Some(settled)
    }

    /// `settled`, which is the text with the signs `given`, with the lost formulas that some signs keep after all.
    fn with_lost(&mut self, given: &mut Vec<Given>, mut settled: Settled) -> Settled {
        let lost = (0..given.len()).filter(|&index| self.is_lost[index]);
        let lost: Vec<usize> = lost.collect();
        let mut left = self.at_most(MOST_READINGS);
        // All of a part at once, and if that does not work, each half of it.
        let mut parts = vec![&lost[..]];
        while let Some(part) = parts.pop().filter(|_| left > 0) {
            for &index in part {
                self.is_lost[index] = false;
            }
            let found = match part {
                [] => continue,
                [index] => {
                    left = left.saturating_sub(3);
                    self.mend(given, *index).map(|(signs, look)| {
                        let mut given = given.clone();
                        given[*index] = signs;
                        (given, look)
                    })
                }
                _ => {
                    left = left.saturating_sub(1);
                    let mut given = given.clone();
                    for &index in part.iter().filter(|index| !self.is_label(**index)) {
                        given[index] = Given::FreeTicks;
                    }
                    let look = self.look(&given);
                    Some((given, look))
                }
            };
            if let Some((better, look)) = found.filter(|(_, look)| look.missing.is_empty()) {
                (*given, settled) = (better, look.settled);
                continue;
            }
            for &index in part {
                self.is_lost[index] = true;
            }
            if part.len() > 1 {
                let (first, second) = part.split_at(part.len() / 2);
                parts.extend([second, first]);
            }
        }
        settled
    }

    /// The text with the last signs for all formulas. One that is none with them is lost, since no signs keep it. If
    /// `can_lose` is not set, there is no text then.
    fn strongest(&mut self, is_needy: &[bool], can_lose: bool) -> Option<(Vec<Given>, Look)> {
        for count in 0.. {
            // A row of backticks can do harm too, so once only the formulas get one that are none without.
            let (mut given, mut look) = self.with_last(is_needy);
            if !look.missing.is_empty() {
                let (other, better) = self.with_last(&vec![true; is_needy.len()]);
                if better.missing.len() < look.missing.len() {
                    (given, look) = (other, better);
                }
            }
            if look.missing.is_empty() {
                return Some((given, look));
            }
            if !can_lose {
                break;
            }
            // The first one can be what takes the next one in.
            let lost = if count < self.at_most(MOST_LOST) {
                1
            } else {
                look.missing.len().div_ceil(2)
            };
            for index in look.missing.drain(..lost) {
                self.is_lost[index] = true;
            }
        }
        None
    }

    /// The text with the last signs for the formulas `is_changed` that are not lost, or with others for those that are none
    /// with them.
    fn with_last(&self, is_changed: &[bool]) -> (Vec<Given>, Look) {
        let last = |index: usize| {
            if is_changed[index] && !self.is_lost[index] && !self.is_label(index) {
                Given::FreeTicks
            } else {
                Given::Own
            }
        };
        let mut given: Vec<Given> = (0..is_changed.len()).map(last).collect();
        let mut look = self.look(&given);
        // A long row at the start of a line is a fence.
        for signs in [Given::TwoTicks, Given::OneTick, Given::Own] {
            if look.missing.is_empty() {
                break;
            }
            let mut other = given.clone();
            let formulas = look.missing.iter().filter(|index| !self.is_label(**index));
            for &index in formulas {
                other[index] = signs;
            }
            let better = self.look(&other);
            if better.missing.len() < look.missing.len() {
                (given, look) = (other, better);
            }
        }
        (given, look)
    }

    /// The signs for formula `index` with which the fewest others are none.
    fn mend(&self, given: &[Given], index: usize) -> Option<(Given, Look)> {
        if self.is_label(index) {
            return None;
        }
        let mut best: Option<(Given, Look)> = None;
        for signs in [Given::OneTick, Given::TwoTicks, Given::FreeTicks] {
            let mut given = given.to_vec();
            given[index] = signs;
            let look = self.look(&given);
            if look.missing.contains(&index) {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|(_, best)| look.missing.len() < best.missing.len())
            {
                let is_all = look.missing.is_empty();
                best = Some((signs, look));
                if is_all {
                    break;
                }
            }
        }
        best
    }

    /// `settled`, which is the text with the signs `given`, with the old signs or one backtick where the later ones made that
    /// possible.
    fn with_fewer(&self, mut given: Vec<Given>, mut settled: Settled) -> (Vec<Given>, Settled) {
        let mut left = self.at_most(MOST_READINGS);
        for signs in [Given::Own, Given::OneTick] {
            let is_longer = |index: &usize| !matches!(given[*index], Given::Own | Given::OneTick);
            let is_changed = |index: &usize| given[*index] != Given::Own;
            let all = 0..given.len();
            let changed: Vec<usize> = match signs {
                Given::Own => all.filter(is_changed).collect(),
                _ => all.filter(is_longer).collect(),
            };
            // All of a part at once, and if that does not work, each half of it.
            let mut parts = vec![&changed[..]];
            while let Some(part) = parts.pop().filter(|_| left > 0) {
                if part.is_empty() {
                    continue;
                }
                left -= 1;
                let mut fewer = given.clone();
                for &index in part {
                    fewer[index] = signs;
                }
                let look = self.look(&fewer);
                if look.missing.is_empty() {
                    (given, settled) = (fewer, look.settled);
                } else if part.len() > 1 {
                    let (first, second) = part.split_at(part.len() / 2);
                    parts.extend([second, first]);
                }
            }
        }
        (given, settled)
    }

    /// `count`, or a part of it in a long text, which takes long to read.
    fn at_most(&self, count: usize) -> usize {
        if self.after.len() > LONG {
            count / 8
        } else {
            count
        }
    }

    /// The text with the signs `given`.
    fn look(&self, given: &[Given]) -> Look {
        let (mut settled, own) = self
            .held
            .written(self.after, &self.places, given, self.free);
        let is_changed = given.iter().any(|given| *given != Given::Own);
        let signs = if is_changed {
            Signed::Other
        } else {
            Signed::Own
        };
        let found = (self.read)(&settled.text, signs);
        let is_there = |index: usize| {
            if self.is_label(index) {
                is_text_of_one(&settled.text, &own[index], &found.links)
            } else {
                has(&found.formulas, &own[index])
            }
        };
        let is_missing = |index: &usize| !self.is_lost[*index] && !is_there(*index);
        let missing = (0..own.len()).filter(is_missing).collect();
        // What is in a held link was there before.
        let is_other = |found: &&Range<usize>| {
            let before = own.partition_point(|own| own.start <= found.start);
            before.checked_sub(1).is_none_or(|last| {
                let is_in_link = self.is_label(last) && found.end <= own[last].end;
                own[last] != **found && !is_in_link
            })
        };
        settled.others = found.formulas.iter().filter(is_other).cloned().collect();
        settled.links = found.links;
        Look { settled, missing }
    }

    /// Whether formula `index` is the label of a link, which has no other signs.
    fn is_label(&self, index: usize) -> bool {
        self.places[index].1.is_label
    }
}

/// Whether `label` is all the text of one of `links`, which are in order. A label can have blanks around it.
fn is_text_of_one(text: &str, label: &Range<usize>, links: &[Range<usize>]) -> bool {
    let before = links.partition_point(|link| link.start < label.start);
    let link = before.checked_sub(1).map(|last| &links[last]);
    link.filter(|link| label.end < link.end)
        .is_some_and(|link| {
            let behind = text[label.end..link.end].trim_start();
            text[link.start..label.start].trim_end() == "[" && matches!(behind, "]" | "][]")
        })
}

/// Whether `range` is one of `ranges`, which are in order.
fn has(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    let at = ranges.partition_point(|other| other.start < range.start);
    ranges.get(at) == Some(range)
}
