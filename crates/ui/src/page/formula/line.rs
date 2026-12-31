//! The panel of an open formula: a field with its TeX.

use nagira_i18n::Message;
use rune::tok::Theme;
use rune::{El, ScrollSpec, TextStyle, col, edit_access_opt, el, text, text_input};

use super::Open;
use crate::State;
use crate::page::Page;
use crate::page::input::with_input;
use crate::style::{BORDER_WIDTH, code_font, line_height, selection_fill, toolbar_font};

/// How wide the field is, in points.
const WIDTH: f32 = 480.0;

/// How many lines of the TeX show before they scroll.
const MOST_LINES: f32 = 8.0;

/// Space around the text of the field, and around the field, in points.
const PAD: f32 = 6.0;

/// What the panel shows while a formula is open.
pub(super) fn tex_line(s: &State, t: &Theme) -> El {
    let Some(open) = s.page.as_ref().and_then(|page| page.open.as_ref()) else {
        return el();
    };
    let style = code_font(s.font_scale());
    let field = field(s, open, style)
        .w_full()
        .color(t.text)
        .selection_color(selection_fill(t))
        .drag_selection(true);
    let lines = el()
        .w_full()
        .max_h(MOST_LINES * line_height(style.size) + 2.0 * PAD)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(PAD)
        .py(PAD)
        .fill(t.bg)
        .border(BORDER_WIDTH, t.separator)
        .child(field);
    let failed = s.formulas.has_own_failed();
    let failed = failed.then_some(Message::FormulaFailed);
    let note = open
        .note
        .or(failed)
        .map(|note| note_el(s.localizer.text(note), t));
    col()
        .w(WIDTH)
        .max_w_full()
        .px(PAD)
        .py(PAD)
        .gap(PAD)
        .child(lines)
        .children(note)
}

/// What the panel shows while the caret is in the drawing and an edit was refused.
pub(super) fn note(s: &State, t: &Theme) -> El {
    let note = s.page.as_ref().and_then(Page::formula_note);
    let note = note.map(|note| note_el(s.localizer.text(note), t));
    el().px(PAD).py(PAD).children(note)
}

/// The panel with only this note in it.
pub(in crate::page) fn note_in_panel(note: String, t: &Theme) -> El {
    el().px(PAD).py(PAD).child(note_el(note, t))
}

fn note_el(note: String, t: &Theme) -> El {
    text(note)
        .font(toolbar_font())
        .color(t.text_secondary)
        .wrap()
}

/// The field with the TeX of the open formula.
pub(super) fn field(s: &State, open: &Open, style: TextStyle) -> El {
    let field = text_input(&open.edit, style)
        .key(open.key())
        .label(s.localizer.text(Message::Formula))
        .on_edit_opt(edit_access_opt(|s: &mut State| {
            let page = s.page.as_mut()?;
            page.follow_composition(s.doc.as_mut()?);
            Some(&mut page.open.as_mut()?.edit)
        }));
    // The page answers the mouse for its own fields only.
    with_input(field)
}
