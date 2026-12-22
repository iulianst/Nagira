//! Turns what a field holds after an edit into one replacement in the document.

use nagira_core::{ByteRange, Replacement};
use nagira_render::{Field, Unit};

/// The edit that made `new` of the text shown, with the caret of the field at `caret` after it. The
/// field starts at `start` in the document. `None` if nothing changed.
pub(super) fn edit_of(shown: &Field, start: u32, new: &str, caret: usize) -> Option<Replacement> {
    let (range, text) = edit_between(&shown.text, new, caret)?;
    let range = whole_units(range, &shown.units);
    Some(Replacement {
        range: ByteRange::new(start + range.start, start + range.end),
        text,
    })
}

/// The one replacement that turns `old` into `new`, given the caret after it. A plain comparison
/// cannot tell which of two equal characters was typed or deleted; the caret can.
fn edit_between(old: &str, new: &str, caret: usize) -> Option<(ByteRange, String)> {
    if old == new {
        return None;
    }
    let after = &new.as_bytes()[caret.min(new.len())..];
    let same_after = if old.as_bytes().ends_with(after) {
        after.len()
    } else {
        let pairs = old.bytes().rev().zip(new.bytes().rev());
        let same = pairs.take_while(|(a, b)| a == b).count();
        let is_whole = |same: &usize| new.is_char_boundary(new.len() - same);
        (0..=same).rev().find(is_whole).unwrap_or(0)
    };
    let (old_end, new_end) = (old.len() - same_after, new.len() - same_after);
    let pairs = old.bytes().take(old_end).zip(new.bytes().take(new_end));
    let same = pairs.take_while(|(a, b)| a == b).count();
    let is_whole = |at: &usize| old.is_char_boundary(*at) && new.is_char_boundary(*at);
    let start = (0..=same).rev().find(is_whole).unwrap_or(0);
    let range = ByteRange::new(start as u32, old_end as u32);
    Some((range, new[start..new_end].to_owned()))
}

/// Keeps an edit from cutting apart what stands for one character: deleting any of it deletes all of
/// it, and text typed inside it goes after it.
pub(super) fn whole_units(range: ByteRange, units: &[Unit]) -> ByteRange {
    let ByteRange { mut start, mut end } = range;
    for unit in units.iter().map(|unit| unit.range) {
        if unit.start < end.max(start + 1) && start < unit.end {
            if start < end {
                (start, end) = (start.min(unit.start), end.max(unit.end));
            } else if unit.start < start {
                (start, end) = (unit.end, unit.end);
            }
        }
    }
    ByteRange::new(start, end)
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
        let made = edit_of(&field, piece.content.start, &new, caret)?;
        Some((made.range.start, made.range.end, made.text))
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
    fn a_selection_that_starts_inside_a_unit_takes_all_of_it() {
        assert_eq!(edit("a &amp; b", 0, "a &| b"), Some(made(2, 7, "")));
    }
}
