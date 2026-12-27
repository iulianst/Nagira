//! What is at a place of the TeX.

use nagira_core::ByteRange;

use crate::tex::read::is_command;
use crate::tex::scan::Scanner;
use crate::tex::{BoxId, BoxName, Part, PartId, PartKind, Place, Tex};

/// The bytes of `range`.
pub(super) fn slice(tex: &str, range: ByteRange) -> &str {
    &tex[range.start as usize..range.end as usize]
}

impl Tex {
    /// The number of the first stop behind the byte `at`.
    pub(super) fn number_after(&self, at: u32) -> usize {
        self.stops.partition_point(|stop| stop.place.at <= at)
    }

    /// The numbers of the first and the last stop of a box.
    pub(super) fn ends_of(&self, id: BoxId) -> Option<(usize, usize)> {
        let ByteRange { start, end } = self.boxes[id.index()].range;
        let first = self.position(Place {
            at: start,
            within: id,
        })?;
        let is_last = |number: &usize| {
            let stop = &self.stops[*number];
            stop.is_last && stop.place.within == id
        };
        // Blanks at the end of the box are behind its last stop.
        let last = (first..self.number_after(end)).rfind(is_last)?;
        Some((first, last))
    }

    /// Whether a box has nothing in it but blanks and comments that cannot be seen.
    pub(super) fn is_empty_box(&self, id: BoxId) -> bool {
        self.ends_of(id).is_some_and(|(first, last)| first == last)
    }

    /// Whether this is a part that cannot be seen: blanks and comments.
    #[must_use]
    pub fn is_hidden(&self, part: &Part) -> bool {
        let end = Place {
            at: part.range.end,
            within: part.within,
        };
        part.kind == PartKind::Space && self.position(end).is_none()
    }

    /// The part before `place` in its box, or the one behind it if `forward`, without a look at what cannot be seen.
    pub(super) fn beside(&self, place: Place, forward: bool) -> Option<PartId> {
        let parts = &self.boxes[place.within.index()].parts;
        let part = |id: &PartId| &self.parts[id.index()];
        let split = parts.partition_point(|id| part(id).range.end <= place.at);
        let is_seen = |id: &&PartId| !self.is_hidden(part(id));
        if forward {
            parts[split..].iter().find(is_seen).copied()
        } else {
            parts[..split].iter().rfind(is_seen).copied()
        }
    }

    /// The blanks and comments right behind `place`, if they cannot be seen.
    pub(super) fn blank_after(&self, place: Place) -> Option<&Part> {
        let parts = &self.boxes[place.within.index()].parts;
        let next = parts.partition_point(|id| self.parts[id.index()].range.start < place.at);
        let part = &self.parts[parts.get(next)?.index()];
        self.is_hidden(part).then_some(part)
    }

    /// The place in `part` if it is only braces with nothing in them.
    pub(super) fn in_empty_braces(&self, tex: &str, part: PartId) -> Option<Place> {
        let part = &self.parts[part.index()];
        let within = *part.boxes.first()?;
        let is_empty = slice(tex, part.range).starts_with('{') && self.is_empty_box(within);
        let at = self.boxes[within.index()].range.start;
        is_empty.then_some(Place { at, within })
    }

    /// Whether nothing is in this box, or only braces with nothing in them. A last row needs such ones to be there.
    pub(super) fn is_blank_box(&self, tex: &str, id: BoxId) -> bool {
        self.boxes[id.index()].parts.iter().all(|id| {
            let part = &self.parts[id.index()];
            let are_braces = || slice(tex, part.range).starts_with('{');
            let is_blank = |&id: &BoxId| self.is_blank_box(tex, id);
            self.is_hidden(part)
                || !part.boxes.is_empty() && are_braces() && part.boxes.iter().all(is_blank)
        })
    }

    /// The grid and the cell with `place`, if nothing is in that cell but the braces that `place` can be in.
    pub(super) fn blank_cell_at(&self, tex: &str, place: Place) -> Option<(PartId, BoxId)> {
        let mut id = place.within;
        while self.is_blank_box(tex, id) {
            let owner = self
                .parts
                .iter()
                .position(|part| part.boxes.contains(&id))?;
            if matches!(self.boxes[id.index()].name, BoxName::Cell { .. }) {
                return Some((PartId(owner as u32), id));
            }
            let part = &self.parts[owner];
            if !slice(tex, part.range).starts_with('{') {
                return None;
            }
            id = part.within;
        }
        None
    }

    /// Whether these scripts end with a `'`, or begin with one if `forward`.
    pub(super) fn has_prime(&self, tex: &str, scripts: PartId, forward: bool) -> bool {
        let scripts = slice(tex, self.parts[scripts.index()].range);
        if forward {
            scripts.starts_with('\'')
        } else {
            scripts.ends_with('\'')
        }
    }

    fn is_stroke(&self, tex: &str, part: PartId) -> bool {
        slice(tex, self.parts[part.index()].range) == r"\not"
    }

    fn can_be_struck(&self, part: PartId) -> bool {
        let kind = self.parts[part.index()].kind;
        matches!(kind, PartKind::Sign | PartKind::Built | PartKind::Whole)
    }

    /// The first of the parts `\not` right before `part`, which strike it. It is `part` if there is none.
    pub(super) fn with_strokes_before(&self, tex: &str, part: PartId) -> PartId {
        let mut first = part;
        if !self.can_be_struck(part) {
            return first;
        }
        let within = self.parts[part.index()].within;
        loop {
            let at = self.parts[first.index()].range.start;
            match self.beside(Place { at, within }, false) {
                Some(before) if self.is_stroke(tex, before) => first = before,
                _ => return first,
            }
        }
    }

    /// The first and the last of the parts that are one sign with `part`: a `\not` strikes the sign behind it. Without
    /// that sign it would strike the next one, so it goes too. Deleted `forward`, it takes its sign along.
    pub(super) fn with_strokes(&self, tex: &str, part: PartId, forward: bool) -> (PartId, PartId) {
        let within = self.parts[part.index()].within;
        let mut last = part;
        let first = if self.is_stroke(tex, part) {
            part
        } else {
            self.with_strokes_before(tex, part)
        };
        while forward && self.is_stroke(tex, last) {
            let at = self.parts[last.index()].range.end;
            let next = self.beside(Place { at, within }, true);
            let is_sign = |id: &PartId| self.parts[id.index()].kind == PartKind::Sign;
            let Some(next) = next.filter(is_sign) else {
                break;
            };
            last = next;
        }
        (first, last)
    }

    /// The place behind all that belongs to what is before `place`: the scripts of it, and what a `\not` there strikes.
    /// It is `place` if nothing is before it.
    pub(super) fn behind_what_is_at(&self, tex: &str, place: Place) -> Place {
        let end_of = |id: PartId| Place {
            at: self.parts[id.index()].range.end,
            within: place.within,
        };
        let is_scripts = |id: &PartId| self.parts[id.index()].kind == PartKind::Scripts;
        let Some(mut last) = self.beside(place, false) else {
            let next = self.beside(place, true).filter(is_scripts);
            let next = next.filter(|_| self.has_sign_before(tex, place.within));
            return next.map_or(place, end_of);
        };
        while self.is_stroke(tex, last) {
            let next = self.beside(end_of(last), true);
            let Some(struck) = next.filter(|&id| self.can_be_struck(id)) else {
                break;
            };
            last = struck;
        }
        let scripts = self.beside(end_of(last), true).filter(is_scripts);
        end_of(scripts.unwrap_or(last))
    }

    /// Whether nothing is behind `place` that a switch before it would be for. One in a `\left…\right` goes on behind a
    /// `\middle`.
    pub(super) fn is_last(&self, place: Place) -> bool {
        let has_more = |owner: &Part| owner.boxes.last() != Some(&place.within);
        let is_bracket = self.boxes[place.within.index()].name == BoxName::Brackets;
        self.beside(place, true).is_none()
            && !(is_bracket && self.owner(place.within).is_some_and(has_more))
    }

    /// The part that has this box.
    fn owner(&self, id: BoxId) -> Option<&Part> {
        self.parts.iter().find(|part| part.boxes.contains(&id))
    }

    /// Whether the engine has a sign right before what is in this box, which takes the scripts at its start: the bracket
    /// of a `\middle`, or what a `\pmod` draws.
    fn has_sign_before(&self, tex: &str, id: BoxId) -> bool {
        self.owner(id).is_some_and(|owner| {
            let is_mod = [r"\mod", r"\pmod", r"\pod"].map(|name| is_command(tex, owner, name));
            let is_bracket = self.boxes[id.index()].name == BoxName::Brackets;
            is_mod.contains(&true) || is_bracket && owner.boxes.first() != Some(&id)
        })
    }

    /// The first and the last part of this box that can be seen in `range`.
    pub(super) fn seen_in(&self, within: BoxId, range: ByteRange) -> Option<(PartId, PartId)> {
        let parts = self.boxes[within.index()].parts.iter().copied();
        let mut seen = parts.filter(|&id| {
            let part = &self.parts[id.index()];
            let ByteRange { start, end } = part.range;
            start < range.end && range.start < end && !self.is_hidden(part)
        });
        let first = seen.next()?;
        Some((first, seen.next_back().unwrap_or(first)))
    }
}

/// The comments in `tex`, one after the other.
pub(super) fn comments(tex: &str) -> String {
    let mut scan = Scanner::new(tex);
    let mut comments = String::new();
    while let Some(sign) = scan.next() {
        let start = scan.at;
        if sign == '%' {
            scan.skip_comment();
            comments += &tex[start..scan.at];
        } else if scan.take_command().is_none() {
            scan.at += sign.len_utf8();
        }
    }
    comments
}
