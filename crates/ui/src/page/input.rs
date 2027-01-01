//! Text typed, pasted, composed and deleted in the field with the caret.

use nagira_core::ByteRange;
use nagira_core::history::StepKind;
use nagira_core::newline::{LineEnding, normalize};
use nagira_markdown::edit::{
    Backslashes, Edited, Kept, Spot, delete, insert, insert_on_row, insert_typed, source,
    source_between,
};
use rune::{ClipboardContent, El, InputCause, LiveRegion, Tx};

use super::formula::draw_keys::{box_of, tell_box};
use super::keys::page_key;
use super::menu;
use super::pictures::Showing;
use super::reading::{edit_of, put_in, read_by_tools, set_text, whole_units};
use super::selected::Selected;
use super::{Active, Page, Where};
use crate::composing::{focus_changed, window_key};
use crate::document::Document;
use crate::source::step_of;
use crate::{State, commands, undo};

mod beside;

impl State {
    /// Changes the page and the document together, if both are there.
    pub(crate) fn on_page<T>(
        &mut self,
        change: impl FnOnce(&mut Page, &mut Document) -> T,
    ) -> Option<T> {
        let made = change(self.page.as_mut()?, self.doc.as_mut()?);
        // Each edit of a diagram gives it another code. No key looks through a long document for them.
        if self.diagrams.has_many() {
            self.keep_diagrams();
        }
        self.take_drawings();
        Some(made)
    }

    /// Puts the drawings that are there into the field with the caret. Returns whether anything changed.
    pub(crate) fn take_drawings(&mut self) -> bool {
        let can_draw = self.formulas.has_started();
        if let Some(page) = &mut self.page {
            page.choose_line(can_draw);
        }
        let open = self.page.as_ref().zip(self.doc.as_ref());
        let open = open.and_then(|(page, doc)| page.open_key(doc.text()));
        self.formulas.follow(open);
        let Some(page) = &mut self.page else {
            return false;
        };
        let revision = page.revision;
        page.take_places(&self.formulas);
        let has_line = page.revision != revision;
        page.take_drawings(&self.formulas) || has_line
    }
}

/// Adds what the field with the caret does with text.
pub(super) fn with_input(field: El) -> El {
    field
        .return_inserts_newline(true)
        .reveal_caret_on_focus(true)
        .on_input_key(|s: &mut State, ev, tx| {
            undo::take_key(s, ev, tx)
                || commands::take_key(s, ev, tx)
                || window_key(s, ev, tx)
                || page_key(s, ev, tx)
        })
        .drag_selection(false)
        .accepts_text_drop(false)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            let cause = tx.input_cause();
            let kind = step_of(cause);
            let is_set = cause == Some(InputCause::Replace);
            let before = box_of(s);
            s.on_page(|page, doc| {
                page.recorded(doc, kind, |page, doc| {
                    if is_set {
                        page.take_set(doc);
                    } else {
                        page.take_edit(doc, kind);
                    }
                });
            });
            s.note_letter(kind, tx.clock());
            tell_box(s, tx, before);
            tell_note(s, tx);
            s.tell_refused_text(tx);
        })
        .on_input_selection(|s: &mut State, _: &mut Tx| {
            s.on_page(|page, doc| {
                if page.follow_caret(doc.text()) {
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
        // The menu key. The mouse does not reach the field.
        .on_secondary_press(menu::open)
}

/// How text comes into the document. The backslashes that were typed are known only until something else than typed text, a paste
/// or a deletion comes, so a new way in is [`Input::Set`] unless a key or an input method typed the text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Input {
    /// It was typed or composed, at the caret or over what was selected.
    Typed,
    /// It is Markdown from the clipboard.
    Pasted,
    /// There is none: a key deleted something.
    Deleted,
    /// All else, such as what an assistive tool sets. It can have text of the file in it.
    Set,
}

/// Pasted text takes the document's line ending.
fn paste(s: &mut State, content: &ClipboardContent, tx: &mut Tx) -> bool {
    if s.is_composing() || !content.has_plain() {
        return false;
    }
    if s.on_page(|page, doc| page.is_paste_refused(doc, content.text())) == Some(true) {
        s.tell_refused_text(tx);
        return true;
    }
    let written = s.on_page(|page, doc| {
        page.recorded(doc, StepKind::Paste, |page, doc| {
            if page.is_formula_open() {
                page.paste_tex(doc, content.text());
            } else {
                page.replace_selected(doc, content.text(), Input::Pasted);
            }
        });
    });
    tell_note(s, tx);
    s.tell_refused_text(tx);
    written.is_some()
}

/// Tells assistive tools why an edit of the open formula was not made.
fn tell_note(s: &State, tx: &mut Tx) {
    if let Some(note) = s.page.as_ref().and_then(Page::formula_note) {
        tx.announce(s.localizer.text(note), LiveRegion::Polite);
    }
}

impl Page {
    /// Whether an input method has text in the field that is not written yet.
    pub(crate) fn is_composing(&self) -> bool {
        let open = self.open_edit();
        open.unwrap_or(&self.active.edit).is_composing()
    }

    /// Makes the text being composed part of the field, for one that is not built: Rune cannot reach it.
    pub(crate) fn finish_composition(&mut self) {
        self.own_edit().finish_composition();
    }

    /// Takes what was edited in the field into the document, as the step `kind`. Text being composed is not edited yet.
    pub(crate) fn take_edit(&mut self, doc: &mut Document, kind: StepKind) {
        if self.is_formula_open() {
            if !self.take_drawn(doc) {
                self.take_tex(doc);
            }
            return;
        }
        if let Some(own) = self.own_part() {
            self.take_text(doc, own, kind);
            return;
        }
        let active = &self.active;
        let edit = &active.edit;
        if edit.is_composing() || edit.text == active.field.text {
            return;
        }
        let was = active.from.min(active.placed)..active.from.max(active.placed);
        let is_over = !was.is_empty() && put_in(&active.field.text, &was, &edit.text).is_some();
        let (new, caret) = (&edit.text, edit.range().1);
        let made = edit_of(&active.field, active.has_drawn(), was, new, caret);
        let Some((range, new)) = made else {
            return;
        };
        let input = match kind {
            // An input method can write a word of the file again.
            StepKind::Typing if is_over || range.is_empty() => Input::Typed,
            StepKind::Paste => Input::Pasted,
            StepKind::Deletion if new.is_empty() => Input::Deleted,
            _ => Input::Set,
        };
        let is_key = new.is_empty() && active.from == active.placed;
        let range = if is_key {
            self.taken_by_rune(range)
        } else {
            whole_units(range, &active.field)
        };
        // The field has none of a selection over several blocks, so it only put in text at its caret.
        // Text that an assistive tool put in place of other text goes there.
        if self.selected.is_some() && (range.is_empty() || new.is_empty()) {
            self.replace_selected(doc, &new, input);
            return;
        }
        // The field cannot say on which side of hidden text its caret is.
        let is_at_caret = range.is_empty() && range.start as usize == active.placed;
        let place = active.origin.range(range).filter(|_| !is_at_caret);
        let place = place.unwrap_or(ByteRange::new(active.caret, active.caret));
        self.write(doc, place, &new, input);
    }

    /// Takes text into the document that an assistive tool or a correction put into the field: in place of a part of it, or
    /// as all of its text.
    fn take_set(&mut self, doc: &mut Document) {
        if self.is_formula_open() {
            self.take_tex(doc);
            return;
        }
        if let Some(own) = self.own_part() {
            self.take_text(doc, own, StepKind::Paste);
            return;
        }
        let Active {
            field,
            edit,
            origin,
            ..
        } = &self.active;
        // Rune selects what it replaces, which is all of the field where a tool sets that. An undo has it selected again.
        let mut before = edit.clone();
        before.undo();
        let (from, to) = before.range();
        // In an empty field, the text comes in at the caret.
        let is_all = from < to && (from, to) == (0, field.text.len());
        let was = (self.active.from, self.active.placed);
        let was_all = is_all && (was.0.min(was.1), was.0.max(was.1)) == (from, to);
        let mut made = None;
        if is_all {
            if edit.text == read_by_tools(field).display_plain() {
                self.make(doc, None);
                return;
            }
            made = set_text(field, &edit.text);
        }
        if made.is_none() && (was_all || !is_all) {
            let new = put_in(&field.text, &(from..to), &edit.text).map(str::to_owned);
            made = new.map(|new| (ByteRange::new(from as u32, to as u32), new));
        }
        let Some((range, new)) = made else {
            // The field shows the document again.
            self.make(doc, None);
            return;
        };
        let is_at_rest = range.is_empty() && from == self.active.placed;
        if self.selected.is_some() && !is_all && is_at_rest {
            // The field has none of a selection over several blocks, so what replaces it comes in at the caret. A tool can
            // also put text at another place, which leaves what is selected.
            self.replace_selected(doc, &new, Input::Set);
            return;
        }
        let range = whole_units(range, field);
        let caret = self.active.caret;
        // The field cannot say on which side of hidden text its caret is.
        let is_at_caret = !is_all && range.is_empty() && from == self.active.placed;
        let range = origin.range(range).filter(|_| !is_at_caret);
        let range = range.unwrap_or(ByteRange::new(caret, caret));
        if caret < range.start || range.end < caret {
            // What is kept is for text at the caret.
            self.kept = Kept::default();
        }
        self.write(doc, range, &new, Input::Set);
    }

    /// Puts `new` in place of `range`, as the rules for hidden marks say. Only what is pasted is Markdown.
    pub(super) fn write(&mut self, doc: &mut Document, range: ByteRange, new: &str, input: Input) {
        match self.fits_tag(doc.text(), range, new) {
            Some(new) => self.put(doc, range, new, input),
            None => self.show_again(doc.text()),
        }
    }

    /// Shows in the field what the document has, with what was selected before the edit that is not made.
    fn show_again(&mut self, text: &str) {
        let Active {
            id,
            place,
            caret,
            from,
            placed,
            is_backward,
            ..
        } = self.active;
        self.activate(text, id, place, caret);
        let (anchor, caret) = if is_backward {
            (placed, from)
        } else {
            (from, placed)
        };
        self.active.select(anchor, caret);
    }

    /// As [`Page::write`], whatever that makes of the block.
    pub(super) fn put(&mut self, doc: &mut Document, range: ByteRange, new: &str, input: Input) {
        let new = normalize(new, doc.ending());
        let text = doc.text();
        let insert = |new: &str| self.edited(text, doc.ending(), range, new);
        let typed = &self.left.backslashes;
        let as_typed = |typed| insert_typed(text, &self.split, range, &new, typed, insert);
        let edited = match input {
            Input::Typed | Input::Deleted => as_typed(typed),
            Input::Pasted => insert(&new).map(|mut edited| {
                edited.kept.backslashes =
                    typed.after_paste(text, &self.split, &edited, range, &new);
                edited
            }),
            Input::Set => as_typed(&Backslashes::default()).map(|mut edited| {
                edited.kept.backslashes = Backslashes::default();
                edited
            }),
        };
        let takes_text = |edited: &Edited| range.is_empty() && !edited.made.range.is_empty();
        if self.is_in_code() && edited.as_ref().is_some_and(takes_text) {
            // The end of the code took the place of the line of a typed one. An undo brings back just that line.
            doc.end_run();
        }
        let is_typed = !new.is_empty() && !new.contains(['\r', '\n']);
        let spaces = match input {
            Input::Typed if edited.is_some() => new.as_ref(),
            // The space before what goes can move out of the marks of a format.
            Input::Deleted if self.left.is_typed_space(range.start) => " ",
            _ => "",
        };
        self.make_by(doc, edited, is_typed);
        let above = &doc.text()[..self.active.caret as usize];
        self.left.add_spaces(above, spaces);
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
            Where::Below(_) | Where::New(_) | Where::On(_) => self.first_text(text, ending, new),
            Where::Part(_) => None,
            Where::Cell(_) => self
                .on_cell(text, ending, |cell| {
                    if new.is_empty() {
                        cell.delete(range, &self.kept)
                    } else {
                        cell.insert(range, new, &self.kept)
                    }
                })
                .flatten(),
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
        self.make_by(doc, edited, false);
    }

    /// As [`Page::make`]. `is_typed` says whether it writes text that was typed, in one line.
    fn make_by(&mut self, doc: &mut Document, edited: Option<Edited>, is_typed: bool) {
        // The document makes the edit as small as it can be, without marks that were there.
        let typed = edited.as_ref().filter(|_| is_typed).map(|edited| {
            let start = edited.made.range.start;
            ByteRange::new(start, start + edited.made.text.len() as u32)
        });
        let made = edited.and_then(|edited| {
            let (made, caret) = doc.replace_at(edited.made, edited.caret)?;
            Some((made, caret, edited.kept))
        });
        if let Some((made, caret, kept)) = &made
            && made.range.is_empty()
            && made.text.is_empty()
        {
            // What was typed over the same text is typed now.
            self.left.backslashes.clone_from(&kept.backslashes);
            self.set_caret(doc.text(), *caret);
            return;
        }
        let Some((made, caret, kept)) = made else {
            let (id, place, caret) = (self.active.id, self.active.place, self.active.caret);
            self.activate(doc.text(), id, place, caret);
            return;
        };
        self.update_by(doc.text(), &made, caret, typed, kept);
    }

    /// Follows the caret that Rune moved in the field. Returns whether it moved.
    pub(super) fn follow_caret(&mut self, text: &str) -> bool {
        if self.is_formula_open() {
            return self.follow_tex(text);
        }
        if self.own_part().is_some() {
            return self.follow_text();
        }
        if self.active.edit.text != self.active.field.text {
            return false;
        }
        if self.is_composing() {
            return self.follow_replaced();
        }
        self.leave_formula();
        if let Some(selected) = self.selected {
            let edit = &self.active.edit;
            // A tool that selects a part of the field starts anew, mostly somewhere else.
            let is_empty = edit.anchor == edit.focus;
            if !is_empty && edit.anchor == self.active.placed {
                // Shift and a key took the end of the selection along.
                self.kept = Kept::default();
                let caret = self.place_in_field(edit.focus).unwrap_or(selected.caret);
                self.select_whole(text, Selected { caret, ..selected });
                return true;
            }
            if is_empty && self.caret() == self.active.caret {
                return false;
            }
            self.selected = None;
        }
        let caret = self.caret();
        let has_moved = caret != self.active.caret;
        (self.active.from, self.active.placed) = self.active.edit.range();
        self.active.is_backward = self.active.edit.anchor > self.active.edit.focus;
        if has_moved {
            self.active.caret = caret;
            self.kept = Kept::default();
            self.see_line(text, self.same_line());
            self.see_tag(text);
        }
        has_moved
    }

    /// Follows what the composed text will replace. An input method or a tool can choose something else meanwhile.
    /// Returns whether the caret moved.
    fn follow_replaced(&mut self) -> bool {
        let caret = self.caret();
        let active = &mut self.active;
        let (from, to) = active.edit.range();
        if (
            active.from.min(active.placed),
            active.from.max(active.placed),
        ) == (from, to)
        {
            return false;
        }
        let has_moved = caret != active.caret;
        active.is_backward = active.edit.anchor > active.edit.focus;
        (active.from, active.placed, active.caret) = (from, to, caret);
        if has_moved {
            self.kept = Kept::default();
        }
        has_moved
    }

    /// What is selected in the field, or the caret.
    pub(super) fn selection(&self) -> ByteRange {
        let active = &self.active;
        let (start, end) = active.edit.range();
        let shown = ByteRange::new(start as u32, end as u32);
        let shown = whole_units(shown, &active.field);
        let range = active.origin.range(shown).filter(|_| start != end);
        range.unwrap_or_else(|| ByteRange::new(self.caret(), self.caret()))
    }

    #[cfg(all(test, feature = "math"))]
    pub(crate) fn selected_range(&self) -> ByteRange {
        self.selection()
    }

    #[cfg(all(test, feature = "math"))]
    pub(crate) fn kept(&self) -> &Kept {
        &self.kept
    }

    /// The Markdown of what is selected.
    pub(super) fn selected_source(&self, doc: &Document) -> String {
        if let Some(tex) = self.selected_tex() {
            return tex.to_owned();
        }
        if self.own_part().is_some() {
            return self.selected_in_text().to_owned();
        }
        let text = doc.text();
        let whole = self.selected.map(Selected::range);
        if let Some(range) = whole.or_else(|| self.own_bounds(text)) {
            return source_between(text, doc.ending(), &self.split, range);
        }
        let range = self.selection();
        match self.active.place {
            Where::Cell(_) => {
                let source = self.on_cell(text, doc.ending(), |cell| cell.source(range));
                source.unwrap_or_default()
            }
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
}

#[cfg(test)]
mod backslash_tests;
#[cfg(test)]
mod beside_tests;
#[cfg(test)]
pub(super) mod tests;

impl Active {
    /// Whether the field shows a formula as a picture.
    fn has_drawn(&self) -> bool {
        self.showing.contains(&Showing::Drawn)
    }
}
