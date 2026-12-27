//! Text typed, pasted, composed and deleted in the field with the caret.

use nagira_core::history::StepKind;
use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::PieceKind;
use nagira_markdown::edit::{
    Backslashes, Edited, Kept, Spot, delete, insert, insert_on_row, insert_typed, source,
    source_between,
};
use nagira_render::{Field, UnitKind};
use rune::{ClipboardContent, El, Key, KeyEvent, KeyPlatform, Tx};

use super::keys::page_key;
use super::menu;
use super::reading::{edit_between, whole_units};
use super::selected::Selected;
use super::{Active, Page, Where};
use crate::composing::{focus_changed, window_key};
use crate::document::Document;
use crate::source::step_of;
use crate::{State, commands, undo};

impl State {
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
        .on_input_key(|s: &mut State, ev, tx| {
            undo::take_key(s, ev, tx)
                || commands::take_key(s, ev, tx)
                || window_key(s, ev, tx)
                || page_key(s, ev, tx)
        })
        .drag_selection(false)
        .accepts_text_drop(false)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            let kind = step_of(tx.input_cause());
            s.on_page(|page, doc| page.recorded(doc, kind, |page, doc| page.take_edit(doc, kind)));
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
fn paste(s: &mut State, content: &ClipboardContent, _: &mut Tx) -> bool {
    if s.is_composing() || !content.has_plain() {
        return false;
    }
    let written = s.on_page(|page, doc| {
        page.recorded(doc, StepKind::Paste, |page, doc| {
            page.replace_selected(doc, content.text(), Input::Pasted);
        });
    });
    written.is_some()
}

impl Page {
    /// Whether an input method has text in the field that is not written yet.
    pub(crate) fn is_composing(&self) -> bool {
        self.active.edit.is_composing()
    }

    /// Makes the text being composed part of the field, for one that is not built: Rune cannot reach it.
    pub(crate) fn finish_composition(&mut self) {
        self.active.edit.finish_composition();
    }

    /// Takes what was edited in the field into the document, as the step `kind`. Text being composed is not edited yet.
    pub(crate) fn take_edit(&mut self, doc: &mut Document, kind: StepKind) {
        let active = &self.active;
        let edit = &active.edit;
        if edit.is_composing() || edit.text == active.field.text {
            return;
        }
        // An assistive tool can set all of the text, with what is hidden in it, so only what it changed counts.
        let is_set = kind == StepKind::Other;
        let over = (!is_set).then(|| self.put_over()).flatten();
        let is_over = over.is_some();
        let made = over.or_else(|| edit_between(&active.field.text, &edit.text, edit.range().1));
        let Some((range, text)) = made else {
            return;
        };
        let input = match kind {
            // An input method can write a word of the file again.
            StepKind::Typing if is_over || range.is_empty() => Input::Typed,
            StepKind::Paste => Input::Pasted,
            StepKind::Deletion if text.is_empty() => Input::Deleted,
            _ => Input::Set,
        };
        let shown = text.is_empty().then(|| self.shown_deletion(range));
        let range = self.in_document(shown.flatten().unwrap_or(range));
        let made = Replacement { range, text };
        // The field has none of a selection over several blocks, so it only put in text at its caret.
        // Text that an assistive tool put in place of other text goes there.
        if self.selected.is_some() && (made.range.is_empty() || made.text.is_empty()) {
            self.replace_selected(doc, &made.text, input);
            return;
        }
        let mut range = made.range;
        // The field cannot say on which side of hidden text its caret is.
        if range.is_empty() && range.start == active.start + active.placed as u32 {
            range = ByteRange::new(active.caret, active.caret);
        }
        self.write(doc, range, &made.text, input);
    }

    /// The range of the document for `range` of the field, with all of each character that is seen in it.
    fn in_document(&self, range: ByteRange) -> ByteRange {
        let Active { start, field, .. } = &self.active;
        let range = whole_units(range, field);
        ByteRange::new(start + range.start, start + range.end)
    }

    /// What was selected in the field and what came in its place. The change of the text alone does not say it, where the new
    /// text starts as the selected text did.
    fn put_over(&self) -> Option<(ByteRange, String)> {
        let Active {
            field,
            edit,
            from,
            placed,
            ..
        } = &self.active;
        let rest = edit.text.strip_prefix(field.text.get(..*from)?)?;
        let new = rest.strip_suffix(field.text.get(*placed..)?)?;
        let over = ByteRange::new(*from as u32, *placed as u32);
        (!over.is_empty()).then(|| (over, new.to_owned()))
    }

    /// What was meant to be deleted of the field, if `gone` is only hidden text beside the caret. The keys do not come here.
    fn shown_deletion(&self, gone: ByteRange) -> Option<ByteRange> {
        let Active {
            field,
            placed,
            from,
            ..
        } = &self.active;
        // What was selected is meant as it is.
        if from != placed {
            return None;
        }
        let mut hidden = super::concealed(field).into_iter();
        hidden.find(|hidden| hidden.start <= gone.start && gone.end <= hidden.end)?;
        let is_forward = gone.start as usize >= *placed;
        let key = if is_forward {
            Key::Delete
        } else {
            Key::Backspace
        };
        let platform = KeyPlatform::current();
        Some(self.seen_beside(*placed as u32, &key.into(), is_forward, platform))
    }

    /// What of the document a key deletes that is seen before or after the caret. `None` if there is nothing, or if something is
    /// selected over several blocks, which goes instead.
    pub(super) fn next_shown(
        &self,
        ev: &KeyEvent,
        forward: bool,
        platform: KeyPlatform,
    ) -> Option<ByteRange> {
        if self.selected.is_some() {
            return None;
        }
        let caret = self.caret().checked_sub(self.active.start)?;
        let range = self.in_document(self.seen_beside(caret, ev, forward, platform));
        (!range.is_empty()).then_some(range)
    }

    /// What the key `ev` deletes of the field before or after the caret at `at`. In hidden text, Rune can take the caret to
    /// its other side, and would delete that text for a character.
    fn seen_beside(
        &self,
        at: u32,
        ev: &KeyEvent,
        forward: bool,
        platform: KeyPlatform,
    ) -> ByteRange {
        let piece = self.active.place.field_piece();
        let kind = piece.map(|piece| self.split.pieces[piece].kind);
        // All other blocks hide only what is before a line, which no key takes.
        let has_ends = matches!(kind, Some(PieceKind::Paragraph | PieceKind::Heading(_)));
        // Backspace goes past a space of the file that is not seen, but not past one that was typed. With a whole word it goes too.
        let is_typed = self.left.is_typed_space(self.active.start + at);
        let is_word = ev.key == Key::Backspace && (ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
        let takes_end = has_ends && (forward || is_typed || is_word);
        let with_ends = takes_end.then(|| with_line_ends(&self.active.field));
        let field = with_ends.as_ref().unwrap_or(&self.active.field);
        let mut hidden = super::concealed(field).into_iter();
        let around = hidden.find(|hidden| hidden.start <= at && at <= hidden.end);
        let at = around.map_or(at, |hidden| if forward { hidden.end } else { hidden.start });
        let mut edit = super::edit_of(field);
        edit.set_caret(at as usize);
        edit.key_in_on(ev, None, platform);
        let length = field.text.len().saturating_sub(edit.text.len()) as u32;
        let start = if forward {
            at
        } else {
            at.saturating_sub(length)
        };
        ByteRange::new(start, start + length)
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
            Where::Below(_) | Where::New(_) => self.first_text(text, ending, new),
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
        self.update_by(doc.text(), &made, caret, typed);
        self.kept = self.left.add(kept);
    }

    /// Follows the caret that Rune moved in the field. Returns whether it moved.
    fn follow_caret(&mut self, text: &str) -> bool {
        let is_edited = self.active.edit.text != self.active.field.text;
        if is_edited || self.active.edit.is_composing() {
            return false;
        }
        if let Some(selected) = self.selected {
            let edit = &self.active.edit;
            if edit.anchor != edit.focus {
                // Shift and a key took the end of the selection along.
                self.kept = Kept::default();
                let caret = self.place_in_field(edit.focus);
                self.select_whole(text, Selected { caret, ..selected });
                return true;
            }
            if self.caret() == self.active.caret {
                return false;
            }
            self.selected = None;
        }
        let caret = self.caret();
        let has_moved = caret != self.active.caret;
        self.active.from = self.active.edit.range().0;
        self.active.is_backward = self.active.edit.anchor > self.active.edit.focus;
        if has_moved {
            self.active.caret = caret;
            self.active.placed = self.active.edit.range().1;
            self.kept = Kept::default();
            self.see_line(text, self.same_line());
            self.see_tag(text);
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
        let range = whole_units(ByteRange::new(start as u32, end as u32), &active.field);
        ByteRange::new(active.start + range.start, active.start + range.end)
    }

    /// The Markdown of what is selected.
    pub(super) fn selected_source(&self, doc: &Document) -> String {
        let text = doc.text();
        if let Some(selected) = self.selected {
            return source_between(text, doc.ending(), &self.split, selected.range());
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

/// `field` with the spaces before its line breaks, which are hidden as in Read mode, for a key that takes one of them as any other
/// space.
fn with_line_ends(field: &Field) -> Field {
    let mut field = field.clone();
    let mut last = 0;
    for unit in &field.units {
        let (start, end) = (unit.range.start, unit.range.end);
        if unit.kind == UnitKind::Break {
            let before = &field.text[last as usize..start as usize];
            let words = last + before.trim_end_matches([' ', '\t']).len() as u32;
            for hidden in &mut field.hidden {
                if hidden.start < start && words < hidden.end {
                    hidden.end = hidden.start.max(words);
                }
            }
        }
        last = end;
    }
    field
}

#[cfg(test)]
mod backslash_tests;
#[cfg(test)]
mod beside_tests;
#[cfg(test)]
pub(super) mod tests;
