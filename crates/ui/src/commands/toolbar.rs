//! The buttons of the commands in the document toolbar.

use nagira_i18n::Message;
use nagira_markdown::edit::{BlockType, State as CommandState};
use rune::tok;
use rune::{Cursor, El, Icon, PopupMenu, Tx, el, icon, row, text};

use super::{Command, all_menu, is_in_table, state, table_menu, type_menu};
use crate::State;
use crate::icons;
use crate::mode::Mode;
use crate::style::{ICON_BUTTON, ICON_SIZE, PANEL_RADIUS, icon_button, marked, toolbar_font};
use crate::undo::buttons::usable;

/// How wide the toolbar has to be for all of the buttons, in points. In a narrower one they are in one menu.
const WIDE: f32 = 650.0;
/// How wide the button with the type of the block is, in points. It stays while the type changes.
const TYPE_WIDTH: f32 = 116.0;
/// Space beside the name of the type, in points.
const TYPE_PAD: f32 = 8.0;
/// Space around a line between two groups, in points.
const LINE_PAD: f32 = 4.0;
/// Size of a line between two groups, in points.
const LINE: (f32, f32) = (1.0, 16.0);

const TYPE_KEY: &str = "block-type";
const MENU_KEY: &str = "format-menu";
const TABLE_KEY: &str = "table-menu";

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
        let menu = icon_button(MENU_KEY, &icons::FORMAT, name, t);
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
        .child(table_button(s, t))
}

/// The button that inserts a table. In one, it lists what changes it.
fn table_button(s: &State, t: &tok::Theme) -> El {
    if !is_in_table(s) {
        return button(s, Command::InsertTable, t);
    }
    let name = s.localizer.text(Message::Table);
    let button = marked(icon_button(TABLE_KEY, &icons::TABLE, name, t), true, t);
    usable(button, true, |s, tx| open(s, tx, TABLE_KEY, table_menu))
}

/// The button of one command, marked when what is selected has what it makes.
fn button(s: &State, command: Command, t: &tok::Theme) -> El {
    let CommandState { is_on, can_apply } = state(s, command);
    let button = icon_button(command.id(), glyph(command), command.name(s), t);
    usable(marked(button, is_on, t), can_apply, move |s, tx| {
        command.run(s, tx);
    })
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
                .font(toolbar_font())
                .color(t.text)
                .grow(1.0)
                .truncate(),
        )
        .child(icon(&icons::LIST, ICON_SIZE).color(t.text));
    usable(button, true, |s, tx| open(s, tx, TYPE_KEY, type_menu))
}

/// The name of the type of the block with the caret.
fn type_name(s: &State) -> String {
    if is_in_table(s) {
        return s.localizer.text(Message::Table);
    }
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
        Command::Text(Format::Strong) => &icons::BOLD,
        Command::Text(Format::Emphasis) => &icons::ITALIC,
        Command::Text(Format::Strikethrough) => &icons::STRIKETHROUGH,
        Command::Link => &icons::LINK,
        Command::Block(BlockType::BulletList) => &icons::BULLETS,
        Command::Block(BlockType::NumberedList) => &icons::NUMBERS,
        Command::Block(BlockType::TaskList) => &icons::TASKS,
        Command::Block(BlockType::Quote) => &icons::QUOTE,
        Command::InsertTable => &icons::TABLE,
        _ => &icons::CODE,
    }
}

#[cfg(test)]
mod tests;
