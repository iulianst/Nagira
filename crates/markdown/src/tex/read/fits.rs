//! What the engine cannot read although each piece of it is right, or reads in another way than the reader does.

use super::Reader;
use crate::tex::commands::sign_makes_dots_high;
use crate::tex::scan::{Scanner, is_blank, is_mark};
use crate::tex::{BoxId, Part, PartId, PartKind};

impl Reader<'_> {
    /// Whether the engine reads `\colon` or `\dots` before what is next.
    pub(super) fn fits_what_follows(&mut self, name: &str, is_text: bool) -> bool {
        let end = self.scan.at;
        self.scan.skip_blanks();
        let fits = if name == r"\dots" {
            // The high dots are not for a text.
            !is_text || !self.scan.next().is_some_and(sign_makes_dots_high)
        } else {
            // Its last piece takes no limits.
            !self.is_before_limits()
        };
        self.scan.at = end;
        fits
    }

    /// Whether the box of a `\mod`, `\pmod` or `\pod` can be drawn without its braces, since the engine takes them off.
    /// A switch or a color in it is then for all that follows. Scripts and `\limits` behind a `\mod` are of the last
    /// sign in its box.
    pub(super) fn fits_without_braces(&mut self, name: &str, part: PartId) -> bool {
        let boxes = self.parts[part.index()].boxes.iter();
        let parts = boxes.flat_map(|id| &self.boxes[id.index()].parts);
        let mut has_scripts = false;
        for part in parts {
            let Part { range, kind, .. } = &self.parts[part.index()];
            let command = Scanner::new(&self.scan.tex[range.start as usize..]).command_ahead();
            if *kind == PartKind::Switch || command == Some(r"\color") {
                return false;
            }
            // Those in the box of a `\mod` within this one count too.
            has_scripts |= *kind == PartKind::Scripts || command == Some(r"\mod");
        }
        if name != r"\mod" {
            return true;
        }
        let end = self.scan.at;
        self.scan.skip_blanks();
        let is_before_scripts = matches!(self.scan.next(), Some('^' | '_' | '\''));
        let is_before_limits = self.is_before_limits();
        self.scan.at = end;
        !(is_before_limits || has_scripts && is_before_scripts)
    }

    fn is_before_limits(&self) -> bool {
        matches!(self.scan.command_ahead(), Some(r"\limits" | r"\nolimits"))
    }

    /// Whether what is in `[` and `]` starts with a `{` and ends with the `}` of another pair. The engine takes both
    /// off, as if they were one pair, so it cannot read `[{a}_{b}]`.
    pub(super) fn loses_braces(&self, within: BoxId) -> bool {
        let parts = self.boxes[within.index()].parts.iter().map(|part| {
            let range = self.parts[part.index()].range;
            &self.scan.tex[range.start as usize..range.end as usize]
        });
        let mut parts =
            parts.filter(|part| !part.starts_with(|sign| is_blank(sign) || sign == '%'));
        let starts = parts.next().is_some_and(|part| part.starts_with('{'));
        let ends = |part: &str| part.ends_with('}') && !part.ends_with(r"\}");
        starts && parts.next_back().is_some_and(ends)
    }
}

/// Whether a mark stands on a digit or a sign, such as a `}`. The engine takes both as one sign, and knows none like
/// it.
pub(super) fn has_marked_sign(tex: &str) -> bool {
    let is_sign = |sign: char| sign.is_ascii_digit() || sign.is_ascii_punctuation();
    let after = tex.chars().skip(1);
    tex.chars()
        .zip(after)
        .any(|(sign, next)| is_mark(next) && is_sign(sign))
}
