//! Text typed, pasted, composed and deleted in the field with the caret.

use std::fmt;

use nagira_core::history::StepKind;
use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{Edited, Kept, Spot, delete, insert, insert_on_row, source};
use rune::{ClipboardContent, El, Key, KeyEvent, Mods, Tx};

use super::keys::page_key;
use super::reading::{edit_of, whole_units};
use super::{Active, Page, Where};
use crate::document::Document;
use crate::source::step_of;
use crate::{State, undo};

/// What waits until the text being composed is written.
#[derive(Default)]
pub(crate) struct Waiting(Vec<Action>);

type Action = Box<dyn FnOnce(&mut State, &mut Tx) + Send>;

impl fmt::Debug for Waiting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Waiting").field(&self.0.len()).finish()
    }
}

impl State {
    /// Whether an input method has text in the page that is not written yet.
    pub(crate) fn is_composing(&self) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| page.active.edit.is_composing())
    }

    /// Does `then` once the text being composed is written, or now if there is none. Only a field that
    /// loses the focus writes it and resets the system's input method too.
    pub(crate) fn when_written(
        &mut self,
        tx: &mut Tx,
        then: impl FnOnce(&mut State, &mut Tx) + Send + 'static,
    ) {
        if self.is_composing() {
            self.waiting.0.push(Box::new(then));
            tx.blur();
        } else {
            then(self, tx);
        }
    }

    /// Changes the page and the document together, if both are there.
    pub(crate) fn on_page<T>(
        &mut self,
        change: impl FnOnce(&mut Page, &mut Document) -> T,
    ) -> Option<T> {
        Some(change(self.page.as_mut()?, self.doc.as_mut()?))
    }
}

/// Adds what the field with the caret does with text.
pub(super) fn with_input(field: El) -> El {
    field
        .return_inserts_newline(true)
        .reveal_caret_on_focus(true)
        .on_input_key(|s: &mut State, ev, tx| undo::take_key(s, ev, tx) || page_key(s, ev, tx))
        .drag_selection(false)
        .accepts_text_drop(false)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            let kind = step_of(tx.input_cause());
            s.on_page(|page, doc| page.recorded(doc, kind, Page::take_edit));
        })
        .on_input_selection(|s: &mut State, _: &mut Tx| {
            s.on_page(|page, doc| {
                if page.follow_caret() {
                    doc.end_run();
                }
            });
        })
        .on_input_paste(paste)
        .on_input_copy(|s: &mut State, _, _: &mut Tx| {
            let text = s.on_page(|page, doc| page.selected_source(doc))?;
            Some(ClipboardContent::new(text))
        })
        .on_focus_change(focus_changed)
}

/// Pasted text takes the document's line ending.
fn paste(s: &mut State, content: &ClipboardContent, _: &mut Tx) -> bool {
    if s.is_composing() || !content.has_plain() {
        return false;
    }
    let written = s.on_page(|page, doc| {
        page.recorded(doc, StepKind::Paste, |page, doc| {
            let range = page.selection();
            page.write(doc, range, content.text());
        });
    });
    written.is_some()
}

/// Goes on with what waited for the field to write its text, and gives the focus back.
fn focus_changed(s: &mut State, has_focus: bool, tx: &mut Tx) {
    if has_focus || s.waiting.0.is_empty() {
        return;
    }
    s.on_page(|page, doc| page.recorded(doc, StepKind::Typing, Page::take_edit));
    if let Some(page) = &mut s.page {
        page.take_focus();
    }
    for action in std::mem::take(&mut s.waiting.0) {
        action(s, tx);
    }
}

impl Page {
    /// Takes what was edited in the field into the document. Text being composed is not edited yet.
    fn take_edit(&mut self, doc: &mut Document) {
        let active = &self.active;
        let edit = &active.edit;
        if edit.is_composing() || edit.text == active.field.text {
            return;
        }
        let made = edit_of(&active.field, active.start, &edit.text, edit.range().1);
        let made = made.map(|made| self.shown_deletion(&made).unwrap_or(made));
        let Some(made) = made else {
            return;
        };
        let mut range = made.range;
        // The field cannot say on which side of hidden text its caret is.
        if range.is_empty() && range.start == active.start + active.placed as u32 {
            range = ByteRange::new(active.caret, active.caret);
        }
        self.write(doc, range, &made.text);
    }

    /// The deletion meant by `made`, if that one only took hidden text beside the caret.
    fn shown_deletion(&self, made: &Replacement) -> Option<Replacement> {
        let Active {
            field,
            start,
            placed,
            ..
        } = &self.active;
        let (from, to) = (made.range.start - start, made.range.end - start);
        let hidden = super::concealed(field)
            .into_iter()
            .find(|hidden| hidden.start <= from && to <= hidden.end)?;
        if !made.text.is_empty() || from == to {
            return None;
        }
        let (caret, key) = if (from as usize) < *placed {
            (hidden.start, Key::Backspace)
        } else {
            (hidden.end, Key::Delete)
        };
        let mut edit = super::edit_of(field);
        edit.set_caret(caret as usize);
        let mods = Mods::default();
        edit.key(&KeyEvent { key, mods }, None);
        edit_of(field, *start, &edit.text, edit.range().1)
    }

    /// Puts `new` in place of `range`, as the rules for hidden marks say.
    pub(super) fn write(&mut self, doc: &mut Document, range: ByteRange, new: &str) {
        let new = normalize(new, doc.ending());
        let edited = self.edited(doc.text(), doc.ending(), range, &new);
        self.make(doc, edited);
    }

    /// The edit that puts `new` in place of `range`, as the rules for hidden marks say.
    pub(super) fn edited(
        &self,
        text: &str,
        ending: LineEnding,
        range: ByteRange,
        new: &str,
    ) -> Option<Edited> {
        let on_row =
            |text: &str, caret| insert_on_row(text, ending, &self.split, caret, new, &self.kept);
        let at = |piece| Spot {
            text,
            ending,
            split: &self.split,
            piece,
        };
        match self.active.place {
            Where::Row | Where::End => on_row(text, self.active.caret),
            Where::Below(_) | Where::New(_) => self.first_text(text, ending, new),
            Where::Piece(piece) | Where::Language(piece) | Where::After(piece) => {
                if new.is_empty() {
                    Some(delete(at(piece), range, &self.kept))
                } else {
                    insert(at(piece), range, new, &self.kept)
                }
            }
        }
    }

    /// Makes an edit in the document. Without one, the field shows again what it showed. One that
    /// changes nothing only moves the caret.
    pub(super) fn make(&mut self, doc: &mut Document, edited: Option<Edited>) {
        let made = edited.and_then(|edited| {
            let (made, caret) = doc.replace_at(edited.made, edited.caret)?;
            Some((made, caret, edited.kept))
        });
        if let Some((made, caret, _)) = &made
            && made.range.is_empty()
            && made.text.is_empty()
        {
            self.set_caret(doc.text(), *caret);
            return;
        }
        let Some((made, caret, kept)) = made else {
            let (id, place, caret) = (self.active.id, self.active.place, self.active.caret);
            self.activate(doc.text(), id, place, caret);
            return;
        };
        self.update(doc.text(), &made, caret);
        self.left.add(&kept);
        self.kept = kept;
    }

    /// Follows the caret that Rune moved in the field. Returns whether it moved.
    fn follow_caret(&mut self) -> bool {
        let is_edited = self.active.edit.text != self.active.field.text;
        if is_edited || self.active.edit.is_composing() {
            return false;
        }
        let caret = self.caret();
        let has_moved = caret != self.active.caret;
        self.active.from = self.active.edit.range().0;
        if has_moved {
            self.active.caret = caret;
            self.active.placed = self.active.edit.range().1;
            self.kept = Kept::default();
        }
        has_moved
    }

    /// What is selected in the field, or the caret.
    pub(super) fn selection(&self) -> ByteRange {
        let active = &self.active;
        let (start, end) = active.edit.range();
        if start == end || active.place.field_piece().is_none() {
            return ByteRange::new(self.caret(), self.caret());
        }
        let range = whole_units(
            ByteRange::new(start as u32, end as u32),
            &active.field.units,
        );
        ByteRange::new(active.start + range.start, active.start + range.end)
    }

    fn selected_source(&self, doc: &Document) -> String {
        let range = self.selection();
        let text = doc.text();
        match self.active.place {
            Where::Piece(piece) => {
                let at = Spot {
                    text,
                    ending: doc.ending(),
                    split: &self.split,
                    piece,
                };
                source(at, range)
            }
            _ => text[range.start as usize..range.end as usize].to_owned(),
        }
    }

    /// Where a click aimed at, moved with the edits since.
    pub(super) fn aim_moved(&mut self, made: &Replacement) {
        self.aim = self.aim.map(|aim| made.moved(aim));
    }
}

#[cfg(test)]
mod tests;
