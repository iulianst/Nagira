//! Which marks a new format gets: those that the document uses nearby.

use super::Format;
use crate::edit::shown::read;
use crate::pieces::Split;

/// Finds the marks of a format near a piece, and keeps them for the pieces after it.
#[derive(Clone)]
pub(in crate::edit) struct Near<'a> {
    pub text: &'a str,
    pub split: &'a Split,
    pub format: Format,
    found: Option<&'static str>,
    /// The marks without any in the text.
    default: &'static str,
}

impl<'a> Near<'a> {
    pub fn new(text: &'a str, split: &'a Split, format: Format) -> Self {
        Self {
            text,
            split,
            format,
            found: None,
            default: format.default_mark(),
        }
    }

    /// The same, with `default` as the marks without any in the text.
    pub fn or(self, default: &'static str) -> Self {
        Self { default, ..self }
    }

    /// The marks of the nearest text before piece `piece` that has the format, or else after it. Without any,
    /// the default ones.
    pub fn mark(&mut self, piece: usize) -> &'static str {
        let found = self.found.unwrap_or_else(|| {
            let last = |piece| self.marks_in(piece).last();
            let first = |piece| self.marks_in(piece).next();
            let before = (0..piece).rev().find_map(last);
            before
                .or_else(|| (piece..self.split.pieces.len()).find_map(first))
                .unwrap_or(self.default)
        });
        self.found = Some(found);
        found
    }

    /// Remembers the last marks of a piece, for the pieces after it.
    pub fn pass(&mut self, mark: Option<&'static str>) {
        self.found = mark.or(self.found);
    }

    /// The marks of the format in a piece, in order.
    fn marks_in(&self, piece: usize) -> impl Iterator<Item = &'static str> {
        let piece = &self.split.pieces[piece];
        let content = &self.text[piece.content.start as usize..piece.content.end as usize];
        let is_words = piece.kind.has_words();
        // Reading a piece takes much longer than looking for the characters.
        let marks = self.format.marks();
        let has_marks = is_words && marks.iter().any(|mark| content.contains(mark));
        let reading = has_marks.then(|| read(self.text, piece, &self.split.definitions));
        let own = reading.into_iter().flat_map(|reading| reading.marks);
        own.filter(|marks| marks.kind == self.format.kind())
            .filter_map(move |own| {
                let open = &self.text[own.open];
                marks.iter().copied().find(|mark| *mark == open)
            })
    }
}
