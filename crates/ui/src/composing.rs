//! Text that an input method composes in the document. It is not in the document until it is written, so
//! what needs the whole text waits for that.

use std::fmt;

use nagira_core::history::StepKind;
use rune::Tx;

use crate::mode::Mode;
use crate::page::Page;
use crate::{State, source};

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
    /// Whether an input method has text in the document that is not written yet.
    pub(crate) fn is_composing(&self) -> bool {
        match (&self.page, &self.doc) {
            (Some(page), _) => page.is_composing(),
            (None, Some(doc)) => self.mode == Mode::Source && doc.edit.is_composing(),
            (None, None) => false,
        }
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
}

/// Goes on with what waited for a field of the document to write its text, and gives the focus back.
pub(crate) fn focus_changed(s: &mut State, has_focus: bool, tx: &mut Tx) {
    if has_focus || s.waiting.0.is_empty() {
        return;
    }
    if s.page.is_some() {
        s.on_page(|page, doc| {
            page.recorded(doc, StepKind::Typing, Page::take_edit);
            page.take_focus();
        });
    } else if let Some(doc) = &mut s.doc {
        doc.restyle_inserted();
        doc.record(StepKind::Typing);
        tx.focus(source::EDITOR_KEY, false);
    }
    for action in std::mem::take(&mut s.waiting.0) {
        action(s, tx);
    }
}
