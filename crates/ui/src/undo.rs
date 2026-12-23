//! Undo and redo in both edit modes: the document's history, never the one a field keeps.

use rune::{Chord, KeyEvent, Tx};

use crate::document::undo::Way;
use crate::mode::Mode;
use crate::{State, source};

/// The shortcuts, and which way they go.
const CHORDS: [(&str, Way); 3] = [
    ("mod+z", Way::Undo),
    ("mod+y", Way::Redo),
    ("mod+shift+z", Way::Redo),
];

/// Whether the document's text has the keyboard. Its field then takes the shortcuts itself, because Rune
/// scrolls to the caret only after a key that a field took.
pub(crate) fn has_focus(s: &State, tx: &Tx) -> bool {
    s.mode == Mode::Source && tx.focused() == Some(source::EDITOR_KEY)
}

/// Handles the shortcuts of undo and redo. Returns whether `ev` is one.
pub(crate) fn take_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let is_pressed = |chord: &str| Chord::parse(chord).is_ok_and(|chord| chord.matches_tx(ev, tx));
    let pressed = CHORDS.into_iter().find(|(chord, _)| is_pressed(chord));
    let Some((_, way)) = pressed.filter(|_| s.mode != Mode::Read) else {
        return false;
    };
    travel(s, tx, way, 1);
    true
}

/// Goes up to `steps` steps in the history, and shows where the text changed.
pub(crate) fn travel(s: &mut State, tx: &mut Tx, way: Way, steps: usize) {
    let Some(doc) = s.doc.as_mut().filter(|_| s.mode == Mode::Source) else {
        return;
    };
    doc.travel(way, steps);
    tx.focus(source::EDITOR_KEY, false);
}
