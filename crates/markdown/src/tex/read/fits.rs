//! What the engine cannot read although each piece of it is right, or reads in another way than the reader does.

use super::Reader;
use crate::tex::commands::{find, sign_makes_dots_high, sign_stands_alone};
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
            let part = &self.parts[part.index()];
            if reaches_on(self.scan.tex, part) {
                return false;
            }
            // Those in the box of a `\mod` within this one count too.
            has_scripts |=
                part.kind == PartKind::Scripts || is_command(self.scan.tex, part, r"\mod");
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

/// Whether `part` changes all that follows it in its box: a switch or a `\color`.
pub(in crate::tex) fn reaches_on(tex: &str, part: &Part) -> bool {
    part.kind == PartKind::Switch || is_command(tex, part, r"\color")
}

/// Whether a power behind `part` is surely of all of it and beside it: a plain sign, or braces. The engine takes many
/// commands for several signs, or puts the power over or under them.
pub(in crate::tex) fn holds_scripts(tex: &str, part: &Part) -> bool {
    let part_tex = &tex[part.range.start as usize..part.range.end as usize];
    let is_sign = part.kind == PartKind::Sign;
    match Scanner::new(part_tex).command_ahead() {
        // Anything behind the name is a `\limits`.
        Some(name) => {
            is_sign && name == part_tex && find(name).is_some_and(|command| command.stands_alone)
        }
        None if is_sign => !part_tex.contains('\\') && part_tex.chars().all(sign_stands_alone),
        None => part_tex.starts_with('{') && part_tex.ends_with('}'),
    }
}

/// Whether `part` is the command `name`, with all that it takes.
pub(in crate::tex) fn is_command(tex: &str, part: &Part, name: &str) -> bool {
    Scanner::new(&tex[part.range.start as usize..]).command_ahead() == Some(name)
}

/// Whether a mark stands on a digit or a sign, such as a `}`. The engine takes both as one sign, and knows none like
/// it. What is before the formula there ends with a `}` too.
pub(super) fn has_marked_sign(tex: &str) -> bool {
    let is_sign = |sign: char| sign.is_ascii_digit() || sign.is_ascii_punctuation();
    let after = tex.chars().skip(1);
    let mut pairs = tex.chars().zip(after);
    tex.starts_with(is_mark) || pairs.any(|(sign, next)| is_mark(next) && is_sign(sign))
}
