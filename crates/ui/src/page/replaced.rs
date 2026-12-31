//! What the keys do with a selection over several blocks, and with a drawn block that has the caret.

use nagira_core::ByteRange;
use nagira_core::history::StepKind;
use nagira_markdown::edit::{
    Edited, Kept, Shifted, delete_between, indent_between, unindent_between,
};
use rune::{Chord, Key, KeyEvent, Tx};

use super::Page;
use super::input::Input;
use super::keys::Press;
use super::selected::Selected;
use crate::State;
use crate::document::Document;

/// Handles a key that copies or deletes a selection over several blocks, or the drawn block with the caret. The field
/// has none of it selected, so Rune does not do it. Returns whether the key was one.
pub(super) fn edit_selection(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let is = |keys: &str| Chord::parse(keys).is_ok_and(|chord| chord.matches_tx(ev, tx));
    if is("mod+c") || is("ctrl+insert") {
        copy(s, tx);
        return true;
    }
    let kind = if is("mod+x") {
        StepKind::Cut
    } else if matches!(ev.key, Key::Backspace | Key::Delete) {
        StepKind::Deletion
    } else {
        return false;
    };
    if kind == StepKind::Cut {
        copy(s, tx);
    }
    s.on_page(|page, doc| {
        let kind = match kind {
            StepKind::Deletion if page.own_diagram(doc.text()).is_some() => StepKind::DeleteDiagram,
            kind => kind,
        };
        page.is_press_spent = page.takes_drawn(doc.text());
        page.recorded(doc, kind, Page::delete_selected);
        if page.is_press_spent {
            // The next press deletes something else, which is a step of its own.
            doc.end_run();
        }
    });
    // The caret can be in the same field as before, and that out of view.
    s.reveal_page_caret(tx);
    true
}

/// Copies what is selected.
pub(super) fn copy(s: &mut State, tx: &mut Tx) {
    let text = s.on_page(|page, doc| page.selected_source(doc));
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        tx.copy(text);
    }
}

impl Page {
    /// Deletes what is selected, in one block or over several.
    pub(super) fn delete_selected(&mut self, doc: &mut Document) {
        if self.is_formula_open() {
            self.replace_tex(doc, "");
            return;
        }
        if self.own_part().is_some() {
            self.put_in_text(doc, "", StepKind::Cut);
            return;
        }
        if self.selected.is_none() && self.own_drawn().is_none() {
            self.write(doc, self.selection(), "", Input::Set);
            return;
        }
        let deletion = self.deletion(doc);
        self.make(doc, deletion);
    }

    /// Puts `new` in place of what is selected, or at the caret, as [`Page::write`] does.
    pub(super) fn replace_selected(&mut self, doc: &mut Document, new: &str, input: Input) {
        if self.own_part().is_some() {
            // An empty clipboard has nothing to put there.
            if !new.is_empty() {
                self.put_in_text(doc, new, StepKind::Paste);
            }
            return;
        }
        let is_across = self.selected.is_some();
        self.clear_selected(doc);
        // Also where there was nothing to delete, so that no text typed is lost.
        if is_across {
            self.put(doc, self.selection(), new, input);
        } else {
            self.write(doc, self.selection(), new, input);
        }
    }

    /// Deletes what is selected over several blocks, for what comes in its place at the caret.
    pub(super) fn clear_selected(&mut self, doc: &mut Document) {
        let Some(selected) = self.selected else {
            return;
        };
        let deletion = self.deletion(doc);
        if deletion.is_none() {
            // The caret can still be where it was before, far from what is selected.
            self.set_caret(doc.text(), selected.range().start);
        } else {
            self.make(doc, deletion);
        }
    }

    /// The edit that deletes what is selected.
    pub(super) fn deletion(&self, doc: &Document) -> Option<Edited> {
        let (text, ending) = (doc.text(), doc.ending());
        let whole = self.selected.map(Selected::range);
        match whole.or_else(|| self.own_bounds(text)) {
            Some(range) => delete_between(text, ending, &self.split, range),
            None => self.edited(text, ending, self.selection(), ""),
        }
    }

    /// Moves the items in `selected` one level in or out. They stay selected.
    pub(super) fn shift_selected(&mut self, doc: &mut Document, selected: Selected, press: Press) {
        let is_out = press == Press::Unindent;
        let shift = if is_out {
            unindent_between
        } else {
            indent_between
        };
        let shifted = shift(doc.text(), doc.ending(), &self.split, selected.range());
        let Some(Shifted { edited, range }) = shifted else {
            return;
        };
        let end = edited.caret;
        let edited = if is_out {
            self.without_blank_above(doc.text(), edited)
        } else {
            edited
        };
        let (deleted, blank) = (end - edited.caret, edited.made.range.start);
        // An end of the selection can be above the blank line that goes.
        let moved = |at: u32| if at > blank { at - deleted } else { at };
        let range = ByteRange::new(moved(range.start), moved(range.end));
        // The caret stays in its block, so that the page does not scroll. No block comes or goes.
        let place = self.active.place;
        self.make(doc, Some(edited));
        self.go_back_to(doc.text(), place);
        let is_backward = selected.caret < selected.anchor;
        let selected = Selected {
            anchor: if is_backward { range.end } else { range.start },
            caret: if is_backward { range.start } else { range.end },
        };
        self.select_whole(doc.text(), selected);
    }

    /// `edited`, without the blank line that an edit put above the first item it moves.
    fn without_blank_above(&self, text: &str, edited: Edited) -> Edited {
        let start = edited.made.range.start;
        let pieces = &self.split.pieces;
        let first = pieces.partition_point(|piece| piece.range.end <= start);
        let kept = Kept {
            blank: self.left.blank_above(text, &self.split, first),
            ..Kept::default()
        };
        edited.without_blank(text, &kept)
    }
}

#[cfg(test)]
pub(super) mod tests;
