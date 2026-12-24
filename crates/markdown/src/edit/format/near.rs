//! Which marks a new format gets: those that the document uses nearby.

use super::Format;
use crate::edit::shown::read;
use crate::pieces::{Piece, PieceKind, Split};
use crate::table::{Cell, CellText, Grid};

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
            let last = |piece| self.mark_in(piece, true);
            let first = |piece| self.mark_in(piece, false);
            let before = (0..piece).rev().find_map(last);
            before
                .or_else(|| (piece..self.split.pieces.len()).find_map(first))
                .unwrap_or(self.default)
        });
        self.found = Some(found);
        found
    }

    /// The marks that the text inside piece `piece` has, or else those of [`Near::mark`].
    pub fn mark_inside(&mut self, piece: usize) -> &'static str {
        self.pass(self.mark_in(piece, true));
        self.mark(piece)
    }

    /// Remembers the last marks of a piece, for the pieces after it.
    pub fn pass(&mut self, mark: Option<&'static str>) {
        self.found = mark.or(self.found);
    }

    /// The last marks of the format in a piece, or the first ones. Those in a table are in its cells.
    fn mark_in(&self, piece: usize, is_last: bool) -> Option<&'static str> {
        let piece = &self.split.pieces[piece];
        if piece.kind.has_words() {
            return self.mark_of(self.text, piece, is_last);
        }
        let content = &self.text[piece.content.start as usize..piece.content.end as usize];
        if piece.kind != PieceKind::Table || !self.has_marks(content) {
            return None;
        }
        let grid = Grid::of(self.text, piece)?;
        let mark = |cell: Cell| {
            let cell = CellText::new(self.text, cell.content);
            self.mark_of(&cell.text, &cell.piece(), is_last)
        };
        let mut cells = grid.cells();
        if is_last {
            cells.rev().find_map(mark)
        } else {
            cells.find_map(mark)
        }
    }

    /// As [`Near::mark_in`], for `piece` of `text`, which has words.
    fn mark_of(&self, text: &str, piece: &Piece, is_last: bool) -> Option<&'static str> {
        // Reading a piece takes much longer than looking for the characters.
        if !self.has_marks(&text[piece.content.start as usize..piece.content.end as usize]) {
            return None;
        }
        let reading = read(text, piece, &self.split.definitions);
        let own = reading.marks.into_iter();
        let mut marks = own
            .filter(|marks| marks.kind == self.format.kind())
            .filter_map(|own| {
                let open = &text[own.open];
                let marks = self.format.marks();
                marks.iter().copied().find(|mark| *mark == open)
            });
        if is_last {
            marks.next_back()
        } else {
            marks.next()
        }
    }

    fn has_marks(&self, text: &str) -> bool {
        self.format.marks().iter().any(|mark| text.contains(mark))
    }
}
