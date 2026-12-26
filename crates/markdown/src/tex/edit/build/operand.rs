//! Finds what is before the caret that belongs into a fraction.

use nagira_core::ByteRange;

use crate::tex::commands::{Argument, Bracket, bracket, find, sign_is_operand};
use crate::tex::edit::find::slice;
use crate::tex::read::reaches_on;
use crate::tex::scan::Scanner;
use crate::tex::{BoxId, BoxName, Part, PartId, PartKind, Place, Tex};

const TEXTCOLOR: &str = r"\textcolor";

/// The box that has all of the TeX.
const ALL: BoxId = BoxId(0);

/// The parts before `end`, back to an operator, a comparison or an open bracket. What is between two brackets counts as
/// one with them, and scripts with what they stand at. Of all else that is not surely an operand it is taken that it ends
/// the fraction: a comma, a wide space, or a switch, also between two brackets, since that is for what is behind the
/// fraction too.
pub(super) fn numerator(tex: &str, read: &Tex, end: Place) -> ByteRange {
    let parts = &read.boxes[end.within.index()].parts;
    let count = parts.partition_point(|id| read.parts[id.index()].range.end <= end.at);
    let parts = &parts[..count];
    let part = |index: usize| &read.parts[parts[index].index()];
    let opening = opening(tex, read, parts);
    let mut start = end.at;
    let mut index = count;
    while let Some(last) = index.checked_sub(1) {
        let mut first = last;
        if part(last).kind == PartKind::Scripts {
            let base = (0..last).rfind(|&index| !read.is_hidden(part(index)));
            let Some(base) = base else {
                // They are of nothing, or of a sign before the box.
                break;
            };
            first = base;
        }
        if let Some(open) = opening[first] {
            if (open..first).any(|index| reaches_on(tex, part(index))) {
                break;
            }
            first = open;
        } else if !is_operand(tex, read, part(first)) {
            break;
        }
        index = first;
        if part(first).kind != PartKind::Space {
            start = part(first).range.start;
        }
    }
    let first = parts.partition_point(|id| read.parts[id.index()].range.start < start);
    if let Some(&id) = parts.get(first) {
        // Without the sign that it strikes, a `\not` would strike the fraction.
        let stroke = read.with_strokes_before(tex, id);
        start = read.parts[stroke.index()].range.start;
    }
    ByteRange::new(start, end.at)
}

/// For each of the `parts` that is a bracket which closes, the number of the one that opens.
///
/// A line such as `|` opens at the start, behind an operator and behind what opens. Else it closes the last open one, if
/// there is one. One behind an operand that closes nothing and has scripts, as in `f|_0^1`, opens nothing either.
fn opening(tex: &str, read: &Tex, parts: &[PartId]) -> Vec<Option<usize>> {
    let mut opening = vec![None; parts.len()];
    let mut open = Open::default();
    let (mut is_behind_operand, mut is_loose) = (false, false);
    for (index, id) in parts.iter().enumerate() {
        let part = &read.parts[id.index()];
        match part.kind {
            PartKind::Space => continue,
            // What is behind the limits of a sum is behind the sum.
            PartKind::Scripts => {
                if std::mem::take(&mut is_loose) {
                    open.lines.pop();
                }
                continue;
            }
            _ => {}
        }
        let bracket = bracket_of(tex, read, part);
        is_loose = false;
        match bracket {
            Some(Bracket::Bar) => {
                opening[index] = is_behind_operand.then(|| open.take_line()).flatten();
                if opening[index].is_none() {
                    // The line of a `⟨a|` stays, also with scripts, since that has no other bracket.
                    let ends_angle = is_behind_operand && open.is_in_angle();
                    is_loose = is_behind_operand && !ends_angle;
                    open.lines.push((index, ends_angle));
                }
            }
            Some(bracket) if bracket.opens() => open.brackets.push((index, bracket)),
            Some(bracket) => opening[index] = open.take_other_side(bracket),
            None => {}
        }
        is_behind_operand = match bracket {
            Some(Bracket::Bar) => opening[index].is_some(),
            Some(bracket) => bracket.closes(),
            None => is_operand(tex, read, part),
        };
    }
    opening
}

/// The numbers of the brackets and of the lines that are open.
#[derive(Default)]
struct Open {
    brackets: Vec<(usize, Bracket)>,
    /// With it is whether the line can be the other side of an angle, as in `⟨a|`. No other line closes such a one.
    lines: Vec<(usize, bool)>,
}

impl Open {
    /// Whether the last open bracket is an angle.
    fn is_in_angle(&self) -> bool {
        let last = self.brackets.last();
        last.is_some_and(|&(_, bracket)| bracket == Bracket::OpensAngle)
    }

    /// Takes the last line, if it is no side of an angle and no bracket is open behind it.
    fn take_line(&mut self) -> Option<usize> {
        let bracket = self.brackets.last().map(|&(index, _)| index);
        let last = self
            .lines
            .pop_if(|(line, ends_angle)| !*ends_angle && Some(*line) > bracket);
        last.map(|(line, _)| line)
    }

    /// Takes what goes with `closing`. All kinds go together, as in `[0,1)`, but an angle goes with a line, as in
    /// `|a⟩`, unless another angle is open, and a `)` leaves the `⟨a|` before it alone.
    fn take_other_side(&mut self, closing: Bracket) -> Option<usize> {
        if closing == Bracket::ClosesAngle
            && !self.is_in_angle()
            && let Some(line) = self.take_line()
        {
            return Some(line);
        }
        while let Some((last, bracket)) = self.brackets.pop() {
            // A line that is open there was none that goes with another one.
            let has_line = self.lines.last().is_some_and(|&(line, _)| line > last);
            while self.lines.pop_if(|(line, _)| *line > last).is_some() {}
            if closing == Bracket::ClosesAngle || !(has_line && bracket == Bracket::OpensAngle) {
                return Some(last);
            }
        }
        None
    }
}

/// What `part` does if it is a bracket, or a command such as `\big` with one. The name of some commands says the side,
/// whatever the bracket is, as in `\bigr|` and `\bigl]0,1\bigr[`.
fn bracket_of(tex: &str, read: &Tex, part: &Part) -> Option<Bracket> {
    let sign = slice(tex, part.range);
    let mut scan = Scanner::new(sign);
    let name = scan.command_ahead();
    match (part.kind, name) {
        (PartKind::Built, Some(r"\mathopen")) => return Some(Bracket::Opens),
        (PartKind::Built, Some(r"\mathclose")) => return Some(Bracket::Closes),
        (PartKind::Sign, _) => {}
        _ => {
            if let Some((tex, read)) = colored(sign) {
                return bracket_of(tex, &read, only_sign(&read, ALL)?);
            }
            return bracket_of(tex, read, only_sign(read, dressed(tex, read, part)?)?);
        }
    }
    let is_sized = |name: &&str| {
        find(name).is_some_and(|command| matches!(command.arguments, [Argument::Bracket]))
    };
    let Some(name) = name.filter(is_sized) else {
        return bracket(sign);
    };
    scan.take_command();
    scan.skip_blanks();
    let bracket = bracket(&sign[scan.at..]);
    match name.chars().last() {
        Some('l') => Some(bracket.filter(|it| it.opens()).unwrap_or(Bracket::Opens)),
        Some('r') => Some(bracket.filter(|it| it.closes()).unwrap_or(Bracket::Closes)),
        // It stands between two sides.
        Some('m') => None,
        _ => bracket,
    }
}

/// The box of a command that only changes how a sign looks, such as `\bm`, `\hat` or `\overset`. The part is what is in
/// there then. `None` for other commands, and for those that say what their box is.
fn dressed(tex: &str, read: &Tex, part: &Part) -> Option<BoxId> {
    let name = Scanner::new(slice(tex, part.range)).command_ahead()?;
    let says_what_it_is = matches!(name, r"\mathord" | r"\mathinner" | r"\operatorname");
    let within = *part.boxes.last()?;
    let is_dress = matches!(
        read.boxes[within.index()].name,
        BoxName::Group | BoxName::Letters
    );
    (is_dress && !says_what_it_is && find(name)?.is_operand).then_some(within)
}

/// What a `\textcolor` colors, read by itself. `None` for other parts, and where it cannot be read or another one is in
/// there, so that nothing is read more than a few times. Such a color counts as a letter.
fn colored(own: &str) -> Option<(&str, Tex)> {
    let (_, content) = own.strip_prefix(TEXTCOLOR)?.split_once('}')?;
    let mut scan = Scanner::new(content);
    scan.skip_blanks();
    let content = content[scan.at..].strip_prefix('{')?.strip_suffix('}')?;
    if content.contains(TEXTCOLOR) {
        return None;
    }
    Some((content, Tex::read(content)?))
}

/// The one part that can be seen in the box, if it is one.
fn only_sign(read: &Tex, within: BoxId) -> Option<&Part> {
    let parts = read.boxes[within.index()].parts.iter();
    let mut seen = parts
        .map(|id| &read.parts[id.index()])
        .filter(|part| !read.is_hidden(part));
    seen.next().filter(|_| seen.next().is_none())
}

/// Whether not all signs in the box end a fraction, as they do in `:=` and `\not=`.
fn has_operand(tex: &str, read: &Tex, within: BoxId) -> bool {
    let parts = read.boxes[within.index()].parts.iter();
    let mut signs = parts
        .map(|id| &read.parts[id.index()])
        .filter(|part| !matches!(part.kind, PartKind::Space | PartKind::Scripts))
        .peekable();
    signs.peek().is_none() || signs.any(|part| is_operand(tex, read, part))
}

/// Whether `part`, which is not scripts, can be in a fraction with what is beside it.
fn is_operand(tex: &str, read: &Tex, part: &Part) -> bool {
    if let Some(bracket) = bracket_of(tex, read, part) {
        // One that closes and has no other one is like the `!` of `n!`.
        return bracket.closes();
    }
    let own = slice(tex, part.range);
    if own.ends_with("limits") {
        // What is under and over it makes it like a sum.
        return false;
    }
    if let Some(within) = dressed(tex, read, part) {
        return has_operand(tex, read, within);
    }
    let mut scan = Scanner::new(own);
    let Some(name) = scan.take_command() else {
        let sign = own.chars().next();
        return part.kind != PartKind::Sign || sign.is_some_and(sign_is_operand);
    };
    match name {
        r"\ " | r"\left" | r"\begin" => true,
        TEXTCOLOR => colored(own).is_none_or(|(tex, read)| has_operand(tex, &read, ALL)),
        // The star makes it like a sum too.
        r"\operatorname" => {
            scan.skip_blanks();
            scan.next() != Some('*')
        }
        _ => find(name).is_some_and(|command| command.is_operand),
    }
}
