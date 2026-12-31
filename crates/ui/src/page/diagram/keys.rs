//! The keys on a part that is selected.

use rune::{Key, KeyEvent, Tx};

use crate::State;

/// Handles a key while a part is selected. `deletes` and `is_all` say that it deletes or cuts, and that it selects all.
/// `None`: there is no part, or the key goes on from its diagram.
pub(in crate::page) fn part_key(
    s: &mut State,
    ev: &KeyEvent,
    deletes: bool,
    is_all: bool,
    tx: &mut Tx,
) -> Option<bool> {
    s.page.as_ref()?.own_part()?;
    let is_motion = matches!(
        ev.key,
        Key::Left
            | Key::Right
            | Key::Up
            | Key::Down
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
    );
    if is_all || ev.key == Key::Escape {
        s.on_page(|page, doc| page.leave_part(doc.text()));
        return Some(true);
    }
    if ev.mods.shift && is_motion {
        // The selection is of blocks, and starts with the diagram.
        s.on_page(|page, doc| page.leave_part(doc.text()));
        return None;
    }
    if matches!(ev.key, Key::Backspace | Key::Delete) {
        s.delete_part(tx);
        return Some(true);
    }
    // These do nothing. Any other is left to the field, which is empty and gives nothing to the document.
    Some(is_motion || deletes || matches!(ev.key, Key::Enter | Key::Tab))
}
