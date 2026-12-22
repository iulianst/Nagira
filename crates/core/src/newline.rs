//! Line endings: the style a document's new line breaks take.
//!
//! A document keeps the line endings it has. A new break takes the document's dominant style, so a
//! CRLF file gains CRLF line breaks, and nothing else in the text changes.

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
}
