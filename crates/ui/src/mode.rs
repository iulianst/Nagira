//! The buttons and shortcuts that choose a document's mode. Read shows the rendered page, Edit edits it, and
//! Source Edit edits the Markdown text.

use nagira_i18n::Message;
use rune::tok;
use rune::{Chord, El, Icon, KeyEvent, KeyPlatform, PopupItem, PopupMenu, Shortcut, Tx, row};

pub use nagira_core::file_modes::Mode;

use crate::style::{ICON_BUTTON, LIST_BUTTON_WIDTH, icon_button, marked, text_button};
use crate::undo::buttons::usable;
use crate::{State, icons, set_mode};

/// The modes in the list beside the Edit button. The first is what the button chooses in Read.
const EDITING: [Mode; 2] = [Mode::Edit, Mode::Source];
const LIST_KEY: &str = "edit-modes";

/// Whether the mode can be chosen. Edit is greyed out on a phone, which has no buttons for it.
pub const fn is_available(mode: Mode) -> bool {
    !matches!(mode, Mode::Edit) || !cfg!(any(target_os = "android", target_os = "ios"))
}

/// The mode's name.
const fn message(mode: Mode) -> Message {
    match mode {
        Mode::Read => Message::ReadMode,
        Mode::Source => Message::SourceMode,
        Mode::Edit => Message::EditMode,
    }
}

/// The keyboard shortcut that chooses the mode, in Rune's chord syntax. Ctrl+Shift+1, 2 and 3
/// (Cmd on macOS) keep clear of the Ctrl shortcuts of common IDEs. On macOS the system takes a
/// screenshot with Cmd+Shift+3, so Edit has none there.
const fn chord(mode: Mode, platform: KeyPlatform) -> Option<&'static str> {
    match mode {
        Mode::Read => Some("mod+shift+1"),
        Mode::Source => Some("mod+shift+2"),
        Mode::Edit if matches!(platform, KeyPlatform::Mac) => None,
        Mode::Edit => Some("mod+shift+3"),
    }
}

/// The id of the mode's item in the list.
const fn id(mode: Mode) -> &'static str {
    match mode {
        Mode::Read => "mode-read",
        Mode::Source => "mode-source",
        Mode::Edit => "mode-edit",
    }
}

const fn glyph(mode: Mode) -> &'static Icon {
    match mode {
        Mode::Read => &icons::READ,
        Mode::Source => &icons::SOURCE,
        Mode::Edit => &icons::EDIT,
    }
}

/// The mode a key press chooses, if it is a mode shortcut.
pub fn from_key(ev: &KeyEvent, tx: &Tx) -> Option<Mode> {
    Mode::ALL.into_iter().find(|mode| {
        chord(*mode, tx.key_platform())
            .and_then(|chord| Chord::parse(chord).ok())
            .is_some_and(|chord| chord.matches_tx(ev, tx))
    })
}

/// The Read button, and the Edit button with the list of the ways to edit. The current mode is marked. In
/// Source Edit, the Edit button has its name and icon.
pub fn buttons(s: &State, t: &tok::Theme) -> El {
    let editing = if s.mode == Mode::Source {
        Mode::Source
    } else {
        Mode::Edit
    };
    let list = icon_button(
        LIST_KEY,
        &icons::LIST,
        s.localizer.text(Message::EditModes),
        t,
    )
    .size(LIST_BUTTON_WIDTH, ICON_BUTTON);
    row()
        .items_center()
        .child(button(s, Mode::Read, "mode-read", t))
        .child(button(s, editing, "mode-edit", t))
        .child(usable(list, true, open_list))
}

/// The button that chooses `mode`.
fn button(s: &State, mode: Mode, key: &'static str, t: &tok::Theme) -> El {
    let button = text_button(key, glyph(mode), s.localizer.text(message(mode)), t);
    let button = marked(button, mode == s.mode, t);
    usable(button, is_available(mode), move |s, tx| {
        set_mode(s, tx, mode);
    })
}

/// Opens the list of the ways to edit under its button. Picking one chooses it.
fn open_list(s: &mut State, tx: &mut Tx) {
    let platform = tx.key_platform();
    let menu = EDITING.into_iter().fold(PopupMenu::new(), |menu, mode| {
        menu.item(item(s, mode, platform))
    });
    tx.popup_menu(
        menu,
        LIST_KEY,
        |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            let mode = EDITING.into_iter().find(|mode| picked == Some(id(*mode)));
            if let Some(mode) = mode {
                set_mode(s, tx, mode);
            }
        },
    );
}

/// One mode in the list: checked when it is the current one, with its shortcut beside it.
fn item(s: &State, mode: Mode, platform: KeyPlatform) -> PopupItem {
    let item = PopupItem::new(id(mode), s.localizer.text(message(mode)))
        .checked(mode == s.mode)
        .enabled(is_available(mode));
    let shortcut = chord(mode, platform).and_then(|chord| chord.parse::<Shortcut>().ok());
    match shortcut {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

#[cfg(test)]
mod tests;
