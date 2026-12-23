//! The Undo and Redo buttons of the document toolbar, each with a list of its next steps.

use nagira_core::history::StepKind;
use nagira_i18n::Message;
use rune::{Color, Cursor, El, Icon, PopupItem, PopupMenu, Tx, el, row, tok};

use super::{can_go, go, has_step, travel};
use crate::State;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::style::{ICON_BUTTON, icon_button};

/// How many steps a list shows at most.
const LISTED: usize = 20;
/// How wide the button that opens a list is, in points.
const LIST_BUTTON_WIDTH: f32 = 16.0;
/// How much of its color the glyph of a button without a use keeps.
const GREYED: f32 = 0.35;

/// Undo and Redo, in the modes that edit.
pub(crate) fn buttons(s: &State, t: &tok::Theme) -> El {
    if s.mode == Mode::Read || s.doc.is_none() {
        return el();
    }
    row()
        .items_center()
        .children([Way::Undo, Way::Redo].map(|way| pair(s, t, way)))
}

/// The button that goes one step, and the one that lists the steps.
fn pair(s: &State, t: &tok::Theme, way: Way) -> El {
    let (key, glyph, name, list_key, list_name) = match way {
        Way::Undo => (
            "undo",
            &ICON_UNDO,
            Message::Undo,
            "undo-steps",
            Message::UndoSteps,
        ),
        Way::Redo => (
            "redo",
            &ICON_REDO,
            Message::Redo,
            "redo-steps",
            Message::RedoSteps,
        ),
    };
    let has_step = has_step(s, way);
    let button = usable(
        icon_button(key, glyph, s.localizer.text(name), t),
        can_go(s, way),
        move |s, tx| s.on_return(tx, move |s, tx| go(s, tx, way)),
    );
    let list = icon_button(list_key, &ICON_LIST, s.localizer.text(list_name), t)
        .size(LIST_BUTTON_WIDTH, ICON_BUTTON);
    let list = usable(list, has_step, move |s, tx| open_list(s, tx, way, list_key));
    row().items_center().child(button).child(list)
}

/// `button` with what it does, or greyed. A press leaves the keyboard with the text. A greyed one still
/// takes the press, and does nothing: a press on what takes none would take the keyboard from the text.
pub(crate) fn usable(
    button: El,
    is_usable: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let button = button.preserve_focus_on_press(true);
    if is_usable {
        button.on_press(press)
    } else {
        button
            .aria_disabled(true)
            .focusable(false)
            .cursor(Cursor::Default)
            .hover(Color::TRANSPARENT)
            .press(Color::TRANSPARENT)
            .opacity(GREYED)
            .on_press(|_: &mut State, _: &mut Tx| {})
    }
}

/// Opens the list of the next steps under its button. Picking one goes that far.
fn open_list(s: &mut State, tx: &mut Tx, way: Way, key: &'static str) {
    let Some(doc) = &s.doc else {
        return;
    };
    let kinds = doc.recent(way, LISTED);
    // The press wrote text that was being composed, which leaves nothing to redo.
    if kinds.is_empty() {
        return;
    }
    let menu = kinds
        .iter()
        .enumerate()
        .fold(PopupMenu::new(), |menu, (index, kind)| {
            let name = s.localizer.text(name_of(*kind));
            menu.item(PopupItem::new((index + 1).to_string(), name))
        });
    tx.popup_menu(
        menu,
        key,
        move |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            if let Some(steps) = picked.and_then(|picked| picked.parse().ok()) {
                s.on_return(tx, move |s, tx| travel(s, tx, way, steps));
            }
        },
    );
}

/// The name of a step in the lists.
const fn name_of(kind: StepKind) -> Message {
    match kind {
        StepKind::Typing => Message::StepTyping,
        StepKind::Deletion => Message::StepDeletion,
        StepKind::LineBreak => Message::StepLineBreak,
        StepKind::Paste => Message::StepPaste,
        StepKind::Cut => Message::StepCut,
        StepKind::Indent => Message::StepIndent,
        StepKind::TaskBox => Message::StepTaskBox,
        StepKind::Move => Message::StepMove,
        StepKind::Bold => Message::Bold,
        StepKind::Italic => Message::Italic,
        StepKind::Strikethrough => Message::Strikethrough,
        StepKind::InlineCode => Message::InlineCode,
        StepKind::Link => Message::Link,
        StepKind::Paragraph => Message::Paragraph,
        StepKind::Heading => Message::Heading,
        StepKind::BulletedList => Message::BulletedList,
        StepKind::NumberedList => Message::NumberedList,
        StepKind::TaskList => Message::TaskList,
        StepKind::Quote => Message::Quote,
        StepKind::CodeBlock => Message::CodeBlock,
        StepKind::Numbering => Message::Numbering,
        StepKind::CodeLanguage => Message::CodeLanguage,
        StepKind::Other => Message::StepOther,
    }
}

static ICON_UNDO: Icon = Icon {
    name: "nagira-undo",
    view: 16.0,
    body: r#"<path d="M5.8 3.2L2.8 6.2L5.8 9.2M3 6.2H9.7C11.8 6.2 13.4 7.8 13.4 9.7S11.8 13.2 9.7 13.2H6.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_REDO: Icon = Icon {
    name: "nagira-redo",
    view: 16.0,
    body: r#"<path d="M10.2 3.2L13.2 6.2L10.2 9.2M13 6.2H6.3C4.2 6.2 2.6 7.8 2.6 9.7S4.2 13.2 6.3 13.2H9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
pub(crate) static ICON_LIST: Icon = Icon {
    name: "nagira-steps",
    view: 16.0,
    body: r#"<path d="M5 6.8L8 9.8L11 6.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

#[cfg(test)]
mod tests;
