//! Line endings: the style a document's new line breaks take.
//!
//! A document keeps the line endings it has. A new break takes the document's dominant style, so a
//! CRLF file gains CRLF line breaks, and nothing else in the text changes.

use similar::Algorithm;

use crate::ByteRange;

/// The line ending a document's new line breaks take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`, the ending of Unix and macOS files.
    Lf,
    /// `\r\n`, the ending of Windows files.
    Crlf,
    /// A lone `\r`, the ending of classic Mac files.
    Cr,
}

impl LineEnding {
    /// The bytes of this line ending.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

/// The dominant line ending of `text`: the one most of its line breaks use. A tie, or a text
/// without line breaks, is LF.
#[must_use]
pub fn dominant(text: &str) -> LineEnding {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let cr = text.matches('\r').count() - crlf;
    if crlf > lf && crlf >= cr {
        LineEnding::Crlf
    } else if cr > lf && cr > crlf {
        LineEnding::Cr
    } else {
        LineEnding::Lf
    }
}

/// Whether `character` is a line break or part of one.
#[must_use]
pub const fn is_break(character: char) -> bool {
    matches!(character, '\r' | '\n')
}

/// `text` with every line break, CRLF, LF or lone CR, written as `ending`. Nothing else changes.
#[must_use]
pub fn normalize(text: &str, ending: LineEnding) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', ending.as_str())
}

/// The text for `inserted`, a range of `text` that took the place of `replaced`. A line that was in
/// `replaced` too keeps the ending it had there, and every other line break takes `ending`. A line
/// feed that would join a `\r` beside it is written as CRLF, so that no two breaks become one.
///
/// Only the inserted text is returned: nothing around it may change.
#[must_use]
pub fn restyle(text: &str, inserted: ByteRange, replaced: &str, ending: LineEnding) -> String {
    let (start, end) = (inserted.start as usize, inserted.end as usize);
    let (first, last) = Shared::ends(replaced, &text[start..end]);
    let old = &replaced[first.old..replaced.len() - last.old];
    let new = &text[start + first.new..end - last.new];
    let mut out = String::with_capacity(end - start);
    push_break_safe(&mut out, &text[..start], &replaced[..first.old]);
    let old: Vec<(&str, &str)> = lines(old).collect();
    let new: Vec<(&str, &str)> = lines(new).collect();
    for (&(content, written), was) in new.iter().zip(lines_before(&old, &new)) {
        out.push_str(content);
        if written.is_empty() {
            continue;
        }
        let style = was
            .map(|line| old[line].1)
            .filter(|kept| !kept.is_empty())
            .unwrap_or(ending.as_str());
        push_break_safe(&mut out, &text[..start], style);
    }
    let rest = &replaced[replaced.len() - last.old..];
    push_break_safe(&mut out, &text[..start], rest);
    if out.ends_with('\r') && text[end..].starts_with('\n') {
        out.push('\n');
    }
    out
}

/// Adds `part` to `out`, which comes after `before`. A line feed at its start that would join a
/// `\r` becomes a CRLF.
pub(crate) fn push_break_safe(out: &mut String, before: &str, part: &str) {
    let before = if out.is_empty() { before } else { out.as_str() };
    if part.starts_with('\n') && before.ends_with('\r') {
        out.push('\r');
    }
    out.push_str(part);
}

/// How many bytes a replaced text and the new one have in common at one end. A CRLF is the same as
/// the line feed that Rune can leave of it.
#[derive(Clone, Copy, Default)]
struct Shared {
    old: usize,
    new: usize,
}

impl Shared {
    /// What is common at the start, and at the end of the rest.
    fn ends(old: &str, new: &str) -> (Self, Self) {
        // What Rune leaves of `\r\r\n` looks like a CRLF, but is two breaks.
        let crlf = old == new || !old.contains("\r\r\n");
        let mut first = Self::default();
        while first.grow(
            first_unit(&old[first.old..], true),
            first_unit(&new[first.new..], crlf),
        ) {}
        let (old, new) = (&old[first.old..], &new[first.new..]);
        let mut last = Self::default();
        while last.grow(
            last_unit(&old[..old.len() - last.old], true),
            last_unit(&new[..new.len() - last.new], crlf),
        ) {}
        (first, last)
    }

    /// Adds a unit of each text, if they are the same.
    fn grow(&mut self, old: &str, new: &str) -> bool {
        let same = !old.is_empty() && (old == new || (old == "\r\n" && new == "\n"));
        if same {
            self.old += old.len();
            self.new += new.len();
        }
        same
    }
}

/// The first character of `text`, or with `crlf` its first CRLF. Empty when `text` is.
fn first_unit(text: &str, crlf: bool) -> &str {
    if crlf && text.starts_with("\r\n") {
        return &text[..2];
    }
    &text[..text.chars().next().map_or(0, char::len_utf8)]
}

/// As [`first_unit`], for the last one.
fn last_unit(text: &str, crlf: bool) -> &str {
    if crlf && text.ends_with("\r\n") {
        return &text[text.len() - 2..];
    }
    &text[text.len() - text.chars().next_back().map_or(0, char::len_utf8)..]
}

/// Each line of `text` as its content and its ending, which the last line may lack.
fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (content, ending) = match rest.find(['\r', '\n']) {
            Some(at) if rest[at..].starts_with("\r\n") => (at, 2),
            Some(at) => (at, 1),
            None => (rest.len(), 0),
        };
        let line = (&rest[..content], &rest[content..content + ending]);
        rest = &rest[content + ending..];
        Some(line)
    })
}

/// For each line of `new`, the line of `old` it was, if any, told by the lines' contents.
fn lines_before(old: &[(&str, &str)], new: &[(&str, &str)]) -> Vec<Option<usize>> {
    fn contents<'a>(lines: &[(&'a str, &str)]) -> Vec<&'a str> {
        lines.iter().map(|line| line.0).collect()
    }
    let mut before = vec![None; new.len()];
    for op in similar::capture_diff_slices(Algorithm::Myers, &contents(old), &contents(new)) {
        let (_, was, now) = op.as_tag_tuple();
        // Changed lines are paired from their ends: the break of a line split in two stays with
        // its second half.
        for (line, earlier) in now.rev().zip(was.rev()) {
            before[line] = Some(earlier);
        }
    }
    before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dominant_ending_is_the_one_most_breaks_use() {
        assert_eq!(dominant("a\r\nb\r\nc\n"), LineEnding::Crlf);
        assert_eq!(dominant("a\nb\r\nc\n"), LineEnding::Lf);
        assert_eq!(dominant("a\r\nb\n"), LineEnding::Lf, "a tie is LF");
        assert_eq!(dominant("one line"), LineEnding::Lf);
        assert_eq!(dominant(""), LineEnding::Lf);
        assert_eq!(dominant("a\rb\rc"), LineEnding::Cr);
    }

    #[test]
    fn normalize_writes_every_break_in_the_given_ending() {
        assert_eq!(normalize("a\nb\r\nc", LineEnding::Crlf), "a\r\nb\r\nc");
        assert_eq!(normalize("a\nb\r\nc", LineEnding::Lf), "a\nb\nc");
        assert_eq!(normalize("a\nb\r\nc", LineEnding::Cr), "a\rb\rc");
        assert_eq!(normalize("no breaks", LineEnding::Crlf), "no breaks");
        assert_eq!(normalize("a\r\r\nb", LineEnding::Crlf), "a\r\n\r\nb");
        assert_eq!(normalize("a\rb", LineEnding::Lf), "a\nb");
    }

    /// `restyle` for `inserted` put in the place of `replaced`, between `before` and `after`.
    fn put(
        before: &str,
        replaced: &str,
        inserted: &str,
        after: &str,
        ending: LineEnding,
    ) -> String {
        let text = [before, inserted, after].concat();
        let range = ByteRange::new(before.len() as u32, (before.len() + inserted.len()) as u32);
        restyle(&text, range, replaced, ending)
    }

    #[test]
    fn a_new_line_break_takes_the_given_ending() {
        for (inserted, expected) in [
            ("x\ny\n", "x\r\ny\r\n"),
            ("x\r\ny\rz", "x\r\ny\r\nz"),
            ("no breaks", "no breaks"),
            ("", ""),
        ] {
            assert_eq!(put("a", "", inserted, "b", LineEnding::Crlf), expected);
        }
    }

    #[test]
    fn a_line_that_was_there_keeps_its_ending() {
        let replaced = "a\r\nb\r\nc\nd\r\n";
        for (inserted, expected) in [
            ("a\nb\nc\nd\n", replaced),
            ("a\nb\nc!\nd\n", "a\r\nb\r\nc!\nd\r\n"),
            ("new\na\nb\nc\nd\n", "new\r\na\r\nb\r\nc\nd\r\n"),
            // A line added after the bare break: that one keeps its own.
            ("a\nb\nc\n2\nd\n", "a\r\nb\r\nc\n2\r\nd\r\n"),
            // The line's text deleted: its break stays.
            ("a\nb\n\nd\n", "a\r\nb\r\n\nd\r\n"),
        ] {
            assert_eq!(put("", replaced, inserted, "", LineEnding::Crlf), expected);
        }
        // A last line without a break has none to give.
        assert_eq!(put("", "a", "a\nb", "", LineEnding::Crlf), "a\r\nb");
    }

    #[test]
    fn a_line_break_does_not_join_the_ones_beside_it() {
        assert_eq!(put("a\r", "", "\n", "b", LineEnding::Lf), "\r\n");
        assert_eq!(put("a", "", "\n", "\nb", LineEnding::Cr), "\r\n");
        assert_eq!(put("", "a\r\n", "a\r\n\n", "", LineEnding::Lf), "a\r\n\n");
        assert_eq!(put("", "a\r", "a\n\nb", "", LineEnding::Lf), "a\r\r\nb");
    }
}
