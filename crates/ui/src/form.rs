//! The small form over the page of Edit mode, with the text and the address of a link.

use nagira_i18n::Message;
use rune::clipboard::ClipboardContent;
use rune::tok::{self, type_};
use rune::{El, TextEdit, Tx, col, edit_access_opt, el, row, text, text_input};

use crate::commands::Command;
use crate::dialog::{Dialog, card, styled};
use crate::page::Page;
use crate::style::{BORDER_WIDTH, CHOICE_GAP, PANEL_RADIUS, choice, scrim, selection_fill};
use crate::{State, close_dialog};

/// Space around the text of a field, in points.
const FIELD_PAD_X: f32 = 8.0;
const FIELD_PAD_Y: f32 = 6.0;
/// Space between a field and its name, in points.
const FIELD_GAP: f32 = 4.0;

/// A form that is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// Whether the link is there already.
    is_link: bool,
    fields: Vec<Input>,
    /// Whether Markdown had no form for what was filled in.
    is_refused: bool,
}

/// A field of a form.
#[derive(Clone, Debug, PartialEq)]
struct Input {
    name: Message,
    edit: TextEdit,
    /// What it had at first.
    before: String,
    can_change: bool,
}

impl Input {
    /// A field with `value`, all of it selected.
    fn new(name: Message, value: String) -> Self {
        let mut edit = TextEdit::new(value.as_str());
        edit.set_selection(0, value.len());
        Self {
            name,
            edit,
            before: value,
            can_change: true,
        }
    }
}

impl Form {
    /// The form of the link that is selected or can be there.
    pub(crate) fn for_link(page: &Page, text: &str) -> Option<Self> {
        let link = page.link(text)?;
        let mut address = Input::new(Message::LinkAddress, link.address);
        address.can_change = link.has_own_address;
        Some(Self {
            is_link: link.is_link,
            fields: vec![Input::new(Message::LinkText, link.text), address],
            is_refused: false,
        })
    }

    const fn title(&self) -> Message {
        if self.is_link {
            Message::EditLink
        } else {
            Message::Link
        }
    }

    /// The field to fill in first: the last one that can change, unless one before it is empty.
    fn first(&self) -> usize {
        let is_empty = |input: &Input| input.can_change && input.edit.text.is_empty();
        let empty = self.fields.iter().position(is_empty);
        let last = self.fields.iter().rposition(|input| input.can_change);
        empty.or(last).unwrap_or_default()
    }

    /// Whether there is nothing to write: nothing was changed, or a new link has no address.
    fn is_idle(&self) -> bool {
        if self.is_link {
            let is_same = |input: &Input| input.edit.text == input.before;
            return self.fields.iter().all(is_same);
        }
        let address = self.fields.last();
        address.is_some_and(|address| address.edit.text.trim().is_empty())
    }
}

fn field_key(index: usize) -> String {
    format!("form-field-{index}")
}

/// Gives the keyboard to the first field of `form`.
pub(crate) fn focus(form: &Form, tx: &mut Tx) {
    tx.focus(field_key(form.first()), false);
}

/// Writes what was filled in, and closes the form. It stays open when Markdown has no form for that.
fn apply(s: &mut State, tx: &mut Tx) {
    let Some(Dialog::Form(form)) = &s.dialog else {
        return;
    };
    let values: Vec<String> = form
        .fields
        .iter()
        .map(|input| input.edit.text.clone())
        .collect();
    let is_done = form.is_idle()
        || s.on_page(|page, doc| {
            let [label, address] = values.as_slice() else {
                return true;
            };
            page.recorded(doc, Command::Link.step(), |page, doc| {
                page.set_link(doc, label, address)
            })
        })
        .unwrap_or(true);
    if is_done {
        close_dialog(s);
        s.reveal_page_caret(tx);
    } else if let Some(Dialog::Form(form)) = &mut s.dialog {
        form.is_refused = true;
    }
}

/// Pastes an address that is broken over several lines in one piece. Rune would put a space for each break, which ends up
/// in the link. Returns whether it was one.
fn paste_address(s: &mut State, index: usize, content: &ClipboardContent) -> bool {
    let is_break = |sign: char| matches!(sign, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let Some(Dialog::Form(form)) = &mut s.dialog else {
        return false;
    };
    let input = form.fields.get_mut(index);
    let Some(input) = input.filter(|input| input.can_change) else {
        return false;
    };
    if !content.has_plain() || !content.text().contains(is_break) {
        return false;
    }
    input.edit.paste(&content.text().replace(is_break, ""));
    form.is_refused = false;
    true
}

/// The form over the window: its fields and buttons on a card. The card is modal, so Escape closes it and the keys of
/// the document do nothing.
pub(crate) fn scrim_of(s: &State, form: &Form, t: &tok::Theme, link: rune::Color) -> El {
    let title = s.localizer.text(form.title());
    let fields = form.fields.iter().enumerate();
    let fields = fields.map(|(index, input)| field(s, input, index, t));
    let note = |message| {
        text(s.localizer.text(message))
            .font(type_::LABEL)
            .color(t.text_secondary)
            .wrap()
    };
    let is_fixed = form.fields.iter().any(|input| !input.can_change);
    let button = |key: &str, message, is_default| {
        choice(
            key.to_owned(),
            s.localizer.text(message),
            is_default,
            link,
            t,
        )
        .grow(1.0)
    };
    let buttons = row()
        .w_full()
        .gap(CHOICE_GAP)
        .child(button("form-apply", Message::Apply, true).on_press(apply))
        .child(button("form-cancel", Message::Cancel, false).on_press(close_dialog));
    let mut card = card("form", title.clone())
        .child(text(title).font(type_::TITLE).color(t.text))
        .children(fields);
    if is_fixed {
        card = card.child(note(Message::LinkAddressFixed));
    }
    if form.is_refused {
        card = card.child(note(Message::FormRefused).key("form-refused"));
    }
    scrim("form-scrim", styled(card.child(buttons), t))
}

/// A field with its name above it.
fn field(s: &State, input: &Input, index: usize, t: &tok::Theme) -> El {
    let name = s.localizer.text(input.name);
    let color = if input.can_change {
        t.text
    } else {
        t.text_secondary
    };
    let edit = text_input(&input.edit, type_::BODY)
        .key(field_key(index))
        .label(name.clone())
        .single_line()
        .w_full()
        .color(color)
        .selection_color(selection_fill(t))
        .read_only(!input.can_change)
        .on_edit_opt(edit_access_opt(move |s: &mut State| match &mut s.dialog {
            Some(Dialog::Form(form)) => form.fields.get_mut(index).map(|input| &mut input.edit),
            _ => None,
        }))
        .on_input_change(|s: &mut State, _: &mut Tx| {
            if let Some(Dialog::Form(form)) = &mut s.dialog {
                form.is_refused = false;
            }
        })
        .on_submit(apply);
    let edit = if input.name == Message::LinkAddress {
        edit.on_input_paste(move |s: &mut State, content, _: &mut Tx| {
            paste_address(s, index, content)
        })
    } else {
        edit
    };
    col()
        .w_full()
        .gap(FIELD_GAP)
        .child(text(name).font(type_::LABEL).color(t.text_secondary))
        .child(
            el().w_full()
                .px(FIELD_PAD_X)
                .py(FIELD_PAD_Y)
                .radius(PANEL_RADIUS)
                .fill(t.bg)
                .border(BORDER_WIDTH, t.separator)
                .child(edit),
        )
}

#[cfg(test)]
mod tests;
