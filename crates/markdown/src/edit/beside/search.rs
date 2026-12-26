//! The search for the signs with which the parser reads each formula.

use std::ops::Range;

use super::formula::{Formula, Given};
use super::held::{Held, Settled};

/// A text with more bytes is read less often.
const LONG: usize = 4096;
/// How many formulas get other signs one by one, for which a text is read a few times each. If more need some, all get the
/// last ones, and then as many as can get their own back.
const MOST_MENDED: usize = 3;
/// How many formulas are tried in place of the first one.
const MOST_TRIED: usize = 3;
/// How many formulas are given up one by one, and tried again at the end. After these it is half of the ones left each time.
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
    /// The ones that hold.
    Held,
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

impl<R: Fn(&str, Signed) -> Vec<Range<usize>>> Search<'_, R> {
    /// The text after the edit with the signs `given`, or with others for as few formulas as it needs. If `can_lose` is set, a
    /// formula that none keep is text. Else there is none then.
    pub fn run(mut self, mut given: Vec<Given>, can_lose: bool) -> Option<Settled> {
        let mut look = self.look(&given);
        if !look.missing.is_empty() {
            // A formula in the label of a link is none. It stays what the definition has.
            let is_label = |&index: &usize| is_in_label(self.after, &self.places[index].0);
            if look.missing.iter().any(is_label) {
                let found = (self.read)(self.after, Signed::Held);
                for index in look.missing.iter().filter(|index| is_label(index)) {
                    self.is_lost[*index] = !has(&found, &self.places[*index].0);
                }
            }
            look.missing.retain(|index| !self.is_lost[*index]);
        }
        let in_labels = self.is_lost.clone();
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
        let (given, settled) = self.with_fewer(given, look.settled);
        Some(self.with_lost(given, settled, &in_labels))
    }

    /// `settled`, which is the text with the signs `given`, with the lost formulas that some signs keep after all. Those
    /// `in_labels` stay lost: other signs would take the link away.
    fn with_lost(
        &mut self,
        mut given: Vec<Given>,
        mut settled: Settled,
        in_labels: &[bool],
    ) -> Settled {
        let is_lost = |&index: &usize| self.is_lost[index] && !in_labels[index];
        let lost: Vec<usize> = (0..given.len()).filter(is_lost).collect();
        for index in lost.into_iter().take(self.at_most(MOST_LOST)) {
            self.is_lost[index] = false;
            let found = self.mend(&given, index);
            match found.filter(|(_, look)| look.missing.is_empty()) {
                Some((signs, look)) => (given[index], settled) = (signs, look.settled),
                None => self.is_lost[index] = true,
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
        let last = |(is_changed, is_lost): (&bool, &bool)| {
            if *is_changed && !is_lost {
                Given::FreeTicks
            } else {
                Given::Own
            }
        };
        let mut given: Vec<Given> = is_changed.iter().zip(&self.is_lost).map(last).collect();
        let mut look = self.look(&given);
        // A long row at the start of a line is a fence.
        for signs in [Given::TwoTicks, Given::OneTick, Given::Own] {
            if look.missing.is_empty() {
                break;
            }
            let mut other = given.clone();
            for &index in &look.missing {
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
        let is_missing = |index: &usize| !self.is_lost[*index] && !has(&found, &own[*index]);
        let missing = (0..own.len()).filter(is_missing).collect();
        settled.others = found
            .iter()
            .filter(|found| !has(&own, found))
            .cloned()
            .collect();
        Look { settled, missing }
    }
}

/// Whether `range` is between the second brackets of `[text][label]`, as far as the signs tell.
pub(super) fn is_in_label(text: &str, range: &Range<usize>) -> bool {
    let before = &text[..range.start];
    let open = before.rfind(['[', ']']);
    open.is_some_and(|open| before[open..].starts_with('[') && before[..open].ends_with(']'))
}

/// Whether `range` is one of `ranges`, which are in order.
fn has(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    let at = ranges.partition_point(|other| other.start < range.start);
    ranges.get(at) == Some(range)
}
