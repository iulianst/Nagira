//! What the caret was in before and after each edit, for the undo history. A place in the text does not
//! say it: below a rule, or in a row that is not written yet, text typed next goes elsewhere.

use nagira_core::history::StepKind;
use nagira_core::{BlockId, Replacement};
use nagira_markdown::edit::{Kept, toggle_task};
use nagira_markdown::tex;

use super::diagram::back::LastPart;
use super::diagram::typing::Shown;
use super::fence::Fence;
use super::left::Left;
use super::row::NewRow;
use super::selected::Selected;
use super::tag::Tag;
use super::{Page, Where};
use crate::document::Document;
use crate::document::undo::Stop;

/// What the caret is in, and what edits left for the text typed next. It holds for the text it was taken
/// with, and an undo gives back exactly that text.
#[derive(Clone, Debug)]
pub(crate) struct Held {
    place: Where,
    caret: u32,
    /// What is selected in the field: where the selection was started, and the caret.
    selected: (usize, usize),
    /// What is selected over several blocks.
    across: Option<Selected>,
    kept: Kept,
    left: Left,
    row: Option<NewRow>,
    fence: Fence,
    tag: Option<Tag>,
    /// What is selected of the TeX of the formula that is open, unless that is not in the document.
    tex: Option<(usize, usize)>,
    /// Where the caret is in the drawing of that formula, if it is there.
    place_in_tex: Option<tex::Place>,
    /// What the field of a part of a diagram shows, if its text is open.
    shown: Option<Shown>,
}

impl Page {
    /// Where the caret is, as it was before an edit that is not taken into the document yet.
    pub(super) fn stop(&self) -> Stop {
        let active = &self.active;
        let caret = active.caret as usize;
        let anchor = match active.origin.place(active.from) {
            Some(anchor) if active.from != active.placed => anchor as usize,
            _ => caret,
        };
        let directed = |start, end| {
            if active.is_backward {
                (end, start)
            } else {
                (start, end)
            }
        };
        let across = |selected: Selected| (selected.anchor as usize, selected.caret as usize);
        Stop {
            selection: self
                .selected
                .map_or_else(|| directed(anchor, caret), across),
            held: Some(Held {
                place: active.place,
                caret: active.caret,
                selected: directed(active.from, active.placed),
                across: self.selected,
                kept: self.kept.clone(),
                left: self.left.undone(),
                row: self.row.clone(),
                fence: self.fence_undone(),
                tag: self.tag.clone(),
                tex: self.selected_in_tex(),
                place_in_tex: self.place_in_tex(),
                shown: self.open_shown(),
            }),
        }
    }

    /// Makes an edit, and records what it changed as one step.
    pub(crate) fn recorded<T>(
        &mut self,
        doc: &mut Document,
        kind: StepKind,
        edit: impl FnOnce(&mut Self, &mut Document) -> T,
    ) -> T {
        // The caret may have come back to where the last edit left it.
        if self.has_moved {
            doc.end_run();
        }
        let before = self.before_composing.take();
        let mut before = before.unwrap_or_else(|| self.stop());
        // Enter leaves the line of a fence as it is, so after an undo of that a new one is still new.
        if let Some(held) = before.held.as_mut().filter(|_| kind == StepKind::LineBreak) {
            held.fence = self.fence();
        }
        let made = edit(self, doc);
        doc.record_between(kind, before, self.stop());
        self.has_moved = false;
        made
    }

    /// Takes over an undo or redo, which made `made` in the document, and puts the caret back in what it
    /// was in. `last` is the part of a diagram that was selected until now.
    pub(crate) fn restore(
        &mut self,
        text: &str,
        made: &Replacement,
        stop: Stop,
        last: Option<&LastPart>,
    ) {
        let (anchor, caret) = stop.selection;
        self.line = None;
        let open = self.drop_formula();
        self.update(text, made, caret as u32);
        let count = self.split.pieces.len();
        let is_there = |held: &Held| held.place.piece().is_none_or(|piece| piece < count);
        let Some(held) = stop.held.filter(is_there) else {
            if anchor == caret {
                self.set_caret(text, self.past_fence(text, caret as u32));
            } else {
                self.select_source(text, anchor, caret);
            }
            return;
        };
        self.go_to(text, held.place, held.caret);
        self.kept = held.kept;
        self.left = held.left;
        self.row = held.row;
        self.set_fence(text, held.fence);
        self.tag = held.tag;
        let (from, to) = held.selected;
        if self.own_part().is_none() {
            self.active.select(from, to);
        } else {
            self.stay_open(text, last, held.shown);
        }
        self.selected = held.across;
        if let Some(selected) = held.tex {
            self.restore_tex(text, open, selected, held.place_in_tex);
        }
    }

    /// Closes the row with the caret if it is not in the document. Returns whether it was open.
    pub(crate) fn close_row(&mut self, text: &str) -> bool {
        let is_open = self.has_open_row();
        if is_open {
            self.set_caret(text, self.active.caret);
        }
        is_open
    }

    /// Whether the caret is in a row that is not in the document and that an undo closes.
    pub(crate) fn has_open_row(&self) -> bool {
        matches!(self.active.place, Where::New(_))
    }

    /// Checks the box of the task with this id, or clears it. The caret stays. Undone, it goes to the
    /// task.
    pub(super) fn toggle_box(&mut self, doc: &mut Document, id: BlockId) {
        let piece = self.ids.iter().position(|other| *other == id);
        let spot = piece.and_then(|piece| self.spot(doc.text(), piece));
        let made = spot.and_then(toggle_task);
        if let Some(made) = made {
            self.keep_tag(doc, |page, doc| page.make_in_box(doc, made));
        }
    }

    fn make_in_box(&mut self, doc: &mut Document, made: Replacement) {
        let Some(made) = doc.replace(made) else {
            return;
        };
        let at = made.range.start as usize;
        let stop = Stop {
            selection: (at, at),
            held: None,
        };
        doc.record_between(StepKind::TaskBox, stop.clone(), stop);
        let caret = made.moved(self.caret());
        let place = self.active.place;
        let row = self.row.clone();
        let kept = self.kept.clone();
        // The mark in the box keeps its length, so what is selected stays where it was.
        let selected = self.ends();
        let shown = self.open_shown();
        self.update(doc.text(), &made, caret);
        // In a row below a block, text goes on in a paragraph of its own.
        match place {
            Where::End => self.set_caret_at_end(doc.text()),
            // The place in the text does not say which cell it is of a row that lacks some, or whether it is the row
            // below the table. In the dashes of a new table, the caret only stays while they are written.
            Where::After(_) | Where::Below(_) | Where::Cell(_) | Where::Part(_) => {
                self.go_to(doc.text(), place, caret);
            }
            // The mark in the box is one byte before and after, so the row is still where it was.
            Where::New(_) => {
                self.go_to(doc.text(), place, caret);
                self.row = row;
            }
            _ => {}
        }
        // Text typed next goes on as before. No place moved.
        self.kept = kept;
        if !selected.range().is_empty() {
            self.select(doc.text(), selected);
        }
        // The text of a box stays open.
        if let Some(shown) = shown {
            self.show_text(&shown);
        }
    }
}

#[cfg(test)]
mod tests;
