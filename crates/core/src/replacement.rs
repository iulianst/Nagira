//! One edit of a text: a byte range and the text that takes its place.

use crate::ByteRange;
use crate::newline::push_break_safe;

/// A byte range of a text, and what takes its place. Every edit of the formatted page is one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replacement {
    /// The bytes that go.
    pub range: ByteRange,
    /// What comes in their place.
    pub text: String,
}

impl Replacement {
    /// Whether the range is in `text`, on character boundaries and not inside a CRLF.
    #[must_use]
    pub fn fits(&self, text: &str) -> bool {
        let (start, end) = self.ends();
        let whole = |at: usize| text.is_char_boundary(at) && !is_inside_crlf(text, at);
        start <= end && whole(start) && whole(end)
    }

    /// `text` with the replacement made, or `None` if the range does not fit it.
    #[must_use]
    pub fn apply(&self, text: &str) -> Option<String> {
        let (start, end) = self.ends();
        self.fits(text)
            .then(|| [&text[..start], &self.text, &text[end..]].concat())
    }

    /// Where `at` is after the replacement. A place at the start of the range stays there. One inside
    /// it, or where text is only put in, goes to the end of the new text.
    #[must_use]
    pub fn moved(&self, at: u32) -> u32 {
        let ByteRange { start, end } = self.range;
        if at < start || (at == start && start < end) {
            return at;
        }
        at.max(end) - end + start + self.text.len() as u32
    }

    /// The same replacement, with no line break joined to another: a `\r` and a `\n` that would meet
    /// stay two breaks.
    #[must_use]
    pub fn apart(self, text: &str) -> Self {
        if !self.fits(text) {
            return self;
        }
        let (start, end) = self.ends();
        let mut out = String::with_capacity(self.text.len() + 1);
        push_break_safe(&mut out, &text[..start], &self.text);
        let before = if out.is_empty() { &text[..start] } else { &out };
        if before.ends_with('\r') && text[end..].starts_with('\n') {
            out.push('\n');
        }
        Self {
            range: self.range,
            text: out,
        }
    }

    /// As [`Replacement::apart`], with where `caret` is then. It is a place in the text as this
    /// replacement alone would leave it.
    #[must_use]
    pub fn apart_at(self, text: &str, caret: u32) -> (Self, u32) {
        let (start, length) = (self.range.start, self.text.len() as u32);
        let has_newline = self.text.starts_with('\n');
        let made = self.apart(text);
        let before = u32::from(has_newline && made.text.starts_with('\r'));
        let after = made.text.len() as u32 - length - before;
        let mut moved = caret;
        if caret > start {
            moved += before;
        }
        if caret >= start + length {
            moved += after;
        }
        (made, moved)
    }

    /// This replacement and `next`, made after it, as one. `None` if `next` is not in the text that this
    /// one puts in.
    #[must_use]
    pub fn then(&self, next: &Self) -> Option<Self> {
        let start = next.range.start.checked_sub(self.range.start)? as usize;
        let end = next.range.end.checked_sub(self.range.start)? as usize;
        let (before, after) = (self.text.get(..start)?, self.text.get(end..)?);
        Some(Self {
            range: self.range,
            text: [before, &next.text, after].concat(),
        })
    }

    fn ends(&self) -> (usize, usize) {
        (self.range.start as usize, self.range.end as usize)
    }
}

/// Whether `at` is between the `\r` and the `\n` of a line break of `text`.
#[must_use]
pub fn is_inside_crlf(text: &str, at: usize) -> bool {
    let bytes = text.as_bytes();
    at > 0 && bytes.get(at - 1) == Some(&b'\r') && bytes.get(at) == Some(&b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replacement(start: u32, end: u32, text: &str) -> Replacement {
        Replacement {
            range: ByteRange::new(start, end),
            text: text.to_owned(),
        }
    }

    #[test]
    fn only_the_range_is_replaced() {
        let made = replacement(1, 3, "xyz").apply("a\r\nb\n");
        assert_eq!(made.as_deref(), Some("axyzb\n"));
        assert_eq!(replacement(0, 0, "x").apply("").as_deref(), Some("x"));
    }

    #[test]
    fn a_range_outside_the_text_is_refused() {
        assert_eq!(replacement(1, 3, "").apply("ab"), None);
        assert_eq!(replacement(2, 1, "").apply("abc"), None);
    }

    #[test]
    fn a_range_that_cuts_a_character_or_a_crlf_is_refused() {
        assert_eq!(replacement(1, 2, "").apply("é"), None);
        assert_eq!(replacement(2, 3, "").apply("a\r\nb"), None);
        assert_eq!(replacement(0, 2, "").apply("a\r\nb"), None);
    }

    #[test]
    fn places_move_with_the_text() {
        let made = replacement(2, 4, "xyz");
        let moved = [1, 2, 3, 4, 6].map(|at| made.moved(at));
        assert_eq!(moved, [1, 2, 5, 5, 7]);
        let put_in = replacement(2, 2, "x");
        assert_eq!([1, 2, 3].map(|at| put_in.moved(at)), [1, 3, 4]);
    }

    #[test]
    fn two_in_one_place_are_one() {
        let first = replacement(1, 2, "xyz");
        let both = first.then(&replacement(2, 3, "Y!"));
        assert_eq!(both, Some(replacement(1, 2, "xY!z")));
        let text = first.apply("abc").expect("it fits");
        let after = replacement(2, 3, "Y!").apply(&text);
        assert_eq!(both.and_then(|both| both.apply("abc")), after);
        assert_eq!(first.then(&replacement(0, 1, "")), None);
        assert_eq!(first.then(&replacement(4, 5, "")), None);
    }

    #[test]
    fn a_caret_follows_what_keeps_line_breaks_apart() {
        for (text, made, caret, expected) in [
            ("a\rb", replacement(2, 2, "\n> "), 5, "a\r\r\n> |b"),
            ("a\rb", replacement(2, 2, "\nc"), 2, "a\r|\r\ncb"),
            ("a\nb", replacement(1, 1, "x\r"), 3, "ax\r\n|\nb"),
            ("a\nb", replacement(1, 1, "x\r"), 4, "ax\r\n\n|b"),
            ("a\rb\nc", replacement(2, 3, ""), 2, "a\r\n|\nc"),
            ("ab", replacement(1, 1, "\n"), 2, "a\n|b"),
        ] {
            let (made, caret) = made.apart_at(text, caret);
            let mut shown = made.apply(text).expect("it fits");
            shown.insert(caret as usize, '|');
            assert_eq!(shown, expected, "{text:?}");
        }
    }

    #[test]
    fn line_breaks_stay_apart() {
        for (text, made, expected) in [
            ("a\rb\nc", replacement(2, 3, ""), "a\r\n\nc"),
            ("a\rb", replacement(2, 2, "\n"), "a\r\r\nb"),
            ("a\nb", replacement(1, 1, "\r"), "a\r\n\nb"),
            ("a\r\nb", replacement(1, 3, "\r\n"), "a\r\nb"),
            ("ab", replacement(1, 1, "\n"), "a\nb"),
        ] {
            assert_eq!(
                made.apart(text).apply(text).as_deref(),
                Some(expected),
                "{text:?}"
            );
        }
    }
}
