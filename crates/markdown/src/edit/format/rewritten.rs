//! A change of several parts of a text, made as one.

use std::ops::Range;

use nagira_core::ByteRange;

use crate::edit::{Edited, Shifted, changed};

/// A text of which some parts are written again, from the first to the last. The text between them is
/// copied once.
pub(super) struct Rewritten<'a> {
    text: &'a str,
    selected: [usize; 2],
    /// Where the ends of the selection are, once they are known.
    places: [Option<usize>; 2],
    /// Where the first part starts.
    start: Option<usize>,
    /// Up to where the text is in `new`.
    end: usize,
    /// The text from `start` on.
    new: String,
}

impl<'a> Rewritten<'a> {
    pub fn new(text: &'a str, selected: ByteRange) -> Self {
        Self {
            text,
            selected: [selected.start as usize, selected.end as usize],
            places: [None; 2],
            start: None,
            end: 0,
            new: String::new(),
        }
    }

    /// Writes `source` in place of the lines `part`, which are after those before. `place` gives where a
    /// place in `part` is in `source`, both from their start. Its second argument is set for the start of a
    /// selection, which stays before its first character.
    pub fn replace(
        &mut self,
        part: Range<usize>,
        source: &str,
        place: impl Fn(usize, bool) -> usize,
    ) {
        let first = *self.start.get_or_insert_with(|| {
            self.end = part.start;
            part.start
        });
        self.keep_places(part.start);
        self.new.push_str(&self.text[self.end..part.start]);
        let start = first + self.new.len();
        let is_caret = self.selected[0] == self.selected[1];
        for (index, known) in self.places.iter_mut().enumerate() {
            let at = self.selected[index];
            let is_start = index == 0 && !is_caret;
            // A selection does not start at the end of a part, but at the next one.
            let is_in_part = at < part.end || (at == part.end && !is_start);
            if known.is_none() && is_in_part {
                *known = Some(start + place(at - part.start, is_start));
            }
        }
        self.new.push_str(source);
        self.end = part.end;
    }

    /// Notes the ends of the selection that are before byte `end`, in text that stays.
    fn keep_places(&mut self, end: usize) {
        let new = self.start.unwrap_or_default() + self.new.len();
        for (known, at) in self.places.iter_mut().zip(self.selected) {
            if known.is_none() && at < end {
                *known = Some((new + at).saturating_sub(self.end));
            }
        }
    }

    /// The change, or `None` if nothing was written again.
    pub fn finish(mut self) -> Option<Shifted> {
        let start = self.start?;
        self.keep_places(usize::MAX);
        let [first, last] = self.places.map(Option::unwrap_or_default);
        let edited = changed(&self.text[start..self.end], start, &self.new, 0);
        Some(Shifted {
            edited: Edited {
                caret: last as u32,
                ..edited
            },
            range: ByteRange::new(first as u32, last as u32),
        })
    }
}
