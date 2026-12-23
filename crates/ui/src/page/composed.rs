//! Text that an input method composes over a selection of several blocks. The selection goes when the
//! composition starts, and both are one step of the history.

use nagira_core::history::StepKind;
use rune::Ime;

use super::Page;
use crate::document::Document;

impl Page {
    /// Follows a composition that Rune started or ended in the field. Rune reports neither, so this is
    /// called when it asks for the field.
    pub(super) fn follow_composition(&mut self, doc: &mut Document) {
        if self.is_composing() {
            self.mouse.follow_composition();
            if self.selected.is_some() {
                self.delete_for_composition(doc);
            }
        } else if self.before_composing.is_some() && self.active.edit.text == self.active.field.text
        {
            // Without text to take over, the composition was cancelled.
            self.recorded(doc, StepKind::Deletion, |_, _| ());
        }
    }

    /// Deletes what is selected, and lets the composition go on at the caret. The history gets the deletion
    /// with the text that comes of it.
    fn delete_for_composition(&mut self, doc: &mut Document) {
        let edit = &self.active.edit;
        let composed = edit
            .preedit()
            .map(|(text, cursor)| Ime::Preedit(text.to_owned(), cursor, edit.preedit_clauses()));
        self.before_composing = Some(self.stop());
        self.delete_selected(doc);
        self.selected = None;
        // The field is a new one, and the input method does not know.
        if let Some(composed) = composed {
            self.active.edit.ime(&composed);
        }
    }
}

#[cfg(test)]
mod tests;
