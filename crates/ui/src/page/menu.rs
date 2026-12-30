//! The right-click menu of the page. It is the page's own, because the one of a field knows neither a selection
//! over several blocks nor the document's history, and tables and rules have no field.

use nagira_core::history::StepKind;
use nagira_i18n::Message;
use rune::{PointerPress, PopupItem, PopupMenu, Shortcut, Tx};

use super::Page;
use super::replaced::copy;
use crate::document::undo::Way;
use crate::undo::{can_go, go, show_caret};
use crate::view::SELECT_ALL;
use crate::{State, commands};

/// What the menu offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Command {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
}

impl Command {
    const CLIPBOARD: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];
    const HISTORY: [Self; 2] = [Self::Undo, Self::Redo];

    /// The id of its item, its name, and the shortcut that does the same.
    const fn shown(self) -> (&'static str, Message, &'static str) {
        match self {
            Self::Cut => ("cut", Message::Cut, "mod+x"),
            Self::Copy => ("copy", Message::Copy, "mod+c"),
            Self::Paste => ("paste", Message::Paste, "mod+v"),
            Self::SelectAll => (SELECT_ALL, Message::SelectAll, "mod+a"),
            Self::Undo => ("undo", Message::Undo, "mod+z"),
            Self::Redo => ("redo", Message::Redo, "mod+y"),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        let all = Self::CLIPBOARD.into_iter().chain(Self::HISTORY);
        all.into_iter().find(|command| command.shown().0 == id)
    }

    /// Whether it does anything now. `can_paste` says whether the clipboard has text.
    fn is_usable(self, s: &State, can_paste: bool) -> bool {
        let page = s.page.as_ref();
        match self {
            Self::Cut | Self::Copy => page.is_some_and(Page::has_selection),
            Self::Paste => can_paste,
            Self::SelectAll => true,
            Self::Undo => can_go(s, Way::Undo),
            Self::Redo => can_go(s, Way::Redo),
        }
    }

    fn item(self, s: &State, can_paste: bool) -> PopupItem {
        let (id, name, shortcut) = self.shown();
        let item = PopupItem::new(id, s.localizer.text(name)).enabled(self.is_usable(s, can_paste));
        match shortcut.parse::<Shortcut>() {
            Ok(shortcut) => item.key_equivalent(shortcut),
            Err(_) => item,
        }
    }

    /// Does it. What moves the caret gives the focus back to the text, so that Rune scrolls to it.
    fn run(self, s: &mut State, tx: &mut Tx) {
        match self {
            Self::Cut => s.on_return(tx, cut),
            Self::Copy => s.when_written(tx, copy),
            Self::Paste => tx.request_paste(),
            Self::SelectAll => s.when_written(tx, |s, _| {
                s.on_page(|page, doc| {
                    if page.is_formula_open() {
                        page.select_tex();
                    } else {
                        page.select_all(doc.text());
                    }
                });
            }),
            Self::Undo => s.on_return(tx, |s, tx| go(s, tx, Way::Undo)),
            Self::Redo => s.on_return(tx, |s, tx| go(s, tx, Way::Redo)),
        }
    }
}

/// Opens the menu, once the text being composed is written and the system has said what kind of content the
/// clipboard has. That does not read it.
pub(super) fn open(s: &mut State, at: PointerPress, tx: &mut Tx) {
    s.when_written(tx, move |_, tx| {
        tx.clipboard_formats(move |s: &mut State, formats, tx| {
            let can_paste = formats.iter().any(|format| is_text(format));
            let items = |group: &[Command]| {
                group
                    .iter()
                    .map(|command| command.item(s, can_paste))
                    .collect::<Vec<_>>()
            };
            let menu = PopupMenu::new()
                .items(items(&Command::CLIPBOARD))
                .separator()
                .items(items(&Command::HISTORY))
                .separator();
            let menu = commands::with_commands(s, menu);
            tx.popup_menu(menu, at, |s: &mut State, picked, tx| {
                let Some(id) = picked else {
                    return;
                };
                if let Some(command) = Command::from_id(id) {
                    command.run(s, tx);
                } else if let Some(command) = commands::Command::from_id(id) {
                    command.run(s, tx);
                }
            });
        });
    });
}

impl Page {
    /// Whether there is something to copy.
    fn has_selection(&self) -> bool {
        match self.selected_tex() {
            Some(tex) => !tex.is_empty(),
            None => !self.ends().range().is_empty() || self.own_drawn().is_some(),
        }
    }
}

/// Whether a format on the clipboard is plain text. X11 has names for it that are not MIME types.
fn is_text(format: &str) -> bool {
    format.starts_with("text/plain") || ["UTF8_STRING", "STRING", "TEXT"].contains(&format)
}

fn cut(s: &mut State, tx: &mut Tx) {
    copy(s, tx);
    s.on_page(|page, doc| page.recorded(doc, StepKind::Cut, Page::delete_selected));
    show_caret(s, tx);
}

#[cfg(test)]
mod tests;
