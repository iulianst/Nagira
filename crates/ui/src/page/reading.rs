//! Turns what a field holds after an edit into one replacement in the document.

use nagira_core::ByteRange;
use nagira_render::Field;

/// The one replacement that turns `old` into `new`, given the caret after it. `None` if they are the same. A plain comparison
/// cannot tell which of two equal characters was typed or deleted; the caret can.
///
/// Text that is set as a whole has its caret anywhere. Then what is the same at both ends stays.
pub(super) fn edit_between(old: &str, new: &str, caret: usize) -> Option<(ByteRange, String)> {
    if old == new {
        return None;
    }
    let at_caret = edit_before(old, new, caret);
    let least = edit_before(old, new, new.len() - same_end(old, new));
    let size = |(range, text): &(ByteRange, String)| range.len() as usize + text.len();
    let is_less = size(&least) < size(&at_caret);
    Some(if is_less { least } else { at_caret })
}

/// The replacement that turns `old` into `new` and ends at the caret, if the text behind that is the same.
fn edit_before(old: &str, new: &str, caret: usize) -> (ByteRange, String) {
    let after = &new.as_bytes()[caret.min(new.len())..];
    let same_after = if old.as_bytes().ends_with(after) {
        after.len()
    } else {
        same_end(old, new)
    };
    let (old_end, new_end) = (old.len() - same_after, new.len() - same_after);
    let pairs = old.bytes().take(old_end).zip(new.bytes().take(new_end));
    let same = pairs.take_while(|(a, b)| a == b).count();
    let is_whole = |at: &usize| old.is_char_boundary(*at) && new.is_char_boundary(*at);
    let start = (0..=same).rev().find(is_whole).unwrap_or(0);
    let range = ByteRange::new(start as u32, old_end as u32);
    (range, new[start..new_end].to_owned())
}

/// How many bytes are the same at the end of both, in whole characters.
fn same_end(old: &str, new: &str) -> usize {
    let pairs = old.bytes().rev().zip(new.bytes().rev());
    let same = pairs.take_while(|(a, b)| a == b).count();
    let is_whole = |same: &usize| new.is_char_boundary(new.len() - same);
    (0..=same).rev().find(is_whole).unwrap_or(0)
}

/// Keeps an edit from cutting apart what stands for one character. What is seen of it is at its start, and the rest is hidden:
/// deleting what is seen deletes all of it. The hidden rest alone belongs to the character before the edit, so it stays.
/// Text typed inside goes after it.
pub(super) fn whole_units(range: ByteRange, field: &Field) -> ByteRange {
    let ByteRange { mut start, mut end } = range;
    for unit in field.units.iter().map(|unit| unit.range) {
        if end.max(start + 1) <= unit.start || unit.end <= start {
            continue;
        }
        if range.is_empty() {
            if unit.start < start {
                return ByteRange::new(unit.end, unit.end);
            }
        } else if seen_end(unit, field) <= start {
            start = unit.end;
            if end <= start {
                return ByteRange::new(start, start);
            }
        } else {
            (start, end) = (start.min(unit.start), end.max(unit.end));
        }
    }
    ByteRange::new(start, end)
}

/// `range` with all of each unit that it has a part of.
pub(super) fn with_units(range: ByteRange, field: &Field) -> ByteRange {
    let units = field.units.iter().map(|unit| unit.range);
    let cut = units.filter(|unit| unit.start < range.end && range.start < unit.end);
    cut.fold(range, |all, unit| {
        ByteRange::new(all.start.min(unit.start), all.end.max(unit.end))
    })
}

/// Where the hidden rest of a unit starts. One that is all hidden, as an image, is drawn in another way.
fn seen_end(unit: ByteRange, field: &Field) -> u32 {
    let next = field
        .hidden
        .partition_point(|hidden| hidden.end <= unit.start);
    let rest = field.hidden.get(next).map(|hidden| hidden.start);
    let rest = rest.filter(|rest| unit.start < *rest && *rest < unit.end);
    rest.unwrap_or(unit.end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::split;
    use nagira_render::field;

    /// The edit of the first piece of `text` that leaves `new` in its field, with the caret at `|`.
    fn edit(text: &str, piece: usize, new: &str) -> Option<(u32, u32, String)> {
        let split = split(text);
        let piece = &split.pieces[piece];
        let field = field(text, piece, &split.definitions);
        let caret = new.find('|').expect("a caret");
        let new = new.replacen('|', "", 1);
        let (range, text) = edit_between(&field.text, &new, caret)?;
        let (range, start) = (whole_units(range, &field), piece.content.start);
        Some((start + range.start, start + range.end, text))
    }

    fn made(start: u32, end: u32, text: &str) -> (u32, u32, String) {
        (start, end, text.to_owned())
    }

    #[test]
    fn a_letter_is_where_the_caret_says() {
        assert_eq!(edit("aa", 0, "aaa|"), Some(made(2, 2, "a")));
        assert_eq!(edit("aa", 0, "aa|a"), Some(made(1, 1, "a")));
        assert_eq!(edit("aa", 0, "a|aa"), Some(made(0, 0, "a")));
        assert_eq!(edit("aab", 0, "a|b"), Some(made(1, 2, "")));
        assert_eq!(edit("aab", 0, "|ab"), Some(made(0, 1, "")));
        assert_eq!(edit("aa", 0, "aa|"), None);
        assert_eq!(edit("aé", 0, "aè|"), Some(made(1, 3, "è")));
        assert_eq!(edit("👍👍", 0, "👍|"), Some(made(4, 8, "")));
        // The caret is at the end of text that was set.
        assert_eq!(edit("abcd", 0, "axcd|"), Some(made(1, 2, "x")));
        assert_eq!(edit("abcd", 0, "acd|"), Some(made(1, 2, "")));
        assert_eq!(edit("éaè", 0, "èaè|"), Some(made(0, 2, "è")));
    }

    #[test]
    fn a_shown_line_break_goes_whole() {
        let text = "x\n\n> a\r\n> b";
        let split = split(text);
        let shown = field(text, &split.pieces[1], &split.definitions).text;
        let (before, after) = (&shown[..1], &shown[shown.len() - 1..]);
        assert_eq!(
            edit(text, 1, &format!("{before}|{after}")),
            Some(made(6, 10, ""))
        );
        let typed = format!("{before} |{}", &shown[1..]);
        assert_eq!(edit(text, 1, &typed), Some(made(6, 6, " ")));
        let typed = format!("{} |{after}", &shown[..shown.len() - 1]);
        assert_eq!(edit(text, 1, &typed), Some(made(10, 10, " ")));
    }

    #[test]
    fn a_unit_goes_only_with_what_is_seen_of_it() {
        let text = "a &amp;\\\\**b**";
        let split = split(text);
        let field = field(text, &split.pieces[0], &split.definitions);
        let whole = |start, end| {
            let range = whole_units(ByteRange::new(start, end), &field);
            (range.start, range.end)
        };
        for (range, wanted) in [
            ((2, 3), (2, 7)),
            ((0, 3), (0, 7)),
            ((2, 8), (2, 9)),
            // The caret is before or in the hidden rest of the character that it is behind.
            ((3, 7), (7, 7)),
            ((3, 8), (7, 9)),
            ((8, 12), (9, 12)),
            ((9, 12), (9, 12)),
            ((5, 5), (7, 7)),
            ((7, 7), (7, 7)),
        ] {
            assert_eq!(whole(range.0, range.1), wanted, "{range:?}");
        }
    }
}
