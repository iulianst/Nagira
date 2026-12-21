//! The source editor: the shown document's Markdown text in an editable field, in the monospace font.
//! Enter and paste write line breaks in the document's own style.

use rune::tok;
use rune::{ClipboardContent, El, Key, KeyEvent, Tx, edit_access_opt, text_input};

use crate::document::Document;
use crate::{State, code_font, selection_fill};

/// The key of the editor, which takes the keyboard focus when Source Edit is chosen.
pub const EDITOR_KEY: &str = "source";

/// The editor for the shown document's text.
pub fn editor(doc: &Document, t: &tok::Theme, scale: f32) -> El {
    text_input(&doc.edit, code_font(scale))
        .key(EDITOR_KEY)
        .w_full()
        .color(t.text)
        .return_inserts_newline(true)
        .reveal_caret_on_focus(true)
        .selection_color(selection_fill(t))
        .on_edit_opt(edit_access_opt(|s: &mut State| {
            s.doc.as_mut().map(|doc| &mut doc.edit)
        }))
        .on_input_key(enter_key)
        .on_input_paste(paste)
}

/// Enter inserts a line break in the document's style. Ctrl+Enter is left to the field, and an
/// input method's composition keeps Enter for itself.
fn enter_key(s: &mut State, ev: &KeyEvent, _: &mut Tx) -> bool {
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    if ev.key != Key::Enter || ev.mods.cmd || doc.edit.is_composing() {
        return false;
    }
    doc.insert_line_break();
    true
}

/// Pasted text takes the document's line-ending style.
fn paste(s: &mut State, content: &ClipboardContent, _: &mut Tx) -> bool {
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    doc.insert_text(content.text());
    true
}
