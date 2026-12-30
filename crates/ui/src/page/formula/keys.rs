//! The keys in the field of an open formula that lead out of it, or that write a line break. The field does the others.

use nagira_core::history::StepKind;
use rune::{Key, KeyEvent, Tx};

use super::super::vertical::find_caret;
use super::draw_keys::drawing_key;
use crate::State;

/// Handles a key before the field does. Returns whether it was taken.
pub(in crate::page) fn formula_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.is_composing() {
        return false;
    }
    let Some(open) = s.page.as_ref().and_then(|page| page.open.as_ref()) else {
        return false;
    };
    if open.drawing().is_some() {
        return drawing_key(s, ev, tx);
    }
    let mods = ev.mods;
    let has_command = mods.cmd || mods.ctrl || mods.alt;
    let is_plain = !has_command && !mods.shift;
    let selected = open.selection();
    let is_at_start = selected == (0..0);
    let is_empty = is_at_start && open.edit.text.trim().is_empty();
    let is_at_end = selected == (open.edit.text.len()..open.edit.text.len());
    let key = open.key();
    match ev.key {
        Key::Escape => close(s, tx, true),
        Key::Enter if has_command => {}
        Key::Enter => {
            let is_break = s.page.as_ref().zip(s.doc.as_ref());
            if is_break.is_some_and(|(page, doc)| page.has_tex_lines(doc.text())) {
                s.on_page(|page, doc| {
                    page.recorded(doc, StepKind::LineBreak, |page, doc| {
                        page.replace_tex(doc, "\n");
                    });
                });
            } else if !tx.key_repeat() {
                // The next one would be a line break in the text.
                close(s, tx, true);
            }
        }
        // It never leaves the page.
        Key::Tab | Key::PageUp | Key::PageDown => {}
        Key::Left if is_plain && is_at_start => close(s, tx, false),
        Key::Right if is_plain && is_at_end => close(s, tx, true),
        // Held down, it would go on in the text.
        Key::Backspace if is_empty => {
            if !tx.key_repeat() {
                close(s, tx, true);
            }
        }
        Key::Up | Key::Down if is_plain => {
            let is_up = ev.key == Key::Up;
            if tx.input_at_visual_edge(&key, is_up) != Some(true) {
                return false;
            }
            close(s, tx, !is_up);
            if let Some(page) = &s.page {
                find_caret(tx, page.active_target(), ev.clone());
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn close(s: &mut State, tx: &mut Tx, forward: bool) {
    s.on_page(|page, doc| page.close_formula(doc.text(), forward));
    s.reveal_page_caret(tx);
}
