//! Rows of backticks, and lengths that none has.

use std::ops::Range;

/// The rows of backticks in `text`.
pub(super) fn rows(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + text[at..].find('`')?;
        at = text.len() - text[start..].trim_start_matches('`').len();
        Some(start..at)
    })
}

/// The longest row that is looked at for its parts. Longer ones would make all rows around the formulas long.
const LONGEST_PARTED: usize = 8;

/// A length that no row of backticks has in `text`, also with `typed` in it, with what is between two rows gone or with a
/// row parted. A `\` before a row can take one of it.
pub(super) fn ticks_to_hold(text: &str, typed: &[&str]) -> usize {
    let lengths: Vec<usize> = rows(text).map(|row| row.len()).collect();
    let mut used = lengths.clone();
    used.extend(lengths.windows(2).map(|pair| pair[0] + pair[1]));
    let longest = lengths.iter().filter(|length| **length <= LONGEST_PARTED);
    used.extend(1..longest.max().copied().unwrap_or(1));
    let mut typed: Vec<usize> = typed
        .iter()
        .flat_map(|typed| rows(typed).map(|row| row.len()))
        .collect();
    // Long texts have many rows of the same lengths, and each of `used` meets each of `typed`.
    for lengths in [&mut used, &mut typed] {
        lengths.sort_unstable();
        lengths.dedup();
    }
    let with_typed: Vec<usize> = used
        .iter()
        .flat_map(|length| typed.iter().map(move |typed| length + typed))
        .collect();
    used.extend(typed);
    used.extend(with_typed);
    let shorter: Vec<usize> = used.iter().map(|length| length - 1).collect();
    used.extend(shorter);
    // Inline code that a rule makes of some of the text can get the first one that is free.
    let first = shortest_free(&mut used);
    used.push(first);
    shortest_free(&mut used)
}

/// The length of the shortest row of backticks that is not one of `used`.
pub(super) fn shortest_free(used: &mut Vec<usize>) -> usize {
    used.sort_unstable();
    used.dedup();
    let mut free = 1;
    for &length in &*used {
        if length == free {
            free += 1;
        }
    }
    free
}
