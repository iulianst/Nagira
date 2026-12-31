//! Text that an input method composes over a selection of several blocks, or on a drawn block. The selection goes when
//! the composition starts, and both are one step of the history. On a drawn block, the text shows in a row below it.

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
            if self.is_formula_open() {
                // Its field stays where it is.
            } else if self.selected.is_some() {
                self.move_composition(|page| {
                    page.clear_selected(doc);
                    page.selected = None;
                });
            } else if let Some(block) = self.own_drawn() {
                self.move_composition(|page| page.go_below(doc.text(), block));
            } else if self.own_part().is_some() {
                // A part takes no text yet.
                self.active
                    .edit
                    .ime(&Ime::Preedit(String::new(), None, Vec::new()));
            }
        } else if self.before_composing.is_some() && self.active.edit.text == self.active.field.text
        {
            // Without text to take over, the composition was cancelled.
            self.recorded(doc, StepKind::Deletion, |_, _| ());
        }
    }

    /// Lets the composition go on where `go` puts the caret. The history gets what that changes with the text that comes
    /// of it.
    fn move_composition(&mut self, go: impl FnOnce(&mut Self)) {
        let edit = &self.active.edit;
        let composed = edit
            .preedit()
            .map(|(text, cursor)| Ime::Preedit(text.to_owned(), cursor, edit.preedit_clauses()));
        self.before_composing = Some(self.stop());
        go(self);
        // The field is a new one, and the input method does not know.
        if let Some(composed) = composed {
            self.active.edit.ime(&composed);
        }
    }
}

#[cfg(test)]
mod tests;
