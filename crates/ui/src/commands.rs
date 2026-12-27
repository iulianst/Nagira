//! The commands of Edit mode that format text and blocks. The toolbar, the menu of the page and the
//! shortcuts all go through them.

pub(crate) mod toolbar;

use nagira_core::history::StepKind;
use nagira_i18n::Message;
use nagira_markdown::edit::{BlockType, Format, State as CommandState, TableEdit};
use rune::{Chord, KeyEvent, PopupItem, PopupMenu, Shortcut, Tx};

use crate::dialog::Dialog;
use crate::form::Form;
use crate::mode::Mode;
use crate::{State, form};

/// What a button, a menu item or a shortcut does to what is selected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Command {
    /// Gives text a format, or takes it off.
    Text(Format),
    /// Makes blocks of a type, or takes it off.
    Block(BlockType),
    /// Opens the form of the link.
    Link,
    /// Numbers the list from 1.
    Restart,
    /// Numbers the list from the end of the one before it.
    Continue,
    /// Opens the tag of the code, where its language is.
    Language,
    /// Puts an empty table on the page.
    InsertTable,
    /// Adds or deletes a row or column of the table.
    Table(TableEdit),
    /// Deletes the table.
    DeleteTable,
}

impl Command {
    /// What changes text.
    pub(crate) const TEXT: [Self; 5] = [
        Self::Text(Format::Strong),
        Self::Text(Format::Emphasis),
        Self::Text(Format::Strikethrough),
        Self::Text(Format::Code),
        Self::Link,
    ];
    /// The types of which a block has one, for a list.
    pub(crate) const TYPES: [Self; 8] = [
        Self::Block(BlockType::Paragraph),
        Self::Block(BlockType::Heading(1)),
        Self::Block(BlockType::Heading(2)),
        Self::Block(BlockType::Heading(3)),
        Self::Block(BlockType::Heading(4)),
        Self::Block(BlockType::Heading(5)),
        Self::Block(BlockType::Heading(6)),
        Self::Block(BlockType::Code),
    ];
    /// What goes around blocks.
    pub(crate) const AROUND: [Self; 4] = [
        Self::Block(BlockType::BulletList),
        Self::Block(BlockType::NumberedList),
        Self::Block(BlockType::TaskList),
        Self::Block(BlockType::Quote),
    ];
    /// What gives a list other numbers.
    pub(crate) const NUMBERING: [Self; 2] = [Self::Restart, Self::Continue];
    /// What adds to a table.
    const GROW: [Self; 4] = [
        Self::Table(TableEdit::RowAbove),
        Self::Table(TableEdit::RowBelow),
        Self::Table(TableEdit::ColumnLeft),
        Self::Table(TableEdit::ColumnRight),
    ];
    /// What takes from a table.
    const SHRINK: [Self; 3] = [
        Self::Table(TableEdit::DeleteRow),
        Self::Table(TableEdit::DeleteColumn),
        Self::DeleteTable,
    ];

    pub(crate) fn all() -> impl Iterator<Item = Self> {
        let blocks = Self::TYPES.into_iter().chain(Self::AROUND);
        let rare = Self::NUMBERING.into_iter().chain([Self::Language]);
        let in_table = Self::GROW.into_iter().chain(Self::SHRINK);
        let tables = [Self::InsertTable].into_iter().chain(in_table);
        Self::TEXT
            .into_iter()
            .chain(blocks)
            .chain(rare)
            .chain(tables)
    }

    /// What names its button and its menu item in the view.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Text(Format::Strong) => "bold",
            Self::Text(Format::Emphasis) => "italic",
            Self::Text(Format::Strikethrough) => "strikethrough",
            Self::Text(Format::Code) => "inline-code",
            Self::Link => "link",
            Self::Block(BlockType::Paragraph) => "paragraph",
            Self::Block(BlockType::Heading(level)) => match level {
                1 => "heading-1",
                2 => "heading-2",
                3 => "heading-3",
                4 => "heading-4",
                5 => "heading-5",
                _ => "heading-6",
            },
            Self::Block(BlockType::BulletList) => "bulleted-list",
            Self::Block(BlockType::NumberedList) => "numbered-list",
            Self::Block(BlockType::TaskList) => "task-list",
            Self::Block(BlockType::Quote) => "quote",
            Self::Block(BlockType::Code) => "code-block",
            Self::Restart => "restart-numbering",
            Self::Continue => "continue-numbering",
            Self::Language => "code-language",
            Self::InsertTable => "insert-table",
            Self::Table(TableEdit::RowAbove) => "row-above",
            Self::Table(TableEdit::RowBelow) => "row-below",
            Self::Table(TableEdit::ColumnLeft) => "column-left",
            Self::Table(TableEdit::ColumnRight) => "column-right",
            Self::Table(TableEdit::DeleteRow) => "delete-row",
            Self::Table(TableEdit::DeleteColumn) => "delete-column",
            Self::DeleteTable => "delete-table",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::all().find(|command| command.id() == id)
    }

    /// The step of the history that it makes.
    pub(crate) const fn step(self) -> StepKind {
        match self {
            Self::Text(Format::Strong) => StepKind::Bold,
            Self::Text(Format::Emphasis) => StepKind::Italic,
            Self::Text(Format::Strikethrough) => StepKind::Strikethrough,
            Self::Text(Format::Code) => StepKind::InlineCode,
            Self::Link => StepKind::Link,
            Self::Block(BlockType::Paragraph) => StepKind::Paragraph,
            Self::Block(BlockType::Heading(_)) => StepKind::Heading,
            Self::Block(BlockType::BulletList) => StepKind::BulletedList,
            Self::Block(BlockType::NumberedList) => StepKind::NumberedList,
            Self::Block(BlockType::TaskList) => StepKind::TaskList,
            Self::Block(BlockType::Quote) => StepKind::Quote,
            Self::Block(BlockType::Code) => StepKind::CodeBlock,
            Self::Restart | Self::Continue => StepKind::Numbering,
            // It writes nothing. What is typed in the tag is typing.
            Self::Language => StepKind::Other,
            Self::InsertTable => StepKind::InsertTable,
            Self::Table(TableEdit::RowAbove | TableEdit::RowBelow | TableEdit::DeleteRow) => {
                StepKind::TableRow
            }
            Self::Table(_) => StepKind::TableColumn,
            Self::DeleteTable => StepKind::DeleteTable,
        }
    }

    /// Its name, in the user's language.
    pub(crate) fn name(self, s: &State) -> String {
        let message = match self {
            Self::Text(Format::Strong) => Message::Bold,
            Self::Text(Format::Emphasis) => Message::Italic,
            Self::Text(Format::Strikethrough) => Message::Strikethrough,
            Self::Text(Format::Code) => Message::InlineCode,
            Self::Link if state(s, self).is_on => Message::EditLink,
            Self::Link => Message::Link,
            Self::Block(BlockType::Paragraph) => Message::Paragraph,
            Self::Block(BlockType::Heading(level)) => {
                let level = level.to_string();
                return s
                    .localizer
                    .text_with(Message::HeadingLevel, &[("level", &level)]);
            }
            Self::Block(BlockType::BulletList) => Message::BulletedList,
            Self::Block(BlockType::NumberedList) => Message::NumberedList,
            Self::Block(BlockType::TaskList) => Message::TaskList,
            Self::Block(BlockType::Quote) => Message::Quote,
            Self::Block(BlockType::Code) => Message::CodeBlock,
            Self::Restart => Message::RestartNumbering,
            Self::Continue => Message::ContinueNumbering,
            Self::Language => Message::CodeLanguage,
            Self::InsertTable => Message::InsertTable,
            Self::Table(TableEdit::RowAbove) => Message::RowAbove,
            Self::Table(TableEdit::RowBelow) => Message::RowBelow,
            Self::Table(TableEdit::ColumnLeft) => Message::ColumnLeft,
            Self::Table(TableEdit::ColumnRight) => Message::ColumnRight,
            Self::Table(TableEdit::DeleteRow) => Message::DeleteRow,
            Self::Table(TableEdit::DeleteColumn) => Message::DeleteColumn,
            Self::DeleteTable => Message::DeleteTable,
        };
        s.localizer.text(message)
    }

    /// The shortcut that does the same.
    const fn chord(self) -> Option<&'static str> {
        match self {
            Self::Text(Format::Strong) => Some("mod+b"),
            Self::Text(Format::Emphasis) => Some("mod+i"),
            Self::Link => Some("mod+k"),
            _ => None,
        }
    }

    /// Its item in a menu.
    pub(crate) fn item(self, s: &State) -> PopupItem {
        let CommandState { is_on, can_apply } = state(s, self);
        let item = PopupItem::new(self.id(), self.name(s))
            // A link is changed, not switched off.
            .checked(is_on && self != Self::Link)
            .enabled(can_apply);
        match self
            .chord()
            .and_then(|chord| chord.parse::<Shortcut>().ok())
        {
            Some(shortcut) => item.key_equivalent(shortcut),
            None => item,
        }
    }

    /// Does it, once the text being composed is written. The keyboard is with the text after it, or with the form.
    pub(crate) fn run(self, s: &mut State, tx: &mut Tx) {
        if self == Self::Language {
            open_language(s, tx);
            return;
        }
        s.when_written(tx, move |s, tx| {
            // A question that came up meanwhile has to be answered first.
            if s.dialog.is_some() {
                return;
            }
            if self != Self::Link {
                s.on_page(|page, doc| {
                    page.recorded(doc, self.step(), |page, doc| page.change(doc, self));
                    page.take_focus();
                });
                s.reveal_page_caret(tx);
                return;
            }
            let page = s.page.as_ref().zip(s.doc.as_ref());
            if let Some(form) = page.and_then(|(page, doc)| Form::for_link(page, doc.text())) {
                form::focus(&form, tx);
                s.dialog = Some(Dialog::Form(form));
            }
        });
    }
}

/// Opens the tag of the code with the caret, and scrolls to it. Rune does that only for a field that gets the focus.
fn open_language(s: &mut State, tx: &mut Tx) {
    s.on_return(tx, |s, tx| {
        // A question that came up meanwhile has to be answered first.
        if s.dialog.is_none() {
            s.on_page(|page, doc| page.open_own_tag(doc.text()));
            s.reveal_page_caret(tx);
        }
    });
}

/// Whether what is selected has what `command` makes, and whether the command would change something.
pub(crate) fn state(s: &State, command: Command) -> CommandState {
    let page = s.page.as_ref().zip(s.doc.as_ref());
    page.map_or_else(CommandState::default, |(page, doc)| {
        page.state_of(doc.text(), command)
    })
}

/// Handles the shortcuts of the commands. Returns whether `ev` is one.
pub(crate) fn take_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let is_pressed = |command: &Command| {
        let chord = command.chord().map(Chord::parse);
        chord.is_some_and(|chord| chord.is_ok_and(|chord| chord.matches_tx(ev, tx)))
    };
    let pressed = Command::all().find(is_pressed);
    let Some(command) = pressed.filter(|_| s.mode == Mode::Edit) else {
        return false;
    };
    command.run(s, tx);
    true
}

/// Adds the commands to the right-click menu of the page. Most are in menus of their own, which keeps it short.
pub(crate) fn with_commands(s: &State, menu: PopupMenu) -> PopupMenu {
    let text = Command::TEXT
        .into_iter()
        .filter(|command| *command != Command::Link);
    let text = PopupMenu::new().items(text.map(|command| command.item(s)));
    let menu = menu
        .submenu(s.localizer.text(Message::Format), text)
        .submenu(toolbar::type_label(s), block_menu(s))
        .item(Command::Link.item(s));
    with_rare(s, with_table(s, menu))
}

/// The menu with all of the commands, for a narrow toolbar.
fn all_menu(s: &State) -> PopupMenu {
    let menu = PopupMenu::new()
        .items(Command::TEXT.map(|command| command.item(s)))
        .separator()
        .submenu(toolbar::type_label(s), block_menu(s));
    with_rare(s, with_table(s, menu))
}

/// The commands for blocks.
fn block_menu(s: &State) -> PopupMenu {
    PopupMenu::new()
        .items(Command::TYPES.map(|command| command.item(s)))
        .separator()
        .items(Command::AROUND.map(|command| command.item(s)))
}

/// The list of the types of a block.
fn type_menu(s: &State) -> PopupMenu {
    let types = PopupMenu::new().items(Command::TYPES.map(|command| command.item(s)));
    with_rare(s, types)
}

/// Whether the caret is in a table, or that is selected.
pub(crate) fn is_in_table(s: &State) -> bool {
    state(s, Command::DeleteTable).can_apply
}

/// The commands for the table with the caret.
fn table_menu(s: &State) -> PopupMenu {
    PopupMenu::new()
        .items(Command::GROW.map(|command| command.item(s)))
        .separator()
        .items(Command::SHRINK.map(|command| command.item(s)))
}

/// `menu` with the commands for the table with the caret, or the one that inserts a table.
fn with_table(s: &State, menu: PopupMenu) -> PopupMenu {
    if is_in_table(s) {
        menu.submenu(s.localizer.text(Message::Table), table_menu(s))
    } else {
        menu.item(Command::InsertTable.item(s))
    }
}

/// `menu` with the commands that only some blocks have, if the block with the caret has one.
fn with_rare(s: &State, mut menu: PopupMenu) -> PopupMenu {
    let can_apply = |command: &Command| state(s, *command).can_apply;
    if Command::NUMBERING.iter().any(can_apply) {
        let items = Command::NUMBERING.map(|command| command.item(s));
        menu = menu.separator().items(items);
    }
    if can_apply(&Command::Language) {
        menu = menu.separator().item(Command::Language.item(s));
    }
    menu
}

#[cfg(test)]
mod tests;
