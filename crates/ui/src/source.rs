//! The source editor: the shown document's Markdown text in an editable field, in the monospace font.
//! Enter and paste write line breaks in the document's own style, and the edits Rune would write
//! as bare line feeds are turned off.

use nagira_core::history::StepKind;
use rune::tok;
use rune::{
    ClipboardContent, El, InputCause, Key, KeyEvent, KeyPlatform, Tx, edit_access_opt, text_input,
};

use crate::composing::{focus_changed, window_key};
use crate::document::Document;
use crate::links::{hear_presses, is_rest_of_click};
use crate::{State, code_font, selection_fill, undo};

/// The key of the editor, which takes the keyboard focus when Source Edit is chosen.
pub const EDITOR_KEY: &str = "source";

/// The editor for the shown document's text.
pub fn editor(doc: &Document, t: &tok::Theme, scale: f32) -> El {
    let field = text_input(&doc.edit, code_font(scale));
    // The rest of a double click on what led here would take the caret elsewhere. Rune drags no selection in a field that
    // is asked about each press, and there is none right after that.
    let field = if doc.edit.anchor == doc.edit.focus {
        field.on_input_press(|s: &mut State, _, tx| is_rest_of_click(s, tx))
    } else {
        field
    };
    hear_presses(field)
        .key(EDITOR_KEY)
        .w_full()
        .color(t.text)
        .return_inserts_newline(true)
        .reveal_caret_on_focus(true)
        .selection_color(selection_fill(t))
        .on_edit_opt(edit_access_opt(|s: &mut State| {
            s.doc.as_mut().map(|doc| &mut doc.edit)
        }))
        .on_input_key(|s: &mut State, ev, tx| {
            undo::take_key(s, ev, tx) || window_key(s, ev, tx) || enter_key(s, ev)
        })
        .on_input_paste(paste)
        .on_focus_change(focus_changed)
        .on_input_change(take_edit)
        .on_input_selection(|s: &mut State, _: &mut Tx| {
            if let Some(doc) = &mut s.doc {
                doc.see_selection();
            }
        })
}

/// Enter inserts a line break in the document's style. Ctrl+Enter is left to the field, and an
/// input method's composition keeps Enter for itself.
fn enter_key(s: &mut State, ev: &KeyEvent) -> bool {
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    if ev.key != Key::Enter || ev.mods.cmd || doc.edit.is_composing() {
        return false;
    }
    doc.insert_line_break();
    true
}

/// Records an edit Rune made by itself, with its line breaks in the document's style. Rune drops the
/// `\r` of every break in dropped text, and writes a bare line feed for one typed by an input method
/// or by a key binding of the system's. Text an assistive tool sets loses the `\r`s of the whole
/// document.
fn take_edit(s: &mut State, tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut() else {
        return;
    };
    let cause = tx.input_cause();
    match cause {
        Some(InputCause::Drop) => {
            doc.repair_drop();
            return;
        }
        Some(
            InputCause::Typed | InputCause::LineBreak | InputCause::ImeCommit | InputCause::Paste,
        ) => doc.restyle_inserted(),
        // Deletion keeps the file's own bytes. Rune's own history is empty.
        Some(InputCause::Undo | InputCause::Redo | InputCause::Delete | InputCause::Cut) => {}
        // Text set by an assistive tool, a spelling suggestion, and anything Rune adds later.
        _ => doc.restyle_replaced(),
    }
    doc.record(step_of(cause));
}

/// The step that an edit Rune made by itself is.
pub(crate) const fn step_of(cause: Option<InputCause>) -> StepKind {
    match cause {
        Some(InputCause::Typed | InputCause::ImeCommit) => StepKind::Typing,
        Some(InputCause::LineBreak) => StepKind::LineBreak,
        Some(InputCause::Delete) => StepKind::Deletion,
        Some(InputCause::Cut) => StepKind::Cut,
        Some(InputCause::Paste) => StepKind::Paste,
        _ => StepKind::Other,
    }
}

/// Handles the keys Rune's field would not handle as this editor must, before the field sees
/// them: Tab types a tab (Shift+Tab still moves the focus), and the macOS bindings that write a
/// line break themselves write the document's. Returns whether the key was taken.
pub fn editor_key(s: &mut State, ev: &KeyEvent, tx: &Tx) -> bool {
    if tx.focused() != Some(EDITOR_KEY) {
        return false;
    }
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    if doc.edit.is_composing() {
        return false;
    }
    if ev.key == Key::Tab && ev.mods == rune::Mods::default() {
        doc.insert_tab();
        return true;
    }
    match control_binding(ev, tx.key_platform()) {
        // Ctrl+O opens a line: the break goes after the caret.
        Some('o') => {
            doc.open_line();
            true
        }
        // Ctrl+Y puts back killed text, which Rune strips of its `\r`, so a file with CRLF goes
        // without.
        Some('y') => doc.has_crlf(),
        _ => false,
    }
}

/// The Emacs-style control binding `ev` is, which only macOS fields have.
fn control_binding(ev: &KeyEvent, platform: KeyPlatform) -> Option<char> {
    (platform == KeyPlatform::Mac)
        .then(|| ev.control_binding_on(platform))
        .flatten()
}

/// Pasted text takes the document's line-ending style.
fn paste(s: &mut State, content: &ClipboardContent, _: &mut Tx) -> bool {
    let Some(doc) = s.doc.as_mut() else {
        return false;
    };
    // An image or a file holds no text: the field ignores it, and the selection stays.
    if !content.has_plain() {
        return false;
    }
    doc.paste(content.text());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn control_bindings_are_read_on_macos_only() {
        let ev = KeyEvent {
            key: Key::Text("o".into()),
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        };
        assert_eq!(control_binding(&ev, KeyPlatform::Windows), None);
        assert_eq!(control_binding(&ev, KeyPlatform::Linux), None);
    }
}
