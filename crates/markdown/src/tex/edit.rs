//! Edits of TeX in its parts: from a place and a key to one replacement, and the place after it.
//!
//! The TeX that comes out is read again. An edit is made only if each place of the caret beside it is still there, in
//! the same box: then all parts beside it are what they were. If they are not, braces are tried that make it so.

mod attempt;
mod build;
mod find;
mod grid;
mod take;
#[cfg(test)]
mod tests;

use nagira_core::{ByteRange, Replacement};

pub use self::build::{Script, fraction, insert, script};
pub use self::grid::{GridEdit, change_grid};

use self::attempt::{Attempt, in_braces, needs_blank, with_blanks};
use self::take::{power_sign, prime_before, take_away, take_prime, take_prime_before, take_sign};
use super::scan::{is_blank, is_mark};
use super::{BoxId, Part, PartId, PartKind, Place, Tex};

/// An edit of the TeX, and where the caret is then, in the TeX as it is read again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TexEdited {
    /// The edit.
    pub made: Replacement,
    /// The caret after it.
    pub place: Place,
}

/// What Backspace or Delete does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Deletion {
    /// Something is deleted.
    Edited(TexEdited),
    /// A built part is selected first. [`delete_part`] deletes it with the next press.
    Select(PartId),
    /// There is nothing to delete, or the TeX could not be read without it.
    Nothing,
}

/// Types `sign` at `place`. The signs that TeX uses itself are written so that they show.
///
/// `None` where the sign cannot be: a blank in a formula, a `\`, which begins a name, a mark for the letter before it,
/// and what the reader does not take. The caller refuses the letters that cannot be drawn.
#[must_use]
pub fn type_sign(tex: &str, read: &Tex, place: Place, sign: char) -> Option<TexEdited> {
    read.position(place)?;
    let within = &read.boxes[place.within.index()];
    let is_text = within.is_text;
    let is_space = is_text && sign == ' ';
    if sign == '\\' || is_mark(sign) || is_blank(sign) && !is_space {
        return None;
    }
    if sign == '\''
        && let Some((_, end)) = prime_before(tex, read, place)
    {
        return type_next_prime(tex, read, place, end);
    }
    if within.is_bare {
        return in_braces(tex, read, place.within, |tex, read| {
            let at = place.at + 1;
            type_sign(tex, read, Place { at, ..place }, sign)
        });
    }
    if sign == '\'' && !is_text {
        let typed = type_prime(tex, read, place);
        return typed.or_else(|| type_written(tex, read, place, "{'}", 3));
    }
    let written = written(sign, is_text);
    let typed = type_written(tex, read, place, &written, 1);
    typed.or_else(|| {
        if is_space {
            // Beside another blank, or after a name, a blank does not show.
            return type_written(tex, read, place, "~", 1);
        }
        type_written(tex, read, place, &format!("{{{written}}}"), 3)
    })
}

/// Puts a `\` at `place`, which begins the name of a command that is typed as TeX. Gives the edit, and the byte behind the
/// `\`.
///
/// What is behind it must not become the name, so a blank is between them. At the end of the TeX there is none, and the
/// `\` cannot be read until something follows. `None` in a text, where TeX takes no names of signs.
#[must_use]
pub fn begin_name(tex: &str, read: &Tex, place: Place) -> Option<(Replacement, u32)> {
    read.position(place)?;
    let within = &read.boxes[place.within.index()];
    if within.is_text {
        return None;
    }
    let at = place.at as usize;
    if place.within == BoxId::ALL && tex[at..].trim().is_empty() {
        let made = Replacement {
            range: ByteRange::new(place.at, place.at),
            text: "\\".to_owned(),
        };
        return Some((made, place.at + 1));
    }
    let blank = |tex: &str, read: &Tex, place| type_written(tex, read, place, r"\ ", 1);
    let TexEdited { made, place } = if within.is_bare {
        in_braces(tex, read, place.within, |tex, read| {
            let at = place.at + 1;
            blank(tex, read, Place { at, ..place })
        })
    } else {
        blank(tex, read, place)
    }?;
    Some((made, place.at - 1))
}

/// How `sign` is written so that it shows.
fn written(sign: char, is_text: bool) -> String {
    match sign {
        '%' | '#' | '&' | '$' | '{' | '}' => format!("\\{sign}"),
        '_' if is_text => r"\_".to_owned(),
        '~' if is_text => r"\textasciitilde".to_owned(),
        '^' if is_text => r"\textasciicircum".to_owned(),
        '~' => r"\sim".to_owned(),
        _ => sign.to_string(),
    }
}

/// Puts `written` at `place`. It is one sign, which makes one place, or one in braces, which makes 3.
fn type_written(
    tex: &str,
    read: &Tex,
    place: Place,
    written: &str,
    places: u32,
) -> Option<TexEdited> {
    let number = read.number_after(place.at);
    let mut at = place.at;
    if read.boxes[place.within.index()].is_text
        && let Some(blank) = read.blank_after(place)
    {
        // A blank that cannot be seen there would show behind the new sign.
        at = blank.range.end;
    } else if needs_blank(&tex[..at as usize], written) && tex[at as usize..].starts_with(' ') {
        // One blank is enough. With a second one, each sign that is typed and deleted again would leave one more.
        at += 1;
    }
    let (text, start) = with_blanks(tex, ByteRange::new(at, at), written);
    let end = at + start + written.len() as u32;
    let stops = if places == 1 {
        vec![end]
    } else {
        vec![end + 1 - written.len() as u32, end - 1, end]
    };
    let attempt = Attempt {
        made: Replacement {
            range: ByteRange::new(at, at),
            text,
        },
        gone: number..number,
        stops,
        caret: end,
    };
    attempt.edit(tex, read)
}

/// Puts a `'` at `place` in a formula. Beside scripts it becomes one of them, where TeX takes it: before the power, or
/// behind the last `'`.
fn type_prime(tex: &str, read: &Tex, place: Place) -> Option<TexEdited> {
    let scripts = |forward| {
        let part = read.beside(place, forward);
        part.filter(|part| read.parts[part.index()].kind == PartKind::Scripts)
    };
    let mut at = place.at;
    let ahead = scripts(true);
    if let Some(id) = ahead {
        if read.has_prime(tex, id, false) {
            let at = read.parts[id.index()].range.end;
            return type_prime(tex, read, Place { at, ..place });
        }
        if read.has_prime(tex, id, true) {
            // No blank can be between two.
            at = read.parts[id.index()].range.start;
        }
        at = power_sign(tex, read, id).unwrap_or(at);
    }
    let end = at + 1;
    let number = read.number_after(at);
    let (gone, stops) = if scripts(false).is_some() {
        (number - 1..number, vec![end])
    } else if ahead.is_some() {
        (number..number, Vec::new())
    } else {
        (number..number, vec![end])
    };
    let attempt = Attempt {
        made: Replacement {
            range: ByteRange::new(at, at),
            text: "'".to_owned(),
        },
        gone,
        stops,
        caret: end,
    };
    attempt.edit(tex, read)
}

/// Puts a `'` behind the one that ends at `end`, right before the power or index that begins at `place`. The caret
/// cannot be between both, so it stays at the start of that.
fn type_next_prime(tex: &str, read: &Tex, place: Place, end: u32) -> Option<TexEdited> {
    let number = read.number_after(end);
    let attempt = Attempt {
        made: Replacement {
            range: ByteRange::new(end, end),
            text: "'".to_owned(),
        },
        gone: number..number,
        stops: Vec::new(),
        caret: end + 1,
    };
    let mut edited = attempt.edit(tex, read)?;
    let at = place.at + 1;
    edited.place = Place { at, ..place };
    Some(edited)
}

/// Backspace, or Delete if `forward`. One sign goes, and its comments stay. A part with boxes is selected first. In an
/// empty box the part of the box goes, and what is in its other boxes stays.
///
/// At the start of a box that is not empty Backspace does nothing, and Delete at the end of one. Only a `'` right before
/// a power or an index goes from there, since the caret cannot be between both.
#[must_use]
pub fn delete(tex: &str, read: &Tex, place: Place, forward: bool) -> Deletion {
    if read.position(place).is_none() {
        return Deletion::Nothing;
    }
    if let Some((grid, cell)) = read.blank_cell_at(tex, place) {
        // Only the grid could go, and the other cells are of no use without it.
        return take_away(tex, read, grid, cell).map_or(Deletion::Nothing, Deletion::Edited);
    }
    let has_box = |part: &Part| part.boxes.contains(&place.within);
    let Some(owner) = read.parts.iter().position(has_box) else {
        return delete_beside(tex, read, place, forward);
    };
    let part = &read.parts[owner];
    let owner = PartId(owner as u32);
    if !read.is_empty_box(place.within) {
        let prime = (!forward).then(|| take_prime_before(tex, read, place));
        return match prime.flatten() {
            Some(edited) => Deletion::Edited(edited),
            None => delete_beside(tex, read, place, forward),
        };
    }
    if let Some(edited) = take_away(tex, read, owner, place.within) {
        return Deletion::Edited(edited);
    }
    if !part.boxes.iter().all(|&id| read.is_empty_box(id)) {
        // What is in the other boxes cannot stand without the part. The key is not for what is beside it.
        return Deletion::Nothing;
    }
    // Such braces keep apart what is beside them, so the key is for that.
    let at = if forward {
        part.range.end
    } else {
        part.range.start
    };
    let within = part.within;
    let place = Place { at, within };
    if read.boxes[within.index()].is_text
        && let Some(id) = read.beside(place, forward)
        && matches!(
            read.parts[id.index()].kind,
            PartKind::Sign | PartKind::Space
        )
    {
        // Without it the braces are of no use, so they go too, if they can.
        let run = if forward { (owner, id) } else { (id, owner) };
        return take_sign(tex, read, run, true).map_or(Deletion::Nothing, Deletion::Edited);
    }
    delete_beside(tex, read, place, forward)
}

fn delete_beside(tex: &str, read: &Tex, place: Place, forward: bool) -> Deletion {
    let Some(id) = read.beside(place, forward) else {
        return Deletion::Nothing;
    };
    if let Some(inside) = read.in_empty_braces(tex, id) {
        // There is nothing in them that could be selected.
        return delete(tex, read, inside, forward);
    }
    let edited = match read.parts[id.index()].kind {
        PartKind::Built | PartKind::Whole => return Deletion::Select(id),
        PartKind::Scripts if !read.has_prime(tex, id, forward) => return Deletion::Select(id),
        PartKind::Scripts => take_prime(tex, read, id, forward),
        PartKind::Sign | PartKind::Space | PartKind::Switch => {
            let run = read.with_strokes(tex, id, forward);
            take_sign(tex, read, run, true)
        }
    };
    edited.map_or(Deletion::Nothing, Deletion::Edited)
}

/// Deletes a part with all that is in it, once it is selected. `None` if the TeX could not be read without it.
#[must_use]
pub fn delete_part(tex: &str, read: &Tex, part: PartId) -> Option<TexEdited> {
    read.parts.get(part.index())?;
    take_sign(tex, read, read.with_strokes(tex, part, false), false)
}
