//! The keys on a part that is selected, and the one that goes into a diagram.

use rune::{Chord, Key, KeyEvent, Mods, Tx};

use super::find::Side;
use crate::State;
use crate::page::Page;

/// Handles a key while a part is selected, and on a diagram Enter and the one for a new box. `is_all` and `is_far` say that it selects all, and that
/// it goes to an end of the document. `None`: there is no part, or the key goes on from its diagram.
pub(in crate::page) fn part_key(
    s: &mut State,
    ev: &KeyEvent,
    is_all: bool,
    is_far: bool,
    tx: &mut Tx,
) -> Option<bool> {
    let is_plain = ev.mods == Mods::default();
    let is_enter = ev.key == Key::Enter && is_plain && !tx.key_repeat();
    let page = s.page.as_ref()?;
    let is_here = || page.diagram_here(s.doc.as_ref()?.text());
    if is_chord("mod+enter", ev, tx) && is_here().is_some() {
        if !tx.key_repeat() {
            s.new_box(tx);
        }
        return Some(true);
    }
    if page.own_part().is_none() {
        return (is_enter && s.enter_diagram(tx)).then_some(true);
    }
    if page.is_text_open() {
        return Some(text_key(s, ev, is_all, tx));
    }
    let side = match ev.key {
        Key::Left => Some(Side::Left),
        Key::Right => Some(Side::Right),
        Key::Up => Some(Side::Up),
        Key::Down => Some(Side::Down),
        _ => None,
    };
    let is_past = is_far || matches!(ev.key, Key::Home | Key::End | Key::PageUp | Key::PageDown);
    if is_all || ev.key == Key::Escape {
        s.go_on_diagram(tx);
        return Some(true);
    }
    if is_past || ev.mods.shift && side.is_some() {
        // It goes on from the diagram, and a selection of blocks starts with that.
        s.on_page(|page, doc| page.leave_part(doc.text()));
        return None;
    }
    if matches!(ev.key, Key::Backspace | Key::Delete) {
        s.delete_part(tx);
        return Some(true);
    }
    if clipboard_key(s, ev, tx) {
        return Some(true);
    }
    if is_enter {
        s.open_text();
        return Some(true);
    }
    if let Some(side) = side {
        if is_plain {
            s.go_to_side(side, tx);
        }
        return Some(true);
    }
    if ev.key == Key::Tab {
        tab(s, ev, tx);
        return Some(true);
    }
    // On a Mac, Control with one of these letters moves the caret.
    let control = ev.control_binding_on(tx.key_platform());
    let is_motion = matches!(control, Some('a' | 'b' | 'e' | 'f' | 'n' | 'p'));
    // Any other is left to the field, where a letter takes the place of the text.
    Some(is_motion || ev.key == Key::Enter)
}

/// Tab and Shift with Tab go to the next part and the one before.
fn tab(s: &mut State, ev: &KeyEvent, tx: &mut Tx) {
    if ev.mods == Mods::default() || ev.mods == SHIFT {
        s.go_to_next_part(!ev.mods.shift, tx);
    }
}

/// Handles a key in an open text. `is_all` says that it selects all. Returns whether nothing is left to do: the field moves
/// its caret by itself, and does not leave its text.
fn text_key(s: &mut State, ev: &KeyEvent, is_all: bool, tx: &mut Tx) -> bool {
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
        Key::Enter if ev.mods == SHIFT => {
            s.break_text(tx);
            true
        }
        Key::Tab => {
            tab(s, ev, tx);
            true
        }
        Key::Escape | Key::Enter | Key::PageUp | Key::PageDown => true,
        _ => clipboard_key(s, ev, tx),
    }
}

const SHIFT: Mods = Mods {
    shift: true,
    ctrl: false,
    alt: false,
    cmd: false,
    logo: false,
};

/// Handles a key that copies or cuts. Rune would also copy blanks alone.
fn clipboard_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let cuts = ["mod+x", "shift+delete"]
        .iter()
        .any(|keys| is_chord(keys, ev, tx));
    let copies = ["mod+c", "ctrl+insert"]
        .iter()
        .any(|keys| is_chord(keys, ev, tx));
    if cuts || copies {
        s.copy_text(cuts, tx);
    }
    cuts || copies
}

fn is_chord(keys: &str, ev: &KeyEvent, tx: &Tx) -> bool {
    Chord::parse(keys).is_ok_and(|chord| chord.matches_tx(ev, tx))
}
