//! Reads TeX into parts, from its first byte to its last.
//!
//! It goes back only over the blanks after a part and over a box in `[` and `]`, so the time grows with the length. It
//! stops at `MAX_DEPTH` boxes in each other, so no text can use up the stack.

mod fits;

use nagira_core::ByteRange;

use self::fits::has_marked_sign;
pub(super) use self::fits::{holds_scripts, is_command, reaches_on};
use super::commands::{
    Argument, can_be_in_a_piece, find, is_bracket, is_environment, sign_is_for_text,
    sign_stands_alone,
};
use super::scan::{Scanner, is_blank, is_mark, is_mark_of_letter, is_small};
use super::{BoxId, BoxName, Part, PartId, PartKind, Place, Stop, Tex, TexBox};

/// How many boxes can be in each other within the one that has all. The engine takes no more either.
const MAX_DEPTH: usize = 32;

/// What ends a box. It is not of the box and stays to be read.
#[derive(Clone, Copy)]
enum End {
    /// The end of the TeX.
    Tex,
    /// This character, such as `}`.
    Sign(char),
    /// `\middle` or `\right`.
    Bracket,
    /// `&`, `\\`, `\cr` or `\end`.
    Cell,
}

pub(super) struct Reader<'a> {
    scan: Scanner<'a>,
    /// How many boxes are open.
    depth: usize,
    parts: Vec<Part>,
    boxes: Vec<TexBox>,
    stops: Vec<Stop>,
}

impl<'a> Reader<'a> {
    pub(super) fn read(tex: &'a str) -> Option<Tex> {
        // All offsets fit if the last one does.
        u32::try_from(tex.len()).ok()?;
        if has_marked_sign(tex) {
            return None;
        }
        let mut reader = Self {
            scan: Scanner::new(tex),
            depth: 0,
            parts: Vec::new(),
            boxes: Vec::new(),
            stops: Vec::new(),
        };
        reader.read_box(BoxName::All, false, End::Tex)?;
        Some(Tex {
            parts: reader.parts,
            boxes: reader.boxes,
            stops: reader.stops,
        })
    }

    // Parts and boxes.

    fn stop(&mut self, within: BoxId, is_first: bool) {
        let at = self.scan.at as u32;
        self.stops.push(Stop {
            place: Place { at, within },
            is_first,
            is_last: false,
        });
    }

    fn open_part(&mut self, within: BoxId, kind: PartKind) -> PartId {
        let part = PartId(self.parts.len() as u32);
        let at = self.scan.at as u32;
        self.parts.push(Part {
            range: ByteRange::new(at, at),
            kind,
            within,
            boxes: Vec::new(),
        });
        self.boxes[within.index()].parts.push(part);
        part
    }

    fn close_part(&mut self, part: PartId, kind: PartKind) {
        let end = self.scan.at as u32;
        let part = &mut self.parts[part.index()];
        part.kind = kind;
        part.range.end = end;
        let within = part.within;
        self.stop(within, false);
    }

    fn open_box(&mut self, name: BoxName, is_text: bool) -> Option<BoxId> {
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let id = BoxId(self.boxes.len() as u32);
        let at = self.scan.at as u32;
        self.boxes.push(TexBox {
            range: ByteRange::new(at, at),
            name,
            is_text,
            parts: Vec::new(),
            is_bare: false,
        });
        self.stop(id, true);
        Some(id)
    }

    fn close_box(&mut self, id: BoxId) {
        self.depth -= 1;
        self.boxes[id.index()].range.end = self.scan.at as u32;
        // Behind each part is a stop of the box that the part is in, so the last one is of this box.
        if let Some(stop) = self.stops.last_mut() {
            stop.is_last = true;
        }
    }

    /// Reads a box up to its `end`.
    fn read_box(&mut self, name: BoxName, is_text: bool, end: End) -> Option<BoxId> {
        let id = self.open_box(name, is_text)?;
        loop {
            self.read_blanks(id);
            if self.is_at(end) {
                break;
            }
            self.read_part(id, is_text)?;
        }
        self.close_box(id);
        Some(id)
    }

    fn is_at(&self, end: End) -> bool {
        let is_command = |names: &[&str]| {
            let command = self.scan.command_ahead();
            command.is_some_and(|name| names.contains(&name))
        };
        match end {
            End::Tex => self.scan.at == self.scan.tex.len(),
            End::Sign(sign) => self.scan.next() == Some(sign),
            End::Bracket => is_command(&[r"\middle", r"\right"]),
            End::Cell => self.scan.next() == Some('&') || is_command(&[r"\\", r"\cr", r"\end"]),
        }
    }

    fn read_blanks(&mut self, within: BoxId) {
        if !self.scan.is_at_blanks() {
            return;
        }
        let TexBox { is_text, parts, .. } = &self.boxes[within.index()];
        let before = parts.last().map(|part| self.parts[part.index()].range);
        let before = before.map_or("", |part| {
            &self.scan.tex[part.start as usize..part.end as usize]
        });
        let is_text = *is_text;
        let is_after_name = is_text && takes_blanks(before);
        // It ends with a length, and the engine takes all blanks after one for a part of it.
        let is_after_length = before == r"\enspace";
        let part = self.open_part(within, PartKind::Space);
        if is_after_name {
            // Only those up to a comment are of the name. One behind it can be seen.
            self.scan.skip_blanks_of_name();
        }
        let has_blank = self.scan.skip_blanks();
        self.parts[part.index()].range.end = self.scan.at as u32;
        if is_text && has_blank && !is_after_length {
            self.stop(within, false);
        }
    }

    fn read_part(&mut self, within: BoxId, is_text: bool) -> Option<()> {
        if !is_text && matches!(self.scan.next()?, '^' | '_' | '\'') {
            return self.read_scripts(within);
        }
        let part = self.open_part(within, PartKind::Sign);
        let sign = self.scan.next()?;
        let kind = self.read_base(part, is_text)?;
        if is_text {
            self.take_same_signs(sign);
        } else if matches!(kind, PartKind::Sign | PartKind::Built) {
            self.take_limits();
        }
        self.close_part(part, kind);
        Some(())
    }

    /// Reads the `part` that begins here, without the scripts at it.
    fn read_base(&mut self, part: PartId, is_text: bool) -> Option<PartKind> {
        let sign = self.scan.next()?;
        match sign {
            '\\' => return self.read_command(part, is_text),
            '{' => {
                self.read_braces(part, BoxName::Group, is_text)?;
                return Some(PartKind::Built);
            }
            '$' if is_text => {
                self.scan.at += 1;
                self.read_box_of(part, BoxName::Group, false, End::Sign('$'))?;
                self.scan.at += 1;
                return Some(PartKind::Built);
            }
            '~' => {
                self.scan.at += 1;
                return Some(PartKind::Space);
            }
            '}' | '&' | '#' | '$' | '^' | '_' => return None,
            '\'' if !is_text => return None,
            // The engine reads `x²` as `x^2`, but takes the `²` for a sign where it stands first.
            _ if !is_text && is_small(sign) => return None,
            _ if is_text && !sign_is_for_text(sign) => return None,
            _ if sign.is_ascii_control() => return None,
            _ => self.scan.at += sign.len_utf8(),
        }
        // The engine takes a letter and its marks as one.
        while let Some(mark) = self.scan.next().filter(|&sign| is_mark(sign)) {
            if sign.is_ascii_alphabetic() && !is_mark_of_letter(mark) {
                return None;
            }
            self.scan.at += mark.len_utf8();
        }
        Some(PartKind::Sign)
    }

    /// Reads the signs that the engine draws as one with the `sign` before them: `--`, `---`, `''` and two backticks.
    fn take_same_signs(&mut self, sign: char) {
        let more = match sign {
            '-' => 2,
            '\'' | '`' => 1,
            _ => 0,
        };
        for _ in 0..more {
            let end = self.scan.at;
            self.scan.skip_comments();
            if !self.scan.take(sign) {
                self.scan.at = end;
                return;
            }
        }
    }

    /// Reads all `\limits` and `\nolimits` that are next. The blanks before them are of the part then too.
    fn take_limits(&mut self) {
        loop {
            let end = self.scan.at;
            self.scan.skip_blanks();
            if !matches!(self.scan.take_command(), Some(r"\limits" | r"\nolimits")) {
                self.scan.at = end;
                return;
            }
        }
    }

    // Boxes of a part.

    /// Reads a box of `part` up to its `end`.
    fn read_box_of(&mut self, part: PartId, name: BoxName, is_text: bool, end: End) -> Option<()> {
        let id = self.read_box(name, is_text, end)?;
        self.parts[part.index()].boxes.push(id);
        Some(())
    }

    fn read_braces(&mut self, part: PartId, name: BoxName, is_text: bool) -> Option<()> {
        self.scan.at += 1;
        self.read_box_of(part, name, is_text, End::Sign('}'))?;
        self.scan.at += 1;
        Some(())
    }

    /// Reads a box in braces, or one that is a sign or a command. A command with boxes can be one only where the
    /// engine reads these too, as for `x^\frac{a}{b}`.
    fn read_argument(
        &mut self,
        part: PartId,
        name: BoxName,
        is_text: bool,
        takes_boxes: bool,
    ) -> Option<()> {
        self.scan.skip_blanks();
        match self.scan.next()? {
            '{' => return self.read_braces(part, name, is_text),
            '$' => return None,
            '\\' => {
                let command = find(self.scan.command_ahead()?)?;
                let fits = if takes_boxes {
                    command.stands_alone
                } else {
                    command.arguments.is_empty()
                };
                if !fits || command.kind == PartKind::Switch {
                    return None;
                }
            }
            sign if takes_boxes && !sign_stands_alone(sign) => return None,
            _ => {}
        }
        let within = self.open_box(name, is_text)?;
        self.boxes[within.index()].is_bare = true;
        self.parts[part.index()].boxes.push(within);
        let inner = self.open_part(within, PartKind::Sign);
        let kind = self.read_base(inner, is_text)?;
        self.close_part(inner, kind);
        self.close_box(within);
        Some(())
    }

    /// Reads what is between `open` and `close` without a look at what it means. A command that is not known could
    /// give others a new meaning, so there is none in it.
    fn skip_piece(&mut self, open: char, close: char) -> Option<()> {
        self.scan.skip_blanks();
        if !self.scan.take(open) {
            return None;
        }
        let mut depth = 0_usize;
        loop {
            let sign = self.scan.next()?;
            match sign {
                '%' => {
                    self.scan.skip_comment();
                    continue;
                }
                '\\' => {
                    let name = self.scan.take_command()?;
                    if !can_be_in_a_piece(name) {
                        return None;
                    }
                    continue;
                }
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                _ if depth == 0 && sign == close => {
                    self.scan.at += 1;
                    return Some(());
                }
                '}' => return None,
                _ => {}
            }
            self.scan.at += sign.len_utf8();
        }
    }

    /// Reads a bracket that can grow, or the full stop for none.
    fn take_bracket(&mut self) -> Option<()> {
        self.scan.skip_blanks_of_name();
        self.scan.skip_comments();
        let sign = self.scan.next()?;
        if sign == '\\' {
            return is_bracket(self.scan.take_command()?).then_some(());
        }
        self.scan.at += sign.len_utf8();
        r"()[]<>|/.".contains(sign).then_some(())
    }

    // Scripts and commands.

    /// Reads the powers, indices and `'` that are next. A second power or index is an error of the engine too, and so
    /// is a `'` after a power.
    fn read_scripts(&mut self, within: BoxId) -> Option<()> {
        let part = self.open_part(within, PartKind::Scripts);
        let (mut has_power, mut has_index) = (false, false);
        let mut end = self.scan.at;
        while let Some(sign @ ('^' | '_' | '\'')) = self.scan.next() {
            let has_one = if sign == '_' {
                &mut has_index
            } else {
                &mut has_power
            };
            if *has_one {
                return None;
            }
            *has_one = true;
            while self.scan.take('\'') {}
            if sign != '\'' || self.scan.next() == Some('^') {
                self.scan.at += 1;
                let name = if sign == '_' {
                    BoxName::Index
                } else {
                    BoxName::Power
                };
                self.read_argument(part, name, false, true)?;
            }
            end = self.scan.at;
            self.scan.skip_blanks();
        }
        self.scan.at = end;
        self.close_part(part, PartKind::Scripts);
        Some(())
    }

    fn read_command(&mut self, part: PartId, is_text: bool) -> Option<PartKind> {
        let name = self.scan.take_command()?;
        match name {
            r"\ " => return Some(PartKind::Space),
            r"\left" if !is_text => return self.read_left(part),
            r"\begin" if !is_text => return self.skip_environment(),
            _ => {}
        }
        let command = find(name)?;
        if !command.is_for(is_text) {
            return None;
        }
        if command.has_star {
            self.scan.skip_blanks_of_name();
            let has_blank = self.scan.skip_blanks();
            // Behind a comment and a blank, a `*` is what the engine takes for the name of an `\operatorname`.
            if self.scan.take('*') && has_blank {
                return None;
            }
        }
        let mut has_optional = false;
        if let Some(argument) = command.optional {
            self.scan.skip_blanks();
            has_optional = self.scan.next() == Some('[');
            if has_optional {
                self.read_optional(part, argument, is_text)?;
            }
        } else if command.reads_as_power {
            if name.ends_with(|sign: char| sign.is_ascii_alphabetic()) {
                self.scan.skip_blanks_of_name();
            }
            self.scan.skip_comments();
            // In a text the engine takes a blank here for the box, as in `\' e`.
            if self.scan.next().is_some_and(is_blank) {
                return None;
            }
        }
        // As the engine does it: after an index, a root takes only the command itself.
        let takes_boxes = command.reads_as_power && !has_optional;
        for &argument in command.arguments {
            match argument {
                Argument::Box(name) => self.read_argument(part, name, is_text, takes_boxes)?,
                Argument::Text(name) => self.read_argument(part, name, true, false)?,
                Argument::Piece => self.skip_piece('{', '}')?,
                Argument::Bracket => self.take_bracket()?,
            }
        }
        match name {
            r"\color" => self.take_colored()?,
            r"\colon" | r"\dots" if !self.fits_what_follows(name, is_text) => return None,
            r"\mod" | r"\pmod" | r"\pod" if !self.fits_without_braces(name, part) => return None,
            _ => {}
        }
        Some(command.kind)
    }

    /// Reads the box in `[` and `]`.
    fn read_optional(&mut self, part: PartId, argument: Argument, is_text: bool) -> Option<()> {
        let start = self.scan.at;
        self.skip_piece('[', ']')?;
        let Argument::Box(name) = argument else {
            return Some(());
        };
        // The engine looks for the `]` before it reads what is in the box. So one in a `\left[…\right]` ends it too.
        let end = self.scan.at;
        self.scan.at = start + 1;
        let within = self.read_box(name, is_text, End::Sign(']'))?;
        self.parts[part.index()].boxes.push(within);
        self.scan.at += 1;
        (self.scan.at == end && !self.loses_braces(within)).then_some(())
    }

    /// Reads the braces after a `\color{…}`. It colors all that follows, but is mostly written as if it had this box.
    fn take_colored(&mut self) -> Option<()> {
        let end = self.scan.at;
        self.scan.skip_blanks();
        if self.scan.next() == Some('{') {
            return self.skip_piece('{', '}');
        }
        self.scan.at = end;
        Some(())
    }

    /// Reads what is after a `\left`, up to the bracket of its `\right`.
    fn read_left(&mut self, part: PartId) -> Option<PartKind> {
        self.take_bracket()?;
        loop {
            self.read_box_of(part, BoxName::Brackets, false, End::Bracket)?;
            let name = self.scan.take_command()?;
            self.take_bracket()?;
            if name == r"\right" {
                return Some(PartKind::Built);
            }
        }
    }

    /// Reads an environment from behind its `\begin`. Its cells are read as boxes, to refuse what the reader does not
    /// understand, but only the piece as a whole is kept.
    fn skip_environment(&mut self) -> Option<PartKind> {
        let name = self.take_environment()?;
        let kept = (self.parts.len(), self.boxes.len(), self.stops.len());
        loop {
            self.read_box(BoxName::Group, false, End::Cell)?;
            if !self.scan.take('&') && self.scan.take_command()? == r"\end" {
                break;
            }
        }
        self.parts.truncate(kept.0);
        self.boxes.truncate(kept.1);
        self.stops.truncate(kept.2);
        (self.take_environment()? == name).then_some(PartKind::Whole)
    }

    /// Reads the name of an environment with its braces.
    fn take_environment(&mut self) -> Option<&'a str> {
        self.scan.skip_blanks();
        let rest = self.scan.tex[self.scan.at..].strip_prefix('{')?;
        let name = &rest[..rest.find('}')?];
        self.scan.at += name.len() + 2;
        is_environment(name).then_some(name)
    }
}

/// Whether this part ends with the name of a command. The blanks after it are of the name then, and cannot be seen.
fn takes_blanks(part: &str) -> bool {
    part.rsplit_once('\\').is_some_and(|(_, name)| {
        name.chars().all(|sign| sign.is_ascii_alphabetic()) || name.chars().all(is_blank)
    })
}
