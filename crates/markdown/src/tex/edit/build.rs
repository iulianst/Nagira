//! Builds parts at the caret: a fraction of what is before it, a power or an index, and what a button puts in.
//!
//! A part that is built around something takes all of it: its power, its `'` and the limits of a sum stay with what they
//! belong to, and a `\not` with the sign that it strikes. A part that is put in goes behind them.

mod operand;
#[cfg(test)]
mod tests;

use std::ops::Range;

use nagira_core::{ByteRange, Replacement};

use self::operand::numerator;
use super::attempt::{Attempt, in_braces, needs_blank, with_blanks};
use super::find::slice;
use super::take::{has_scripts, script_before};
use super::{TexEdited, type_sign};
use crate::tex::read::reaches_on;
use crate::tex::scan::is_blank;
use crate::tex::{BoxId, BoxName, Part, PartId, PartKind, Place, Stop, Tex, TexBox};

/// Stands in a template for a box.
const BOX: char = '¦';

/// A script that a sign can have one of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Script {
    /// What a `^` begins.
    Power,
    /// What a `_` begins.
    Index,
}

/// Makes a fraction of what is before `place`, back to an operator, a comparison or an open bracket. The caret is in the
/// denominator, or in the numerator if nothing is there.
///
/// In a text it types a `/`. `None` where the edit cannot be read again.
#[must_use]
pub fn fraction(tex: &str, read: &Tex, place: Place) -> Option<TexEdited> {
    read.position(place)?;
    let within = &read.boxes[place.within.index()];
    if within.is_text {
        return type_sign(tex, read, place, '/');
    }
    if within.is_bare {
        return in_braces(tex, read, place.within, |tex, read| {
            fraction(tex, read, moved(place))
        });
    }
    let end = read.behind_what_is_at(tex, place);
    let range = numerator(tex, read, end);
    build(tex, read, place.within, range, r"\frac{¦}{¦}")
}

/// Puts an empty power or index on what is before `place`. If it has one, the caret goes to the end of that, and the
/// edit changes nothing.
///
/// In a text it types the sign. `None` where the edit cannot be read again.
#[must_use]
pub fn script(tex: &str, read: &Tex, place: Place, script: Script) -> Option<TexEdited> {
    read.position(place)?;
    let within = &read.boxes[place.within.index()];
    let (sign, name) = match script {
        Script::Power => ('^', BoxName::Power),
        Script::Index => ('_', BoxName::Index),
    };
    if within.is_text {
        return type_sign(tex, read, place, sign);
    }
    if within.is_bare {
        return in_braces(tex, read, place.within, |tex, read| {
            self::script(tex, read, moved(place), script)
        });
    }
    let end = read.behind_what_is_at(tex, place);
    let is_scripts = |id: &PartId| read.parts[id.index()].kind == PartKind::Scripts;
    // At the start of the box, those behind the caret are of nothing before it.
    let scripts = read.beside(end, false).or_else(|| read.beside(end, true));
    let Some(id) = scripts.filter(is_scripts) else {
        let number = read.number_after(end.at);
        return put_script(tex, read, end.at, sign, number..number, true);
    };
    let scripts = &read.parts[id.index()];
    let mut boxes = scripts.boxes.iter();
    let is_named = |id: &&BoxId| read.boxes[id.index()].name == name;
    if let Some(&there) = boxes.clone().find(is_named) {
        let (_, last) = read.ends_of(there)?;
        let place = read.stops[last].place;
        let nothing = Replacement {
            range: ByteRange::new(place.at, place.at),
            text: String::new(),
        };
        return Some(TexEdited {
            made: nothing,
            place,
        });
    }
    // All of them are one part, so its old end goes.
    let at = scripts.range.end;
    let number = read.number_after(at);
    let behind = put_script(tex, read, at, sign, number - 1..number, true);
    behind.or_else(|| {
        // A power goes right behind a `'`, and so before an index.
        let first = &read.boxes[boxes.next()?.index()];
        let (at, _) = script_before(tex, read, scripts, first.range.start);
        let number = read.number_after(at);
        put_script(tex, read, at, sign, number..number, false)
    })
}

/// Puts an empty script with this `sign` at the byte `at`, in the place of the stops `gone`. No other script is behind it
/// if it `is_last`.
fn put_script(
    tex: &str,
    read: &Tex,
    at: u32,
    sign: char,
    gone: Range<usize>,
    is_last: bool,
) -> Option<TexEdited> {
    let (caret, end) = (at + 2, at + 3);
    let attempt = Attempt {
        made: Replacement {
            range: ByteRange::new(at, at),
            text: format!("{sign}{{}}"),
        },
        gone,
        stops: if is_last {
            vec![caret, end]
        } else {
            vec![caret]
        },
        caret,
    };
    attempt.edit(tex, read)
}

/// Puts in the `template`, which has a `¦` for each box. What is in `selected`, whole parts of the box of `place`, goes
/// into the first one. The caret is in the first empty box, or else behind what was selected, and without a box behind
/// all of it. A template without a box takes the place of what is selected. A grid can be one piece with what was selected,
/// such as some chemistry, and the caret is behind it then.
///
/// `None` in a text, and where the edit cannot be read again.
#[must_use]
pub fn insert(
    tex: &str,
    read: &Tex,
    place: Place,
    selected: Option<ByteRange>,
    template: &str,
) -> Option<TexEdited> {
    read.position(place)?;
    let within = &read.boxes[place.within.index()];
    if within.is_text {
        return None;
    }
    if within.is_bare {
        return in_braces(tex, read, place.within, |tex, read| {
            let selected = selected.map(|range| ByteRange::new(range.start + 1, range.end + 1));
            insert(tex, read, moved(place), selected, template)
        });
    }
    let has_box = template.contains(BOX);
    let run = selected.and_then(|range| read.seen_in(place.within, range));
    let range = match (selected, run) {
        (Some(selected), Some((first, last))) => {
            let start = read.parts[first.index()].range.start;
            let seen = ByteRange::new(start, read.parts[last.index()].range.end);
            if seen.start < selected.start || selected.end < seen.end {
                // It cuts a part.
                return None;
            }
            if has_box {
                whole(tex, read, place, (first, last))?
            } else {
                seen
            }
        }
        _ if has_box => {
            let Place { at, .. } = read.behind_what_is_at(tex, place);
            ByteRange::new(at, at)
        }
        _ => ByteRange::new(place.at, place.at),
    };
    build(tex, read, place.within, range, template)
}

/// The same place once its box has braces.
fn moved(place: Place) -> Place {
    Place {
        at: place.at + 1,
        ..place
    }
}

/// The bytes of the parts from the first to the last of `run` with all that belongs to them. A switch at the start stays
/// where it is if something is behind them, and so do scripts of nothing. `None` if there is another such switch, since
/// what is behind the selection would lose it, and if nothing is left.
fn whole(tex: &str, read: &Tex, place: Place, run: (PartId, PartId)) -> Option<ByteRange> {
    let within = place.within;
    let part = |id: PartId| &read.parts[id.index()];
    let end_of = |id| Place {
        at: part(id).range.end,
        within,
    };
    let (mut first, last) = run;
    let Place { at: end, .. } = read.behind_what_is_at(tex, end_of(last));
    let is_all = read.is_last(Place { at: end, within });
    loop {
        let at = part(first).range.start;
        let stays = match part(first).kind {
            PartKind::Switch => !is_all,
            PartKind::Scripts => match read.beside(Place { at, within }, false) {
                Some(base) => {
                    first = base;
                    false
                }
                None => true,
            },
            _ => false,
        };
        if !stays {
            break;
        }
        first = read.beside(end_of(first), true).filter(|_| first != last)?;
    }
    let first = read.with_strokes_before(tex, first);
    let range = ByteRange::new(part(first).range.start, end);
    let parts = read.boxes[within.index()].parts.iter().map(|&id| part(id));
    let mut inside =
        parts.filter(|part| range.start <= part.range.start && part.range.end <= range.end);
    (is_all || !inside.any(|part| reaches_on(tex, part))).then_some(range)
}

/// Puts `template` in the place of `range`, with the content of that in its first box. If all of it cannot be read as it
/// has to be, braces are tried around the content, and then around the template.
fn build(
    tex: &str,
    read: &Tex,
    within: BoxId,
    range: ByteRange,
    template: &str,
) -> Option<TexEdited> {
    let end = Place {
        at: range.end,
        within,
    };
    let has_box = template.contains(BOX);
    if has_box
        && let Some(last) = read.beside(end, false)
        && has_scripts(tex, read, &read.parts[last.index()])
    {
        // They are behind the box, as in `\mod{a}^2`, so they cannot come along.
        return None;
    }
    let content = slice(tex, range);
    let filled = Filled::new(template, content);
    let tries = [
        Some(filled.clone()),
        (has_box && !content.is_empty()).then(|| Filled::with_braces_inside(template, content)),
        // A script would be of nothing then.
        (!filled.is_script()).then(|| filled.in_braces()),
    ];
    let mut tries = tries.into_iter().flatten();
    tries.find_map(|filled| filled.edit(tex, read, within, range))
}

/// A template with what is in its boxes.
#[derive(Clone)]
struct Filled {
    text: String,
    /// Where the content is.
    content: ByteRange,
    caret: u32,
}

impl Filled {
    fn new(template: &str, content: &str) -> Self {
        let mut pieces = template.split(BOX);
        let mut text = pieces.next().unwrap_or_default().to_owned();
        let Some(second) = pieces.next() else {
            let end = text.len() as u32;
            return Self {
                text,
                content: ByteRange::new(end, end),
                caret: end,
            };
        };
        if needs_blank(&text, content) {
            text.push(' ');
        }
        let start = text.len() as u32;
        text += content;
        let content = ByteRange::new(start, text.len() as u32);
        text += second;
        let mut caret = content.end;
        if let Some(third) = pieces.next() {
            if content.start < content.end {
                caret = text.len() as u32;
            }
            text += third;
        }
        text.extend(pieces);
        Self {
            text,
            content,
            caret,
        }
    }

    fn with_braces_inside(template: &str, content: &str) -> Self {
        let mut filled = Self::new(template, &format!("{{{content}}}"));
        filled.content.start += 1;
        filled.content.end -= 1;
        filled
    }

    fn in_braces(self) -> Self {
        let ByteRange { start, end } = self.content;
        Self {
            text: format!("{{{}}}", self.text),
            content: ByteRange::new(start + 1, end + 1),
            caret: self.caret + 1,
        }
    }

    fn is_script(&self) -> bool {
        self.text.starts_with(['^', '_'])
    }

    /// Puts it in the place of `range` in the box `within`. It has to be read there as it is by itself, and its content as
    /// it was.
    fn edit(&self, tex: &str, read: &Tex, within: BoxId, range: ByteRange) -> Option<TexEdited> {
        let alone = Tex::read(&self.text)?;
        let mut gone = read.number_after(range.start)..read.number_after(range.end);
        if !self.keeps_content(range.start, &read.stops[gone.clone()], &alone) {
            return None;
        }
        let at = range.start;
        let before = read.beside(Place { at, within }, false);
        if self.is_script()
            && before.is_some_and(|id| read.parts[id.index()].kind == PartKind::Scripts)
        {
            // It is one part with the scripts there, so their old end goes.
            gone.start -= 1;
        }
        let (text, start) = with_blanks(tex, range, &self.text);
        let start = range.start + start;
        let stops = alone.stops[1..].iter();
        let attempt = Attempt {
            made: Replacement { range, text },
            gone,
            stops: stops.map(|stop| stop.place.at + start).collect(),
            caret: start + self.caret,
        };
        attempt.edit(tex, read)
    }

    /// Whether the content is all of one box, and the caret has the same stops in it as in `was`, those that it had
    /// behind the byte `start`. In a text it has others, and in a grid that is one piece with it none. The blanks at the
    /// end of a cell are of the template.
    fn keeps_content(&self, start: u32, was: &[Stop], alone: &Tex) -> bool {
        let content = self.content;
        if content.start == content.end {
            return true;
        }
        let is_around = |part: &Part| {
            let ByteRange { start, end } = part.range;
            part.kind == PartKind::Whole && start < content.start && content.end < end
        };
        if alone.parts.iter().any(is_around) {
            // The engine could take a row or column of its own from the content for one of the grid, but not from braces.
            let own = slice(&self.text, content);
            let is_in_braces = self.text[..content.start as usize].ends_with('{');
            return is_in_braces || !own.contains('&') && !own.contains(r"\\");
        }
        let is_all = |within: &&TexBox| {
            let ByteRange { start, end } = within.range;
            let rest = self.text.get(content.end as usize..end as usize);
            start == content.start && rest.is_some_and(|rest| rest.chars().all(is_blank))
        };
        let Some(within) = alone.boxes.iter().find(is_all) else {
            return false;
        };
        let stops = alone.number_after(content.start)..alone.number_after(content.end);
        let now = alone.stops[stops].iter();
        within.is_text
            || now
                .map(|stop| stop.place.at - content.start)
                .eq(was.iter().map(|stop| stop.place.at - start))
    }
}
