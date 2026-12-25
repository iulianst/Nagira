//! What is at a place of the TeX.

use nagira_core::ByteRange;

use crate::tex::scan::Scanner;
use crate::tex::{BoxId, Part, PartId, PartKind, Place, Tex};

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
    pub(super) fn is_hidden(&self, part: &Part) -> bool {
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

    /// Whether these scripts end with a `'`, or begin with one if `forward`.
    pub(super) fn has_prime(&self, tex: &str, scripts: PartId, forward: bool) -> bool {
        let scripts = slice(tex, self.parts[scripts.index()].range);
        if forward {
            scripts.starts_with('\'')
        } else {
            scripts.ends_with('\'')
        }
    }

    /// The first and the last of the parts that are one sign with `part`: a `\not` strikes the sign behind it. Without
    /// that sign it would strike the next one, so it goes too. Deleted `forward`, it takes its sign along.
    pub(super) fn with_strokes(&self, tex: &str, part: PartId, forward: bool) -> (PartId, PartId) {
        let is_stroke = |id: PartId| {
            let range = self.parts[id.index()].range;
            slice(tex, range) == r"\not"
        };
        let Part { kind, within, .. } = self.parts[part.index()];
        let (mut first, mut last) = (part, part);
        let is_struck = matches!(kind, PartKind::Sign | PartKind::Built | PartKind::Whole);
        if is_struck && !is_stroke(part) {
            let before = |id: PartId| {
                let at = self.parts[id.index()].range.start;
                let before = self.beside(Place { at, within }, false);
                before.filter(|&id| is_stroke(id))
            };
            while let Some(stroke) = before(first) {
                first = stroke;
            }
        }
        while forward && is_stroke(last) {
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
