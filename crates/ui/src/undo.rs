//! Undo and redo in both edit modes: the document's history, never the one a field keeps.

use rune::{Chord, KeyEvent, Tx};

use crate::document::Document;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::page::Page;
use crate::{State, source};

pub(crate) mod buttons;

/// The shortcuts, and which way they go.
const CHORDS: [(&str, Way); 3] = [
    ("mod+z", Way::Undo),
    ("mod+y", Way::Redo),
    ("mod+shift+z", Way::Redo),
];

/// Whether the document's text has the keyboard. Its field then takes the shortcuts itself, because Rune
/// scrolls to the caret only after a key that a field took.
pub(crate) fn has_focus(s: &State, tx: &Tx) -> bool {
    match s.mode {
        Mode::Read => false,
        Mode::Source => tx.focused() == Some(source::EDITOR_KEY),
        Mode::Edit => s
            .page
            .as_ref()
            .is_some_and(|page| tx.focused() == Some(page.active_key().as_str())),
    }
}

/// Handles the shortcuts of undo and redo. Returns whether `ev` is one.
pub(crate) fn take_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let is_pressed = |chord: &str| Chord::parse(chord).is_ok_and(|chord| chord.matches_tx(ev, tx));
    let pressed = CHORDS.into_iter().find(|(chord, _)| is_pressed(chord));
    let Some((_, way)) = pressed.filter(|_| s.mode != Mode::Read) else {
        return false;
    };
    go(s, tx, way);
    true
}

/// Whether the history has a step that way.
fn has_step(s: &State, way: Way) -> bool {
    let has_recorded = s
        .doc
        .as_ref()
        .is_some_and(|doc| !doc.recent(way, 1).is_empty());
    // A press writes the text being composed first.
    has_recorded || way == Way::Undo && s.is_composing()
}

/// Whether [`go`] does anything.
pub(crate) fn can_go(s: &State, way: Way) -> bool {
    let has_open_row = s.page.as_ref().is_some_and(Page::has_open_row);
    let has_blanks = |(page, doc): (&Page, &Document)| page.has_blanks(doc.text());
    let has_blanks = s.page.as_ref().zip(s.doc.as_ref()).is_some_and(has_blanks);
    let has_waiting = has_blanks || s.page.as_ref().is_some_and(Page::has_waiting);
    has_step(s, way) || way == Way::Undo && (has_open_row || has_waiting)
}

/// Goes one step in the history. In a row that is not written yet, an undo only closes it.
pub(crate) fn go(s: &mut State, tx: &mut Tx, way: Way) {
    // Text being composed is a step of its own, which this one takes back.
    let is_composing = s.is_composing();
    let mut before = None;
    if let Some(doc) = s.doc.as_mut() {
        doc.end_run();
        before = (is_composing && way == Way::Undo).then(|| doc.earlier().to_owned());
    }
    s.when_written(tx, move |s, tx| {
        // It can be what was there already. Then ending it is all there is to take back.
        if before.is_some() && before.as_deref() == s.doc.as_ref().map(Document::earlier) {
            show_caret(s, tx);
            return;
        }
        let is_closed = way == Way::Undo
            && s.on_page(|page, doc| {
                page.drop_waiting() || page.drop_blanks(doc.text()) || page.close_row(doc.text())
            })
            .unwrap_or(false);
        if is_closed {
            show_caret(s, tx);
        } else {
            travel(s, tx, way, 1);
        }
    });
}

/// Goes up to `steps` steps in the history, and shows where the text changed.
pub(crate) fn travel(s: &mut State, tx: &mut Tx, way: Way, steps: usize) {
    let Some(doc) = &mut s.doc else {
        return;
    };
    let last = s.page.as_ref().and_then(|page| page.last_part(doc.text()));
    if let Some((made, stop)) = doc.travel(way, steps)
        && let Some(page) = &mut s.page
    {
        page.restore(doc.text(), &made, stop, last.as_ref());
        s.take_drawings();
    }
    show_caret(s, tx);
    // Text typed is there at once, and so is text that comes back or goes.
    tx.instant();
}

/// Gives the keyboard to the text, and scrolls to the caret.
pub(crate) fn show_caret(s: &mut State, tx: &mut Tx) {
    if let Some(page) = &mut s.page {
        page.take_focus();
        if page.await_part() {
            s.reveal_part(tx);
            return;
        }
        // The field takes its key along to another block, so that key does not tell where it is now.
        tx.scroll_into_view(s.caret_row_key());
    } else {
        tx.focus(source::EDITOR_KEY, false);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod random_tests;
