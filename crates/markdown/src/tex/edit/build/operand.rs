//! Finds what is before the caret that belongs into a fraction.

use nagira_core::ByteRange;

use crate::tex::commands::{Argument, Bracket, bracket, find, sign_is_operand};
use crate::tex::edit::find::slice;
use crate::tex::read::reaches_on;
use crate::tex::scan::Scanner;
use crate::tex::{Part, PartId, PartKind, Place, Tex};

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
                // The line of a `⟨a|_1` stays, since that has no other bracket.
                if std::mem::take(&mut is_loose) && !open.is_in_angle() {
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
                    is_loose = is_behind_operand;
                    open.lines.push(index);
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
    lines: Vec<usize>,
}

impl Open {
    /// Whether the last open bracket is an angle.
    fn is_in_angle(&self) -> bool {
        let last = self.brackets.last();
        last.is_some_and(|&(_, bracket)| bracket == Bracket::OpensAngle)
    }

    /// Takes the last line, if no bracket is open behind it.
    fn take_line(&mut self) -> Option<usize> {
        let bracket = self.brackets.last().map(|&(index, _)| index);
        self.lines.pop_if(|line| Some(*line) > bracket)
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
            let has_line = self.lines.last() > Some(&last);
            while self.lines.pop_if(|line| *line > last).is_some() {}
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
        _ => return bracket_of(tex, read, only_sign(tex, read, part)?),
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

/// The parts in the last box of a command such as `\bm`, which is what is in there then. `None` for other commands.
fn dressed<'a>(
    tex: &str,
    read: &'a Tex,
    part: &Part,
) -> Option<impl Iterator<Item = &'a Part> + use<'a>> {
    let name = Scanner::new(slice(tex, part.range)).command_ahead()?;
    if !matches!(
        name,
        r"\overset" | r"\underset" | r"\bm" | r"\boldsymbol" | r"\pmb"
    ) {
        return None;
    }
    let parts = &read.boxes[part.boxes.last()?.index()].parts;
    Some(parts.iter().map(|id| &read.parts[id.index()]))
}

/// The one part that can be seen in there, if it is one.
fn only_sign<'a>(tex: &str, read: &'a Tex, part: &Part) -> Option<&'a Part> {
    let mut seen = dressed(tex, read, part)?.filter(|part| !read.is_hidden(part));
    seen.next().filter(|_| seen.next().is_none())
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
    if let Some(parts) = dressed(tex, read, part) {
        // It ends the fraction if all signs in there do, as in `:=` and `\not=`.
        let is_sign = |part: &&Part| !matches!(part.kind, PartKind::Space | PartKind::Scripts);
        let mut signs = parts.filter(is_sign).peekable();
        return signs.peek().is_none() || signs.any(|part| is_operand(tex, read, part));
    }
    let mut scan = Scanner::new(own);
    let Some(name) = scan.take_command() else {
        let sign = own.chars().next();
        return part.kind != PartKind::Sign || sign.is_some_and(sign_is_operand);
    };
    match name {
        r"\ " | r"\left" | r"\begin" => true,
        // The star makes it like a sum too.
        r"\operatorname" => {
            scan.skip_blanks();
            scan.next() != Some('*')
        }
        _ => find(name).is_some_and(|command| command.is_operand),
    }
}
