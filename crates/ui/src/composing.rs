//! Text that an input method composes in the document. It is not in the document until it is written, so
//! what needs the whole text waits for that.

use std::fmt;

use nagira_core::history::StepKind;
use rune::{KeyEvent, Tx};

use crate::mode::Mode;
use crate::{State, source, undo};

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
            self.leave_first(tx, then);
        } else {
            then(self, tx);
        }
    }

    /// Does `then` with the focus taken from the text and given back, or now if the text does not have it.
    /// Rune scrolls to the caret only when the focus comes to its field, or for a key the field took.
    pub(crate) fn on_return(
        &mut self,
        tx: &mut Tx,
        then: impl FnOnce(&mut State, &mut Tx) + Send + 'static,
    ) {
        if self.is_composing() || undo::has_focus(self, tx) {
            self.leave_first(tx, then);
        } else {
            then(self, tx);
        }
    }

    fn leave_first(
        &mut self,
        tx: &mut Tx,
        then: impl FnOnce(&mut State, &mut Tx) + Send + 'static,
    ) {
        self.waiting.0.push(Box::new(then));
        let Some(page) = &self.page else {
            tx.blur();
            return;
        };
        // A field scrolled out of view is not built. Then nobody hears that it lost the focus, and what
        // waits would be done after a later edit.
        tx.text_line(page.active_key(), 0, |s: &mut Self, line, tx| {
            tx.blur();
            if line.is_none() {
                s.on_page(|page, _| page.finish_composition());
                focus_changed(s, false, tx);
                // The blur comes after what was done, and takes the focus that it asked for.
                if let Some(page) = &s.page {
                    tx.focus(page.active_key(), false);
                }
            }
        });
    }
}

/// Handles the window's shortcuts in the field with the text being composed, because Rune keeps them from
/// the app then. Returns whether the key is one.
pub(crate) fn window_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.is_composing() && crate::key(s, ev, tx)
}

/// Goes on with what waited for a field of the document to write its text, and gives the focus back.
pub(crate) fn focus_changed(s: &mut State, has_focus: bool, tx: &mut Tx) {
    if has_focus || s.waiting.0.is_empty() {
        return;
    }
    if s.page.is_some() {
        s.on_page(|page, doc| {
            let kind = StepKind::Typing;
            page.recorded(doc, kind, |page, doc| page.take_edit(doc, kind));
            page.take_focus();
        });
    } else if s.doc.is_some() {
        // Rune has reported the text that it wrote, so there is no edit to take here.
        tx.focus(source::EDITOR_KEY, false);
    }
    for action in std::mem::take(&mut s.waiting.0) {
        action(s, tx);
    }
}
