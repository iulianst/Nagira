//! The numbers in `linkStyle`, which count the arrows of a chart.

use nagira_core::ByteRange;

use super::{CodeChange, Kind};
use crate::flowchart::Chart;

/// Whether arrows cannot be counted: Mermaid can take a line that is not understood for one, and `linkStyle` has their
/// numbers.
pub(super) fn are_uncertain(chart: &Chart) -> bool {
    !chart.unknown_lines.is_empty() && numbers(chart).next().is_some()
}

/// The changes to each `linkStyle` when arrow `order[i]` is number `i` now. `None` is a new one.
pub(super) fn count_again(chart: &Chart, order: &[Option<u32>]) -> Vec<CodeChange> {
    let mut now = vec![None; chart.arrows.len()];
    for (number, old) in (0..).zip(order) {
        if let Some(own) = old.and_then(|old| now.get_mut(old as usize)) {
            *own = Some(number);
        }
    }
    let count = order.len() as u32;
    let changes = numbers(chart).filter_map(|&(range, old)| {
        let new = match now.get(old as usize) {
            Some(new) => (*new)?,
            // No arrow has it, nor may a new one get it, and with it the style.
            None if old < count => count,
            None => old,
        };
        (new != old).then(|| CodeChange {
            range,
            text: new.to_string(),
        })
    });
    changes.collect()
}

/// The number at `range` in the `numbers` of a `linkStyle`, which are in order. `None` for a word such as `default`.
pub(super) fn number_at(numbers: &[(ByteRange, u32)], range: ByteRange) -> Option<u32> {
    let place = numbers.binary_search_by_key(&range.start, |own| own.0.start);
    place.ok().map(|place| numbers[place].1)
}

/// Each number in a `linkStyle`, and where it is.
fn numbers(chart: &Chart) -> impl Iterator<Item = &(ByteRange, u32)> {
    let lists = chart.statements.iter().map(|own| match &own.kind {
        Kind::LinkStyle(numbers) => &numbers[..],
        _ => &[],
    });
    lists.flatten()
}
