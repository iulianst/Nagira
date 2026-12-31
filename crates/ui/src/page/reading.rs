//! Turns what a field holds after an edit into one replacement in the document.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_render::Field;
use rune::TextEdit;

use super::pictures::{self, concealed};

/// What was replaced to make `new` of the text shown, where `was` was selected, and what with. The caret of the field is at
/// `caret` after it, or, if a formula `is_drawn`, somewhere in the hidden text there. `None` if nothing changed.
pub(super) fn edit_of(
    shown: &Field,
    is_drawn: bool,
    was: Range<usize>,
    new: &str,
    caret: usize,
) -> Option<(ByteRange, String)> {
    let deleted = || {
        let range = deleted(shown, was.end, new, caret).filter(|_| is_drawn && was.is_empty());
        range.map(|range| (range, String::new()))
    };
    replaced(&shown.text, &was, new)
        .or_else(deleted)
        .or_else(|| edit_between(&shown.text, new, caret))
}

/// The field as tools read it: without the hidden marks, and with the TeX of formulas.
pub(super) fn read_by_tools(shown: &Field) -> TextEdit {
    pictures::edit_of(shown, &[])
}

/// What was replaced and what with, where a tool set all of the text to `new`, which is not what it read. `None` if text was
/// put in place of a mark, a formula or an entity.
pub(super) fn set_text(shown: &Field, new: &str) -> Option<(ByteRange, String)> {
    let edit = read_by_tools(shown);
    let (read, map) = (edit.display_plain(), edit.display_map());
    let count = |same: &mut dyn Iterator<Item = bool>| same.take_while(|same| *same).count();
    let same = count(&mut read.bytes().zip(new.bytes()).map(|(a, b)| a == b));
    let first = (0..=same).rev().find(|at| read.is_char_boundary(*at))?;
    let rest = read[first..].bytes().rev().zip(new[first..].bytes().rev());
    let same = count(&mut { rest }.map(|(a, b)| a == b));
    let last = (read.len() - same..=read.len()).find(|at| read.is_char_boundary(*at))?;
    let text = &new[first..new.len() - (read.len() - last)];
    let start = map.display_to_model(first);
    let end = if text.is_empty() {
        map.display_to_model_start(last)
    } else {
        start + (last - first)
    };
    let is_same = shown.text.get(start..end) == read.get(first..last);
    let is_at = map.model_to_display(start) == first && map.model_to_display(end) == last;
    let range = ByteRange::new(start as u32, end as u32);
    let units = shown.units.iter().map(|unit| unit.range);
    let mut hidden = shown.hidden.iter().copied().chain(units);
    let is_over = hidden.any(|hidden| hidden.start < range.end && range.start < hidden.end);
    let is_taken = is_at && (text.is_empty() || is_same && !is_over);
    is_taken.then(|| (range, text.to_owned()))
}

/// The text that `new` has in place of `was` in `old`, if they are the same otherwise.
pub(super) fn put_in<'a>(old: &str, was: &Range<usize>, new: &'a str) -> Option<&'a str> {
    let rest = new.strip_prefix(old.get(..was.start)?)?;
    let text = rest.strip_suffix(old.get(was.end..)?)?;
    Some(text).filter(|text| !text.is_empty() || !was.is_empty())
}

/// The edit that puts in text for what `was` selected in `old`, if `new` is that. All of the selection is replaced, also
/// where the new text starts or ends with the same letters.
fn replaced(old: &str, was: &Range<usize>, new: &str) -> Option<(ByteRange, String)> {
    if was.is_empty() || old == new {
        return None;
    }
    let rest = new.strip_prefix(old.get(..was.start)?)?;
    let text = rest.strip_suffix(old.get(was.end..)?)?;
    let range = ByteRange::new(was.start as u32, was.end as u32);
    Some((range, text.to_owned()))
}

/// What was deleted of the text shown, if `new` is that and no more. The caret was at `was`. Beside a formula, Rune moves the
/// caret to an end of the hidden marks around the deleted text. So the caret before tells first which of two equal
/// characters it was.
fn deleted(shown: &Field, was: usize, new: &str, caret: usize) -> Option<ByteRange> {
    let old = &shown.text;
    let length = old.len().checked_sub(new.len()).filter(|less| *less > 0)?;
    let count = |same: &mut dyn Iterator<Item = bool>| same.take_while(|same| *same).count();
    let before = count(&mut old.bytes().zip(new.bytes()).map(|(a, b)| a == b));
    let behind = count(
        &mut old
            .bytes()
            .rev()
            .zip(new.bytes().rev())
            .map(|(a, b)| a == b),
    );
    let first = new.len().checked_sub(behind)?;
    let can_start = |at: &usize| {
        (first..=before).contains(at)
            && old.is_char_boundary(*at)
            && old.is_char_boundary(at + length)
    };
    let range = |start: usize| ByteRange::new(start as u32, (start + length) as u32);
    // What a key deletes ends or starts at the caret before it. Rune moves the caret only if that was seen.
    let is_seen = |at: usize| {
        let ByteRange { start, end } = range(at);
        let mut hidden = concealed(shown).into_iter();
        !hidden.any(|hidden| hidden.start <= start && end <= hidden.end)
    };
    let beside = [was.checked_sub(length), Some(was)];
    let beside = || beside.into_iter().flatten().filter(can_start);
    let start = beside()
        .find(|at| *at == caret && is_seen(*at))
        .or_else(|| beside().find(|at| is_seen(*at)))
        .or_else(|| Some(caret).filter(can_start))
        .or_else(|| beside().next())
        .or_else(|| Some(first).filter(can_start))?;
    Some(range(start))
}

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

/// What a key deletes for `range`: also the rest of each unit that it has a part of. A key that deletes backward can stop at
/// the hidden rest of a unit, since a line starts there for Rune. The line break before that is not meant, and stays.
pub(super) fn with_units(range: ByteRange, field: &Field, is_forward: bool) -> ByteRange {
    let ByteRange { mut start, mut end } = range;
    for unit in field.units.iter().map(|unit| unit.range) {
        if range.end <= unit.start || unit.end <= range.start {
            continue;
        }
        if !is_forward && seen_end(unit, field) <= range.start && unit.end < range.end {
            start = unit.end;
        } else {
            (start, end) = (start.min(unit.start), end.max(unit.end));
        }
    }
    ByteRange::new(start, end)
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
        let (range, text) = edit_of(&field, false, caret..caret, &new, caret)?;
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
    fn a_deletion_is_told_from_the_texts_if_the_caret_is_behind_marks() {
        let gone = |old: &str, was, new: &str, caret| {
            let split = split(old);
            let field = field(old, &split.pieces[0], &split.definitions);
            assert_eq!(field.text, old);
            deleted(&field, was, new, caret).map(|range| (range.start, range.end))
        };
        assert_eq!(gone("x **b**", 1, "x**b**", 3), Some((1, 2)));
        assert_eq!(gone("x **b**", 2, "x**b**", 3), Some((1, 2)));
        assert_eq!(gone("**b** c", 3, "**** c", 4), Some((2, 3)));
        assert_eq!(gone("aé**b**", 3, "a**b**", 3), Some((1, 3)));
        assert_eq!(gone("aab", 0, "ab", 1), Some((0, 1)));
        assert_eq!(gone("aab", 3, "ab", 1), Some((1, 2)));
        // More than a deletion.
        assert_eq!(gone("abc", 2, "xc", 1), None);
        assert_eq!(gone("a", 1, "ab", 2), None);
    }

    #[test]
    fn what_was_selected_goes_whole() {
        let made = |old: &str, was: Range<usize>, new: &str| {
            replaced(old, &was, new).map(|(range, text)| (range.start, range.end, text))
        };
        assert_eq!(made("abc", 0..2, "ac"), Some((0, 2, "a".to_owned())));
        assert_eq!(made("abb", 1..3, "ab"), Some((1, 3, "b".to_owned())));
        assert_eq!(made("abc", 0..2, "c"), Some((0, 2, String::new())));
        assert_eq!(made("abc", 0..2, "xb"), None);
        assert_eq!(made("abc", 1..1, "ac"), None);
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
