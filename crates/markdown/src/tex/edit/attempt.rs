//! Tries an edit, and looks whether all beside it stays.

use std::ops::Range;

use nagira_core::{ByteRange, Replacement};

use super::TexEdited;
use super::find::slice;
use crate::tex::scan::Scanner;
use crate::tex::{BoxId, BoxName, Place, Stop, Tex, TexBox};

/// An edit that is not made yet, and what has to come out of it.
pub(super) struct Attempt {
    pub made: Replacement,
    /// The numbers of the old stops that go or change. All others have to be there after the edit, but the first one of a
    /// cell can move behind blanks.
    pub gone: Range<usize>,
    /// The bytes of the new stops in their place.
    pub stops: Vec<u32>,
    /// The byte of the caret after the edit.
    pub caret: u32,
}

impl Attempt {
    /// `None` if nothing changes, or if something beside the edit does.
    pub(super) fn edit(self, tex: &str, read: &Tex) -> Option<TexEdited> {
        let (after, now) = self.made(tex, read)?;
        let place = settle(&after, &now, self.caret)?;
        Some(TexEdited {
            made: self.made,
            place,
        })
    }

    /// The TeX after the edit.
    fn made(&self, tex: &str, read: &Tex) -> Option<(String, Tex)> {
        let after = self.made.apply(tex).filter(|after| after != tex)?;
        let now = Tex::read(&after)?;
        self.keeps_what_is_beside(read, &now)
            .then_some((after, now))
    }

    /// The parts beside the edit have the bytes they had. So they are the same parts if the same places are around and
    /// in them, in boxes of the same kinds.
    pub(super) fn keeps_what_is_beside(&self, was: &Tex, now: &Tex) -> bool {
        let (before, behind) = was.stops.split_at(self.gone.start);
        let behind = &behind[self.gone.len()..];
        if now.stops.len() != before.len() + self.stops.len() + behind.len() {
            return false;
        }
        let (now_before, rest) = now.stops.split_at(before.len());
        let (new, now_behind) = rest.split_at(self.stops.len());
        let starts_cell = |stop: &Stop| {
            let name = was.boxes[stop.place.within.index()].name;
            stop.is_first && matches!(name, BoxName::Cell { .. })
        };
        // The blanks at the start of a cell are before it. So it starts behind those that come first then.
        let is_moved = |was: &Stop, now: &Stop| {
            was.place.at == self.made.range.start
                && was.place.within == now.place.within
                && now.is_first
                && starts_cell(was)
        };
        // A box behind the edit gets another number if boxes come or go in the edit.
        let first_boxes = before.iter().filter(|stop| stop.is_first).count();
        let last_boxes = behind.iter().filter(|stop| stop.is_first).count();
        let ByteRange { start, end } = self.made.range;
        let moved = |place: Place| Place {
            at: place.at - end + start + self.made.text.len() as u32,
            within: if place.within.index() < first_boxes {
                place.within
            } else {
                BoxId(place.within.0 + now.boxes.len() as u32 - was.boxes.len() as u32)
            },
        };
        let is_alike =
            |(was, now): (&TexBox, &TexBox)| (was.name, was.is_text) == (now.name, now.is_text);
        let pairs = || was.boxes.iter().zip(&now.boxes);
        let last_pairs = was.boxes.iter().rev().zip(now.boxes.iter().rev());
        before
            .iter()
            .zip(now_before)
            .all(|(was, now)| was.place == now.place || is_moved(was, now))
            && behind
                .iter()
                .zip(now_behind)
                .all(|(was, now)| moved(was.place) == now.place)
            && new
                .iter()
                .map(|stop| stop.place.at)
                .eq(self.stops.iter().copied())
            && pairs().take(first_boxes).all(is_alike)
            && last_pairs.take(last_boxes).all(is_alike)
    }
}

/// The place for a caret at the byte `at`: there, or before the blanks that are there, or else the next one.
fn settle(tex: &str, read: &Tex, at: u32) -> Option<Place> {
    let next = read.number_after(at);
    let before = read.stops.get(next.checked_sub(1)?)?.place;
    let mut scan = Scanner::new(tex);
    scan.at = before.at as usize;
    scan.skip_blanks();
    if before.at == at || scan.at >= at as usize {
        return Some(before);
    }
    read.stops.get(next).map(|stop| stop.place)
}

/// Makes `edit` in a box that has no braces yet, as one edit with the braces. All ids and places of the TeX with
/// braces are those of `read`, but for the bytes.
pub(super) fn in_braces(
    tex: &str,
    read: &Tex,
    within: BoxId,
    edit: impl FnOnce(&str, &Tex) -> Option<TexEdited>,
) -> Option<TexEdited> {
    let range = read.boxes[within.index()].range;
    let (first, last) = read.ends_of(within)?;
    let stops = read.stops[first..=last].iter();
    let attempt = Attempt {
        made: Replacement {
            range,
            text: format!("{{{}}}", slice(tex, range)),
        },
        gone: first..last + 1,
        stops: stops.map(|stop| stop.place.at + 1).collect(),
        caret: range.start,
    };
    let (braced, now) = attempt.made(tex, read)?;
    let TexEdited { made, place } = edit(&braced, &now)?;
    let after = made.apply(&braced)?;
    let end = after.len() - (tex.len() - range.end as usize);
    let made = Replacement {
        range,
        text: after[range.start as usize..end].to_owned(),
    };
    Some(TexEdited { made, place })
}

/// Whether `after` would become a part of the name that `before` ends with.
pub(super) fn needs_blank(before: &str, after: &str) -> bool {
    let is_of_name = |sign: char| sign.is_ascii_alphabetic() || sign == '@';
    let rest = before.trim_end_matches(is_of_name);
    // Two are the line break of a grid, which has no name.
    let backslashes = rest.len() - rest.trim_end_matches('\\').len();
    after.starts_with(is_of_name) && rest.len() < before.len() && backslashes % 2 == 1
}

/// `text` for `range`, with a blank on each side where a name would go on, and where `text` starts in it.
pub(super) fn with_blanks(tex: &str, range: ByteRange, text: &str) -> (String, u32) {
    let before = &tex[..range.start as usize];
    let after = &tex[range.end as usize..];
    if text.is_empty() {
        let blank = if needs_blank(before, after) { " " } else { "" };
        return (blank.to_owned(), 0);
    }
    let start = if needs_blank(before, text) { " " } else { "" };
    let end = if needs_blank(text, after) { " " } else { "" };
    (format!("{start}{text}{end}"), start.len() as u32)
}
