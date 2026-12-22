//! Line endings: the style a document's new line breaks take.
//!
//! A document keeps the line endings it has. A new break takes the document's dominant style, so a
//! CRLF file gains CRLF line breaks, and nothing else in the text changes.

use std::borrow::Cow;

use similar::Algorithm;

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

/// `text` with every line break, CRLF, LF or lone CR, written as `ending`. Nothing else changes.
#[must_use]
pub fn normalize(text: &str, ending: LineEnding) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', ending.as_str())
}

/// `text` as it should be saved over a file holding `saved`: a line feed that an edit added takes
/// the style of the file's breaks. Every other byte stays.
#[must_use]
pub fn restore_breaks<'a>(saved: &str, text: &'a str) -> Cow<'a, str> {
    // A file without a CR has only line feeds, and a text without a bare one needs nothing: the
    // lines are compared only when both can matter.
    if !saved.contains('\r') || !has_bare_line_feed(text) {
        return Cow::Borrowed(text);
    }
    let old: Vec<(&str, &str)> = lines(saved).collect();
    let new: Vec<(&str, &str)> = lines(text).collect();
    let before = lines_before(&old, &new);
    let style = dominant(saved).as_str();
    let mut restored = String::with_capacity(text.len());
    for (&(content, ending), was) in new.iter().zip(before) {
        restored.push_str(content);
        restored.push_str(if ending == "\n" {
            // A line the file did not have, or had without a break, takes the file's style.
            was.map(|line| old[line].1)
                .filter(|ending| !ending.is_empty())
                .unwrap_or(style)
        } else {
            ending
        });
    }
    Cow::Owned(restored)
}

fn has_bare_line_feed(text: &str) -> bool {
    text.match_indices('\n')
        .any(|(at, _)| !text[..at].ends_with('\r'))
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

    #[test]
    fn breaks_an_edit_added_take_the_files_style_on_save() {
        for (saved, text, expected) in [
            // A line added, and one broken in two.
            ("a\r\nb\r\n", "a\r\nb\r\nc\n", "a\r\nb\r\nc\r\n"),
            ("one two\r\n", "one\ntwo\r\n", "one\r\ntwo\r\n"),
            // The whole text replaced, every `\r` lost on the way.
            ("a\r\nb\r\n", "a\nb\nc\n", "a\r\nb\r\nc\r\n"),
            // A CR file.
            ("a\rb\r", "a\rb\nc\r", "a\rb\rc\r"),
            // The first break of a file that had none to take a style from stays as typed.
            ("a", "a\nb", "a\nb"),
        ] {
            assert_eq!(
                restore_breaks(saved, text),
                expected,
                "{saved:?} to {text:?}"
            );
        }
    }

    #[test]
    fn the_files_own_line_feeds_are_left_alone_on_save() {
        let saved = "a\r\nb\r\nc\nd\r\n";
        for (text, expected) in [
            (saved, saved),
            // Edits around the bare break, and to the line that holds it.
            ("a\r\nb\r\nc!\nd\r\n", "a\r\nb\r\nc!\nd\r\n"),
            ("new\r\na\r\nb\r\nc\nd\r\n", "new\r\na\r\nb\r\nc\nd\r\n"),
            // A line added after it: it keeps its own break, and the new one is styled.
            ("a\r\nb\r\nc\n2\nd\r\n", "a\r\nb\r\nc\n2\r\nd\r\n"),
            // The line's text deleted: its break stays.
            ("a\r\nb\r\n\nd\r\n", "a\r\nb\r\n\nd\r\n"),
            // Edits far apart, with the bare break between them.
            ("A\r\nb\r\nc\nd\ne\r\n", "A\r\nb\r\nc\nd\r\ne\r\n"),
        ] {
            assert_eq!(restore_breaks(saved, text), expected, "{text:?}");
        }
    }
}
