//! The keys on a part that is selected.

use rune::{Chord, Key, KeyEvent, Mods, Tx};

use crate::State;
use crate::page::Page;

/// Handles a key while a part is selected. `deletes` and `is_all` say that it deletes or cuts, and that it selects all.
/// `None`: there is no part, or the key goes on from its diagram.
pub(in crate::page) fn part_key(
    s: &mut State,
    ev: &KeyEvent,
    deletes: bool,
    is_all: bool,
    tx: &mut Tx,
) -> Option<bool> {
    let page = s.page.as_ref()?;
    page.own_part()?;
    if page.is_text_open() {
        return Some(text_key(s, ev, is_all, tx));
    }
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
    if ev.key == Key::Enter && ev.mods == Mods::default() && !tx.key_repeat() {
        s.open_text();
        return Some(true);
    }
    // On a Mac, Control with one of these letters moves the caret too.
    let control = ev.control_binding_on(tx.key_platform());
    let is_motion = is_motion || matches!(control, Some('a' | 'b' | 'e' | 'f' | 'n' | 'p'));
    // These do nothing, and neither do those that copy and cut. Any other is left to the field, where a letter takes the
    // place of the text.
    let is_copy = COPY.iter().any(|keys| is_chord(keys, ev, tx));
    Some(is_motion || deletes || is_copy || matches!(ev.key, Key::Enter | Key::Tab))
}

/// Handles a key in an open text. `is_all` says that it selects all. Returns whether nothing is left to do: the field moves
/// its caret by itself, and does not leave its text.
fn text_key(s: &mut State, ev: &KeyEvent, is_all: bool, tx: &Tx) -> bool {
    match ev.key {
        _ if is_all => {
            s.on_page(|page, doc| {
                page.select_text();
                doc.end_run();
            });
            true
        }
        Key::Enter if ev.mods == Mods::default() && tx.key_repeat() => true,
        Key::Escape | Key::Enter if ev.mods == Mods::default() => {
            s.on_page(Page::close_text);
            true
        }
        Key::Escape | Key::Enter | Key::Tab | Key::PageUp | Key::PageDown => true,
        _ => COPY.iter().any(|keys| is_chord(keys, ev, tx)),
    }
}

/// What copies and cuts. A part takes neither yet.
const COPY: [&str; 4] = ["mod+c", "mod+x", "ctrl+insert", "shift+delete"];

fn is_chord(keys: &str, ev: &KeyEvent, tx: &Tx) -> bool {
    Chord::parse(keys).is_ok_and(|chord| chord.matches_tx(ev, tx))
}
