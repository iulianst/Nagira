//! The buttons of the commands in the document toolbar.

use nagira_i18n::Message;
use nagira_markdown::edit::{BlockType, State as CommandState};
use rune::tok::{self, type_};
use rune::{Cursor, El, Icon, PopupMenu, Tx, el, icon, row, text};

use super::{Command, all_menu, state, type_menu};
use crate::State;
use crate::mode::Mode;
use crate::style::{ICON_BUTTON, ICON_SIZE, PANEL_RADIUS, icon_button};
use crate::undo::buttons::{ICON_LIST, usable};

/// How wide the toolbar has to be for all of the buttons, in points. In a narrower one they are in one menu.
const WIDE: f32 = 640.0;
/// How wide the button with the type of the block is, in points. It stays while the type changes.
const TYPE_WIDTH: f32 = 116.0;
/// Space beside the name of the type, in points.
const TYPE_PAD: f32 = 8.0;
/// Space around a line between two groups, in points.
const LINE_PAD: f32 = 6.0;
/// Size of a line between two groups, in points.
const LINE: (f32, f32) = (1.0, 16.0);

const TYPE_KEY: &str = "block-type";
const MENU_KEY: &str = "format-menu";

/// The buttons of the commands in Edit mode, in a toolbar `width` points wide.
pub(crate) fn buttons(s: &State, t: &tok::Theme, width: f32) -> El {
    if s.mode != Mode::Edit || s.page.is_none() {
        return el();
    }
    let group = |commands: &[Command]| {
        let buttons = commands.iter().map(|command| button(s, *command, t));
        row().items_center().children(buttons.collect::<Vec<_>>())
    };
    let line = || {
        el().px(LINE_PAD)
            .child(el().size(LINE.0, LINE.1).fill(t.separator))
    };
    if width < WIDE {
        let name = s.localizer.text(Message::Format);
        let menu = icon_button(MENU_KEY, &ICON_FORMAT, name, t);
        let menu = usable(menu, true, |s, tx| {
            open(s, tx, MENU_KEY, all_menu);
        });
        return row().items_center().child(line()).child(menu);
    }
    row()
        .items_center()
        .child(line())
        .child(type_button(s, t))
        .child(line())
        .child(group(&Command::TEXT))
        .child(line())
        .child(group(&Command::AROUND))
}

/// The button of one command, marked when what is selected has what it makes.
fn button(s: &State, command: Command, t: &tok::Theme) -> El {
    let CommandState { is_on, can_apply } = state(s, command);
    let button = icon_button(command.id(), glyph(command), command.name(s), t).checked(is_on);
    let button = if is_on {
        button.fill(t.control_track)
    } else {
        button
    };
    usable(button, can_apply, move |s, tx| command.run(s, tx))
}

/// The button that names the type of the block with the caret, and lists the types.
fn type_button(s: &State, t: &tok::Theme) -> El {
    let button = row()
        .key(TYPE_KEY)
        .role("button")
        .label(type_label(s))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(TYPE_WIDTH, ICON_BUTTON)
        .px(TYPE_PAD)
        .radius(PANEL_RADIUS)
        .items_center()
        .hover(t.hover)
        .press(t.press)
        .child(
            text(type_name(s))
                .font(type_::BODY)
                .color(t.text)
                .grow(1.0)
                .truncate(),
        )
        .child(icon(&ICON_LIST, ICON_SIZE).color(t.text));
    usable(button, true, |s, tx| open(s, tx, TYPE_KEY, type_menu))
}

/// The name of the type of the block with the caret.
fn type_name(s: &State) -> String {
    let page = s.page.as_ref().zip(s.doc.as_ref());
    let shown = page.and_then(|(page, doc)| page.type_of_block(doc.text()));
    shown.map_or_else(
        || s.localizer.text(Message::OtherBlock),
        |shown: BlockType| Command::Block(shown).name(s),
    )
}

/// What the button of the types is called, which says the type too.
pub(super) fn type_label(s: &State) -> String {
    s.localizer
        .text_with(Message::BlockType, &[("type", &type_name(s))])
}

/// Opens `menu` under the button `key`, once the text being composed is written.
fn open(
    s: &mut State,
    tx: &mut Tx,
    key: &'static str,
    menu: impl FnOnce(&State) -> PopupMenu + Send + 'static,
) {
    s.when_written(tx, move |s, tx| {
        tx.popup_menu(
            menu(s),
            key,
            |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
                if let Some(command) = picked.and_then(Command::from_id) {
                    command.run(s, tx);
                }
            },
        );
    });
}

/// The glyph of a command with a button.
const fn glyph(command: Command) -> &'static Icon {
    use nagira_markdown::edit::Format;
    match command {
        Command::Text(Format::Strong) => &ICON_BOLD,
        Command::Text(Format::Emphasis) => &ICON_ITALIC,
        Command::Text(Format::Strikethrough) => &ICON_STRIKETHROUGH,
        Command::Link => &ICON_LINK,
        Command::Block(BlockType::BulletList) => &ICON_BULLETS,
        Command::Block(BlockType::NumberedList) => &ICON_NUMBERS,
        Command::Block(BlockType::TaskList) => &ICON_TASKS,
        Command::Block(BlockType::Quote) => &ICON_QUOTE,
        _ => &ICON_CODE,
    }
}

static ICON_FORMAT: Icon = Icon {
    name: "nagira-format",
    view: 16.0,
    body: r#"<path d="M2.5 12.5L6 3.5L9.5 12.5M3.7 9.5H8.3M11 6.5H14M11 9.5H14M11 12.5H14" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_BOLD: Icon = Icon {
    name: "nagira-bold",
    view: 16.0,
    body: r#"<path d="M4.8 3H8.6C10.1 3 11.2 4 11.2 5.4S10.1 7.8 8.6 7.8H4.8ZM4.8 7.8H9.2C10.8 7.8 12 8.9 12 10.4S10.8 13 9.2 13H4.8Z" stroke="currentColor" stroke-width="2" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_ITALIC: Icon = Icon {
    name: "nagira-italic",
    view: 16.0,
    body: r#"<path d="M7 3H12M4 13H9M9.6 3L6.4 13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};
static ICON_STRIKETHROUGH: Icon = Icon {
    name: "nagira-strikethrough",
    view: 16.0,
    body: r#"<path d="M11.4 5C11.1 3.8 9.8 3 8 3C6 3 4.7 3.9 4.7 5.3C4.7 6.2 5.2 6.9 6.2 7.4M11 9.4C11.3 9.8 11.4 10.2 11.4 10.7C11.4 12.1 10.1 13 8 13C6.1 13 4.7 12.2 4.4 10.9M2.5 8H13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_CODE: Icon = Icon {
    name: "nagira-inline-code",
    view: 16.0,
    body: r#"<path d="M4.8 5L1.8 8L4.8 11M11.2 5L14.2 8L11.2 11M9.2 3.5L6.8 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_LINK: Icon = Icon {
    name: "nagira-link",
    view: 24.0,
    body: r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_BULLETS: Icon = Icon {
    name: "nagira-bulleted-list",
    view: 16.0,
    body: r#"<circle cx="3" cy="4" r="1.2" fill="currentColor"/><circle cx="3" cy="8" r="1.2" fill="currentColor"/><circle cx="3" cy="12" r="1.2" fill="currentColor"/><path d="M6.5 4H13.5M6.5 8H13.5M6.5 12H13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};
static ICON_NUMBERS: Icon = Icon {
    name: "nagira-numbered-list",
    view: 16.0,
    body: r#"<path d="M2.2 3.2L3.4 2.5V6.5M2 10.3C2 8.9 4.4 8.9 4.4 10.3C4.4 11.4 2 12.2 2 13.5H4.6" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7.5 4.5H13.5M7.5 11.5H13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};
static ICON_TASKS: Icon = Icon {
    name: "nagira-task-list",
    view: 16.0,
    body: r#"<path d="M2.2 2.7H5.8V6.3H2.2ZM2 11.6L3.5 13.1L6.2 10.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8.5 4.5H13.5M8.5 11.5H13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};
static ICON_QUOTE: Icon = Icon {
    name: "nagira-quote",
    view: 16.0,
    body: r#"<path d="M3 3V13" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none"/><path d="M6.5 4.5H13.5M6.5 8H13.5M6.5 11.5H10.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

#[cfg(test)]
mod tests;
