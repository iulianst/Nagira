//! Goes through TeX by its characters, commands, blanks and comments, cut as the engine cuts them.

pub(super) struct Scanner<'a> {
    pub tex: &'a str,
    /// How far it is read. Always between two characters.
    pub at: usize,
}

impl<'a> Scanner<'a> {
    pub(super) const fn new(tex: &'a str) -> Self {
        Self { tex, at: 0 }
    }

    pub(super) fn next(&self) -> Option<char> {
        self.tex[self.at..].chars().next()
    }

    /// Reads `sign` if it is the next one.
    pub(super) fn take(&mut self, sign: char) -> bool {
        let is_next = self.next() == Some(sign);
        if is_next {
            self.at += sign.len_utf8();
        }
        is_next
    }

    /// The command that is next, with its backslash, and its length: letters and `@`, or one other character. A blank
    /// of any kind makes `\ `.
    fn command(&self) -> Option<(&'a str, usize)> {
        let rest = &self.tex[self.at..];
        let name = rest.strip_prefix('\\')?;
        let is_other = |sign: char| !sign.is_ascii_alphabetic() && sign != '@';
        let letters = name.find(is_other).unwrap_or(name.len());
        if letters > 0 {
            return Some((&rest[..=letters], 1 + letters));
        }
        let sign = name.chars().next()?;
        let length = 1 + sign.len_utf8();
        let name = if is_blank(sign) {
            r"\ "
        } else {
            &rest[..length]
        };
        Some((name, length))
    }

    /// The name of the command that is next, with its backslash.
    pub(super) fn command_ahead(&self) -> Option<&'a str> {
        self.command().map(|(name, _)| name)
    }

    /// Reads the command that is next.
    pub(super) fn take_command(&mut self) -> Option<&'a str> {
        let (name, length) = self.command()?;
        self.at += length;
        Some(name)
    }

    /// Reads what is in braces, up to the first `}`.
    pub(super) fn take_braces(&mut self) -> Option<&'a str> {
        let rest = self.tex[self.at..].strip_prefix('{')?;
        let inside = &rest[..rest.find('}')?];
        self.at += inside.len() + 2;
        Some(inside)
    }

    /// Reads the room below a row, such as `[2pt]`, behind its line break. The engine finds it behind comments, but not
    /// behind a blank. `None` if it has no end, or more than a length in it.
    pub(super) fn take_gap(&mut self) -> Option<()> {
        let start = self.at;
        self.skip_comments();
        let Some(rest) = self.tex[self.at..].strip_prefix('[') else {
            self.at = start;
            return Some(());
        };
        let gap = &rest[..rest.find(']')?];
        self.at += gap.len() + 2;
        (!gap.contains(['\\', '%', '{', '}', '['])).then_some(())
    }

    /// Whether a blank or a comment is next.
    pub(super) fn is_at_blanks(&self) -> bool {
        self.next()
            .is_some_and(|sign| is_blank(sign) || sign == '%')
    }

    /// Goes over blanks and comments. Says whether there was a blank that is not of a comment.
    pub(super) fn skip_blanks(&mut self) -> bool {
        let mut has_blank = false;
        while let Some(sign) = self.next() {
            if sign == '%' {
                self.skip_comment();
            } else if is_blank(sign) {
                self.at += 1;
                has_blank = true;
            } else {
                break;
            }
        }
        has_blank
    }

    /// Goes over the blanks that are the end of the name of a command.
    pub(super) fn skip_blanks_of_name(&mut self) {
        while self.next().is_some_and(is_blank) {
            self.at += 1;
        }
    }

    /// Goes over the comments that are next, but not over the blanks between them.
    pub(super) fn skip_comments(&mut self) {
        while self.next() == Some('%') {
            self.skip_comment();
        }
    }

    /// Goes over a comment. Its line break is of it too.
    pub(super) fn skip_comment(&mut self) {
        let rest = &self.tex[self.at..];
        self.at += rest.find('\n').map_or(rest.len(), |end| end + 1);
    }
}

/// What TeX takes for a blank.
pub(super) fn is_blank(sign: char) -> bool {
    matches!(sign, ' ' | '\t' | '\r' | '\n')
}

/// Whether `sign` is a mark that stands on the letter before it.
pub(super) fn is_mark(sign: char) -> bool {
    matches!(sign, '\u{300}'..='\u{36f}')
}

/// Whether the engine can draw the mark `sign` on a letter from a to z.
pub(super) fn is_mark_of_letter(sign: char) -> bool {
    matches!(
        sign,
        '\u{300}'..='\u{304}' | '\u{306}'..='\u{308}' | '\u{30a}'..='\u{30c}' | '\u{327}'
    )
}

/// Whether `sign` is a small letter, digit or sign that is a power or an index by itself, such as `²`.
pub(super) fn is_small(sign: char) -> bool {
    matches!(
        sign,
        '²' | '³' | '¹' | 'ʰ'..='ʸ' | 'ˡ'..='ˣ' | 'ⱼ'
            | '\u{1d2c}'..='\u{1d6a}' | '\u{1dbf}' | '\u{2070}'..='\u{209c}'
    )
}
