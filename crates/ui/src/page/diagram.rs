//! A box or an arrow of a flowchart that is selected on the page.

pub(super) mod actions;
pub(super) mod back;
mod clipboard;
pub(super) mod draw;
mod find;
mod hold;
pub(super) mod keys;
pub(super) mod names;
pub(super) mod note;
pub(super) mod typing;
mod walk;

use nagira_core::newline::LineEnding;
use nagira_core::{BlockId, Replacement};
use nagira_markdown::code_of;
use nagira_markdown::edit::{Fenced, Spot};
use nagira_markdown::flowchart::{ChartPart, read};
use rune::Picked;

use super::mouse::Under;
use super::{Page, Where};
use crate::State;
use crate::diagrams::{LIMITS, Owner};
use find::part_at;
use note::Refusal;

/// A part of the diagram that is this piece.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PartPlace {
    pub(super) piece: usize,
    pub(super) part: ChartPart,
}

/// What the field of a part shows of its text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum PartText {
    /// Nothing. The caret is at its end.
    #[default]
    Closed,
    /// All of it as marked, and what is typed takes its place: it is a new box that nobody has left or changed.
    New,
    Open,
}

/// What is known of the selected part while the caret stays.
#[derive(Clone, Debug, Default)]
pub(super) struct PartState {
    pub(super) text: PartText,
    /// Why its last edit was not made. It goes with the next key.
    pub(super) refused: Option<Refusal>,
    /// A key selected it, and it is scrolled to once its diagram is drawn.
    pub(super) is_awaited: bool,
    /// The caret went from it to its diagram, which is in view already.
    pub(super) is_left: bool,
}

impl State {
    /// What the last drawing of the diagram with the caret is kept for.
    pub(crate) fn diagram_owner(&self) -> Owner {
        let visit = self.page.as_ref().map_or(0, |page| page.visit);
        (self.page_count, visit)
    }

    /// What is where `hit` is on the drawing of a diagram: a part of it that can be edited, or only the diagram.
    pub(super) fn under_drawing(&self, id: BlockId, hit: &Picked) -> Under {
        let part = || {
            let (page, doc) = self.page.as_ref().zip(self.doc.as_ref())?;
            let piece = page.ids.iter().position(|other| *other == id)?;
            let code = code_of(doc.text(), &page.split.pieces, piece);
            let picture = self.diagrams.picture(&code)?;
            let scale = hit.rect()[2] / picture.size[0];
            let at = hit.local().map(|side| side / scale);
            part_at(picture.places.as_ref()?, at, scale)
        };
        part().map_or(Under::Block(id), |part| Under::Part(id, part))
    }
}

impl Page {
    /// The part that is selected.
    pub(super) fn own_part(&self) -> Option<PartPlace> {
        match self.active.place {
            Where::Part(place) => Some(place),
            _ => None,
        }
    }

    /// The diagram that the caret is on, or on a part of it, unless something is selected over it.
    pub(super) fn diagram_here(&self, text: &str) -> Option<usize> {
        let part = self.own_part().map(|own| own.piece);
        part.or_else(|| self.own_diagram(text))
    }

    /// Where the code of the drawn block with the caret starts after `made`, unless that changes something of its fence, and
    /// how many pieces there are from it on. An undo or redo that deletes the block can look like a change of its code, if
    /// the next one starts alike. Then there are fewer pieces.
    pub(super) fn code_after(&self, made: &Replacement) -> Option<(u32, usize)> {
        let (Where::On(piece) | Where::Part(PartPlace { piece, .. })) = self.active.place else {
            return None;
        };
        let below = self.split.pieces.len() - piece;
        let piece = &self.split.pieces[piece];
        let start = piece.content.start;
        if start <= made.range.start {
            return Some((start, below));
        }
        (made.range.end <= piece.range.start).then(|| (made.moved(start), below))
    }

    /// Selects a part of the diagram `id`. The caret of the document goes to its text in the code. If the part is gone, the
    /// caret goes on the diagram.
    pub(super) fn select_part(&mut self, text: &str, id: BlockId, part: ChartPart) {
        let Some(piece) = self.ids.iter().position(|other| *other == id) else {
            return;
        };
        // Its text stays open.
        if self.own_part() == Some(PartPlace { piece, part }) {
            return;
        }
        match self.place_of_part(text, piece, part) {
            Some(caret) => self.go_to(text, Where::Part(PartPlace { piece, part }), caret),
            None => self.set_caret(text, self.split.pieces[piece].content.start),
        }
    }

    /// Where the text of a part starts in the document. `None` if the diagram has no such part.
    fn place_of_part(&self, text: &str, piece: usize, part: ChartPart) -> Option<u32> {
        let at = Spot {
            text,
            ending: LineEnding::Lf,
            split: &self.split,
            piece,
        };
        let code = Fenced::new(at)?;
        let chart = read(code.code(), &LIMITS).ok()?;
        let is_there = match part {
            ChartPart::Box(number) => (number as usize) < chart.boxes().len(),
            ChartPart::Arrow(number) => (number as usize) < chart.arrows().len(),
        };
        is_there.then(|| code.place(chart.place(part).start))
    }

    /// Goes from a part to its diagram, which gets the frame then. Returns whether there was one.
    pub(super) fn leave_part(&mut self, text: &str) -> bool {
        let Some(PartPlace { piece, .. }) = self.own_part() else {
            return false;
        };
        let start = self.split.pieces[piece].content.start;
        self.go_to(text, Where::On(piece), start);
        true
    }
}

#[cfg(test)]
mod back_tests;
#[cfg(test)]
mod begin_tests;
#[cfg(test)]
mod clipboard_tests;
#[cfg(test)]
mod delete_tests;
#[cfg(test)]
mod hold_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod new_tests;
#[cfg(test)]
mod note_tests;
#[cfg(test)]
mod open_tests;
#[cfg(test)]
mod plus_tests;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod typing_tests;
#[cfg(test)]
mod walk_tests;
