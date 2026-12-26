//! Checks of what is built: a fraction, a script, and what a button puts in.

use nagira_core::ByteRange;
use nagira_markdown::tex::{
    Deletion, Part, PartId, PartKind, Place, Script, Tex, TexEdited, delete, fraction, insert,
    script,
};

use super::{Key, added, comments, is_not, is_stroke, made, own_signs, seen, signs_of, slice};

/// What a button puts in.
pub(super) const TEMPLATES: [&str; 11] = [
    r"\frac{¦}{¦}",
    r"\sqrt{¦}",
    r"\sqrt[¦]{¦}",
    r"\sum_{¦}^{¦}",
    r"\lim_{¦}",
    r"\left(¦\right)",
    r"\text{¦}",
    r"\hat{¦}",
    "^{¦}",
    "_{¦}",
    r"\begin{cases}¦ & \\ & \end{cases}",
];

/// Each script with the part that it is of, and each `\not` with what it strikes. Those of nothing are not among them.
fn bonds(tex: &str, read: &Tex) -> Vec<(String, String)> {
    let part = |id: &PartId| &read.parts()[id.index()];
    let is_seen = |part: &&Part| !own_signs(tex, read, part).is_empty() || !part.boxes.is_empty();
    let mut bonds = Vec::new();
    for within in read.boxes().iter().filter(|within| !within.is_text) {
        let parts: Vec<_> = within.parts.iter().map(part).filter(is_seen).collect();
        for pair in parts.windows(2) {
            let (mut before, next) = (Some(pair[0]), pair[1]);
            let can_be_struck = matches!(
                next.kind,
                PartKind::Sign | PartKind::Built | PartKind::Whole
            );
            if is_not(tex, pair[0]) && can_be_struck {
                bonds.push((r"\not".to_owned(), own_signs(tex, read, next)));
            }
            if next.kind != PartKind::Scripts {
                continue;
            }
            // The engine takes the braces of a `\mod` off.
            while let Some(inner) = before.filter(|part| own_signs(tex, read, part) == r"\mod") {
                let parts = &read.boxes()[inner.boxes[0].index()].parts;
                before = parts.iter().rev().map(part).find(is_seen);
            }
            let base = before.map(|before| own_signs(tex, read, before));
            for sign in own_signs(tex, read, next).chars() {
                bonds.extend(base.clone().map(|base| (sign.to_string(), base)));
            }
        }
    }
    bonds
}

/// What is left of `more` without `less`. `None` if something of that is not in it.
fn without<T: PartialEq>(mut more: Vec<T>, less: &[T]) -> Option<Vec<T>> {
    for gone in less {
        let index = more.iter().position(|one| one == gone)?;
        more.remove(index);
    }
    Some(more)
}

/// Checks that only the signs of `template` are new, and that all scripts are where they were.
fn check_built(
    tex: &str,
    read: &Tex,
    edited: Option<TexEdited>,
    template: &str,
) -> Result<(), String> {
    let Some(edited) = edited else {
        return Ok(());
    };
    if edited.made.text.is_empty() {
        // The caret goes into the script that is there.
        let is_place = read.places().any(|place| place == edited.place);
        let is_edit = edited.made.range.start < edited.made.range.end;
        return if is_place && !is_edit {
            Ok(())
        } else {
            Err("no place".to_owned())
        };
    }
    let (after, now) = made(tex, &edited)?;
    let fail = |what: &str| Err(format!("{after:?}: {what}"));
    if comments(tex) != comments(&after) {
        return fail("a comment changed");
    }
    let signs = |tex: &str, read: &Tex| -> Vec<_> {
        seen(tex, read).into_iter().map(|seen| seen.signs).collect()
    };
    let (old, new) = (signs(tex, read), signs(&after, &now));
    let mut rest = new.iter();
    if !old.iter().all(|sign| rest.any(|new| new == sign)) {
        return fail("the signs are not in their order");
    }
    let empty = template.replace('¦', "");
    let own = signs(&empty, &Tex::read(&empty).ok_or("no template")?);
    if without(new, &old).and_then(|added| without(added, &own)) != Some(Vec::new()) {
        return fail("not only the template is new");
    }
    if without(bonds(&after, &now), &bonds(tex, read)).is_none() {
        return fail("a script is of something else");
    }
    let boxes = |read: &Tex| {
        read.places()
            .filter(|place| place.within == edited.place.within)
            .count()
    };
    if template.matches('¦').count() == 2 && boxes(&now) != 1 {
        return fail("the caret is not in an empty box");
    }
    Ok(())
}

pub(super) fn check_put(
    tex: &str,
    read: &Tex,
    place: Place,
    template: usize,
    selected: Option<(usize, usize)>,
) -> Result<(), String> {
    let template = TEMPLATES[template];
    let parts = &read.boxes()[place.within.index()].parts;
    let range = |(first, last): (usize, usize)| {
        let ends = [first % parts.len(), last % parts.len()];
        let [first, last] = [ends[0].min(ends[1]), ends[0].max(ends[1])].map(|index| parts[index]);
        let start = read.parts()[first.index()].range.start;
        ByteRange::new(start, read.parts()[last.index()].range.end)
    };
    let selected = selected.filter(|_| !parts.is_empty()).map(range);
    let edited = insert(tex, read, place, selected, template);
    if let (Some(range), Some(edited)) = (selected, &edited)
        && (template.starts_with(r"\begin") || template.starts_with(r"\text"))
    {
        // What is in a matrix cannot be seen as parts, and in a text blanks can be seen, and a `'` is no script.
        let (after, _) = made(tex, edited)?;
        // Scripts of nothing and a switch at the start stay where they are.
        let selected = parts.iter().map(|id| &read.parts()[id.index()]);
        let mut selected = selected.filter(|part| part.range.start >= range.start);
        let moves = |part: &&Part| {
            let is_empty = own_signs(tex, read, part).is_empty() && part.boxes.is_empty();
            !is_empty && !matches!(part.kind, PartKind::Scripts | PartKind::Switch)
        };
        let start = selected
            .find(moves)
            .map_or(range.end, |part| part.range.start);
        let signs = signs_of(slice(tex, start.min(range.end), range.end));
        let is_there = signs_of(&after).contains(&signs);
        return if is_there {
            Ok(())
        } else {
            Err(format!("{after:?}: what was selected is not in it"))
        };
    }
    check_built(tex, read, edited, template)
}

/// A `/`, a `^` or a `_`, and then Backspace.
pub(super) fn check_part_built(
    tex: &str,
    read: &Tex,
    place: Place,
    key: Key,
) -> Result<(), String> {
    let (edited, template) = match key {
        Key::Script(kind) => {
            let template = if kind == Script::Power {
                "^{¦}"
            } else {
                "_{¦}"
            };
            (script(tex, read, place, kind), template)
        }
        _ => (fraction(tex, read, place), r"\frac{¦}{¦}"),
    };
    if read.boxes()[place.within.index()].is_text {
        return Ok(());
    }
    check_built(tex, read, edited.clone(), template)?;
    let Some(edited) = edited.filter(|edited| !edited.made.text.is_empty()) else {
        return Ok(());
    };
    let (after, now) = made(tex, &edited)?;
    let Deletion::Edited(edited) = delete(&after, &now, edited.place, false) else {
        // Without the part, the braces around its content would not be the ones of an index or a color.
        let can_stay = [r"\sqrt[", r"\color{red}"]
            .iter()
            .any(|name| tex.contains(name));
        return if can_stay {
            Ok(())
        } else {
            Err(format!("{after:?}: it does not go again"))
        };
    };
    let (back, now) = made(&after, &edited)?;
    // A `\not` goes with what it strikes.
    let gone = added(&seen(tex, read), &seen(&back, &now)).map(|gone| gone.iter().all(is_stroke));
    if gone != Some(true) {
        return Err(format!("{after:?}: {back:?} is left"));
    }
    Ok(())
}
