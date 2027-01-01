//! Line breaks, copy, cut and paste in the text of a part.

use nagira_core::history::StepKind;
use nagira_core::newline::{LineEnding, normalize};
use nagira_markdown::flowchart::Refused;
use rune::Tx;

use crate::State;
use crate::diagrams::LIMITS;
use crate::document::Document;
use crate::page::Page;
use crate::page::replaced::copy;

impl State {
    /// Shift and Enter in the open text of a part.
    pub(super) fn break_text(&mut self, tx: &mut Tx) {
        self.on_page(|page, doc| {
            page.recorded(doc, StepKind::LineBreak, |page, doc| {
                page.put_in_text(doc, "\n", StepKind::LineBreak);
            });
        });
        self.tell_refused_text(tx);
    }

    /// Copies what is selected in the text of a part, and `cuts` it.
    pub(super) fn copy_text(&mut self, cuts: bool, tx: &mut Tx) {
        copy(self, tx);
        if cuts {
            self.on_page(|page, doc| page.recorded(doc, StepKind::Cut, Page::delete_selected));
            self.tell_refused_text(tx);
        }
    }
}

impl Page {
    /// What is selected in the text of a part, which is all of it until that is open. Nothing of a text that is only blanks.
    pub(in crate::page) fn selected_in_text(&self) -> &str {
        let edit = &self.active.edit;
        let (from, to) = if self.is_text_open() {
            edit.range()
        } else {
            (0, edit.text.len())
        };
        if edit.text.trim().is_empty() {
            return "";
        }
        &edit.text[from..to]
    }

    /// Deletes what is selected in the text of a part, which is all of it until that is open.
    pub(in crate::page) fn cut_text(&mut self, doc: &mut Document) {
        if !self.is_text_open() {
            self.select_text();
        }
        self.put_in_text(doc, "", StepKind::Cut);
        if !self.is_text_open() {
            self.rest_text();
        }
    }

    /// Puts `new` in place of what is selected in the field of a part, and that into the chart.
    pub(in crate::page) fn put_in_text(&mut self, doc: &mut Document, new: &str, kind: StepKind) {
        let Some(own) = self.own_part() else {
            return;
        };
        let edit = &mut self.active.edit;
        let (from, to) = edit.range();
        let new = normalize(new, LineEnding::Lf);
        let text = [&edit.text[..from], &*new, &edit.text[to..]].concat();
        if text == self.active.field.text {
            if !new.is_empty() {
                self.open_text(doc, Some(from + new.len()));
            }
            return;
        }
        edit.replace_text(text);
        edit.set_selection(from + new.len(), from + new.len());
        self.take_text(doc, own, kind);
    }

    /// Whether a text from the clipboard is so long that no flowchart can have it. It is refused then.
    pub(in crate::page) fn is_paste_refused(&mut self, doc: &Document, new: &str) -> bool {
        let own = self.own_part();
        if own.is_none_or(|own| self.text_of_part(doc.text(), own).is_none()) {
            return false;
        }
        // Whether it fits into the code is seen with the edit, which knows what goes.
        let is_long = new.len() > LIMITS.bytes || new.lines().any(|line| line.len() > LIMITS.line);
        if is_long {
            self.refuse_text(Refused::TooLarge);
        }
        is_long
    }
}
