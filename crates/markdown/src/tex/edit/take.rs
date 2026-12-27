//! Takes parts out of the TeX: one sign, a selected part, a `'`, and the part of an empty box.

use nagira_core::{ByteRange, Replacement};

use super::TexEdited;
use super::attempt::{Attempt, in_braces, needs_blank, with_blanks};
use super::find::{comments, slice};
use crate::tex::read::{holds_scripts, is_command, reaches_on};
use crate::tex::scan::Scanner;
use crate::tex::{BoxId, BoxName, Part, PartId, PartKind, Place, Tex, TexBox};

/// Takes the parts from the first to the last of `run` away. They are in one box. If what is beside them would then be
/// read in another way, braces come in their place.
pub(super) fn take_sign(
    tex: &str,
    read: &Tex,
    run: (PartId, PartId),
    comments_stay: bool,
) -> Option<TexEdited> {
    let (first, last) = (&read.parts[run.0.index()], &read.parts[run.1.index()]);
    if read.boxes[first.within.index()].is_bare {
        return in_braces(tex, read, first.within, |tex, read| {
            take_sign(tex, read, run, comments_stay)
        });
    }
    let mut range = ByteRange::new(first.range.start, last.range.end);
    let mut left = if comments_stay {
        comments(slice(tex, range))
    } else {
        String::new()
    };
    let end = Place {
        at: range.end,
        within: last.within,
    };
    if read.boxes[last.within.index()].is_text
        && let Some(blank) = read.blank_after(end)
    {
        // The blanks that end a name would show without it.
        range.end = blank.range.end;
        left += &comments(slice(tex, blank.range));
    }
    if slice(tex, range).ends_with('\r') && tex[range.end as usize..].starts_with('\n') {
        // The first half of the line break is of a `\ `. Both go, since a line break is not cut.
        range.end += 1;
    }
    let start = range.start;
    let gone = read.number_after(start)..read.number_after(range.end);
    let (text, _) = with_blanks(tex, range, &left);
    let without = Attempt {
        made: Replacement { range, text },
        gone: gone.clone(),
        stops: Vec::new(),
        caret: start,
    };
    without.edit(tex, read).or_else(|| {
        let with_box = Attempt {
            made: Replacement {
                range,
                text: format!("{{}}{left}"),
            },
            gone,
            stops: vec![start + 1, start + 2],
            caret: start + 1,
        };
        with_box.edit(tex, read)
    })
}

/// Takes the last `'` of these scripts away, or the first one if `forward`.
pub(super) fn take_prime(
    tex: &str,
    read: &Tex,
    scripts: PartId,
    forward: bool,
) -> Option<TexEdited> {
    let ByteRange { start, end } = read.parts[scripts.index()].range;
    let start = if forward { start } else { end - 1 };
    take_script(tex, read, scripts, ByteRange::new(start, start + 1))
}

/// The scripts with a `'` right before the power or index that begins at `place`, and where that `'` ends. `None` if
/// there is none, and for an empty power or index: a key there is for that.
pub(super) fn prime_before(tex: &str, read: &Tex, place: Place) -> Option<(PartId, u32)> {
    let is_start = place.at == read.boxes[place.within.index()].range.start;
    if !is_start || read.is_empty_box(place.within) {
        return None;
    }
    let is_of_box =
        |part: &Part| part.kind == PartKind::Scripts && part.boxes.contains(&place.within);
    let id = read.parts.iter().position(is_of_box)?;
    let part = &read.parts[id];
    let (end, _) = script_before(tex, read, part, place.at);
    let before = slice(tex, ByteRange::new(part.range.start, end));
    before.ends_with('\'').then_some((PartId(id as u32), end))
}

/// Takes the `'` right before the power or index that begins at `place` away. `None` if there is none. The caret stays
/// there if another script is before the `'`, and is behind the base if not.
pub(super) fn take_prime_before(tex: &str, read: &Tex, place: Place) -> Option<TexEdited> {
    let (scripts, end) = prime_before(tex, read, place)?;
    let mut edited = take_script(tex, read, scripts, ByteRange::new(end - 1, end))?;
    if end - 1 > read.parts[scripts.index()].range.start {
        let at = place.at - 1;
        edited.place = Place { at, ..place };
    }
    Some(edited)
}

/// Takes `range` out of the scripts `id`: a `'`, or a power or an index with its sign.
fn take_script(tex: &str, read: &Tex, id: PartId, range: ByteRange) -> Option<TexEdited> {
    let scripts = &read.parts[id.index()];
    let ByteRange { start, end } = range;
    let (end_before, _) = script_before(tex, read, scripts, start);
    let is_last = end == scripts.range.end;
    if is_last && end_before == scripts.range.start {
        return take_sign(tex, read, (id, id), true);
    }
    let (text, _) = with_blanks(tex, range, &comments(slice(tex, range)));
    let after = if is_last { end } else { end - 1 };
    let attempt = Attempt {
        made: Replacement { range, text },
        gone: read.number_after(start)..read.number_after(after),
        // The scripts that stay end where the ones before did.
        stops: if is_last {
            vec![end_before]
        } else {
            Vec::new()
        },
        caret: start,
    };
    attempt.edit(tex, read)
}

/// Where the `^` of these scripts is.
pub(super) fn power_sign(tex: &str, read: &Tex, scripts: PartId) -> Option<u32> {
    let scripts = &read.parts[scripts.index()];
    let mut boxes = scripts.boxes.iter().map(|id| &read.boxes[id.index()]);
    let power = boxes.find(|within| within.name == BoxName::Power)?;
    Some(script_before(tex, read, scripts, power.range.start).1)
}

/// Where the last script before the byte `at` ends, and where the first sign behind it is.
pub(super) fn script_before(tex: &str, read: &Tex, scripts: &Part, at: u32) -> (u32, u32) {
    let boxes = scripts.boxes.iter().map(|id| &read.boxes[id.index()]);
    let ends = boxes.map(end_with_brace).take_while(|&end| end <= at);
    let mut end = ends.last().unwrap_or(scripts.range.start);
    let mut scan = Scanner::new(tex);
    scan.at = end as usize;
    loop {
        scan.skip_blanks();
        if scan.at >= at as usize || !scan.take('\'') {
            return (end, scan.at as u32);
        }
        end = scan.at as u32;
    }
}

fn end_with_brace(within: &TexBox) -> u32 {
    within.range.end + u32::from(!within.is_bare)
}

/// Takes the part `owner` of the empty box `id` away, and leaves what is in its other boxes. Of scripts only the one
/// with this box goes, and a grid goes only if all of its cells are empty.
pub(super) fn take_away(tex: &str, read: &Tex, owner: PartId, id: BoxId) -> Option<TexEdited> {
    let part = &read.parts[owner.index()];
    if part.kind == PartKind::Scripts {
        let within = &read.boxes[id.index()];
        let (_, start) = script_before(tex, read, part, within.range.start);
        let range = ByteRange::new(start, end_with_brace(within));
        return take_script(tex, read, owner, range);
    }
    let is_cell = |id: BoxId| matches!(read.boxes[id.index()].name, BoxName::Cell { .. });
    let is_empty = |&id: &BoxId| read.is_empty_box(id) || is_cell(id) && read.is_blank_box(tex, id);
    if part.boxes.iter().all(is_empty) {
        return take_sign(tex, read, read.with_strokes(tex, owner, false), true);
    }
    if is_cell(id) {
        // The other cells are of no use without their rows and columns.
        return None;
    }
    if read.boxes[part.within.index()].is_bare {
        return in_braces(tex, read, part.within, |tex, read| {
            take_away(tex, read, owner, id)
        });
    }
    let without = if needs_braces(tex, read, part) {
        None
    } else {
        unwrap(tex, read, part, id, false)
    };
    without.or_else(|| unwrap(tex, read, part, id, true))
}

/// Whether what is in the boxes of `part` could mean something else without them: a switch would reach on, scripts at
/// the start would be of the sign before them, and scripts behind the part are surely of all that comes out only if it
/// is one plain sign.
fn needs_braces(tex: &str, read: &Tex, part: &Part) -> bool {
    let boxes = part.boxes.iter().map(|id| &read.boxes[id.index()]);
    let ids = boxes.flat_map(|within| &within.parts);
    let parts = || ids.clone().map(|id| &read.parts[id.index()]);
    let mut seen = parts().filter(|part| !read.is_hidden(part));
    let first = seen.next();
    let is_plain = first.is_some_and(|part| holds_scripts(tex, part)) && seen.next().is_none();
    first.is_some_and(|part| part.kind == PartKind::Scripts)
        || has_scripts(tex, read, part) && !is_plain
        || parts().any(|part| reaches_on(tex, part))
}

/// Whether a power, an index or a `'` is of `part`. Those behind a `\mod` are of the last part in its box.
pub(super) fn has_scripts(tex: &str, read: &Tex, part: &Part) -> bool {
    let end_of = |part: &Part| Place {
        at: part.range.end,
        within: part.within,
    };
    if read.beside(end_of(part), true).is_some() {
        return has_scripts_next(read, end_of(part));
    }
    let has_part = |owner: &&Part| owner.boxes.contains(&part.within);
    let owner = read.parts.iter().find(has_part);
    owner.is_some_and(|owner| {
        is_command(tex, owner, r"\mod") && has_scripts_next(read, end_of(owner))
    })
}

/// Whether a power, an index or a `'` is right behind `place`.
fn has_scripts_next(read: &Tex, place: Place) -> bool {
    let next = read.beside(place, true);
    next.is_some_and(|id| read.parts[id.index()].kind == PartKind::Scripts)
}

/// Puts what is in the boxes of `part` in its place, with or without braces around all of it. The caret is then where
/// the box `emptied` was.
fn unwrap(
    tex: &str,
    read: &Tex,
    part: &Part,
    emptied: BoxId,
    has_braces: bool,
) -> Option<TexEdited> {
    let ByteRange { start, end } = part.range;
    let mut text = String::new();
    let mut stops = Vec::new();
    if has_braces {
        text.push('{');
        stops.push(start + 1);
    }
    let mut caret = start + text.len() as u32;
    let mut content_end = caret;
    let mut from = start;
    for &id in &part.boxes {
        if id == emptied {
            caret = content_end;
        }
        let (first, last) = read.ends_of(id)?;
        if first == last {
            continue;
        }
        let range = read.boxes[id.index()].range;
        let content = slice(tex, range);
        text += &comments(slice(tex, ByteRange::new(from, range.start)));
        let first_place = Place {
            at: range.start,
            within: id,
        };
        if from > start && has_scripts_next(read, first_place) {
            // They would be of the last sign of the box before.
            let at = start + text.len() as u32;
            text += "{}";
            stops.extend([at + 1, at + 2]);
        }
        let before = if text.is_empty() {
            &tex[..start as usize]
        } else {
            &text
        };
        if needs_blank(before, content) {
            text.push(' ');
        }
        let at = start + text.len() as u32;
        let inner = &read.stops[first + 1..=last];
        stops.extend(inner.iter().map(|stop| stop.place.at - range.start + at));
        content_end = stops.last().copied()?;
        text += content;
        from = range.end;
    }
    text += &comments(slice(tex, ByteRange::new(from, end)));
    if has_braces {
        text.push('}');
        stops.push(start + text.len() as u32);
    } else if needs_blank(&text, &tex[end as usize..]) {
        text.push(' ');
    }
    let attempt = Attempt {
        made: Replacement {
            range: part.range,
            text,
        },
        gone: read.number_after(start)..read.number_after(end),
        stops,
        caret,
    };
    attempt.edit(tex, read)
}
