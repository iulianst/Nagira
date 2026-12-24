//! The document's modes, chosen from the icon menu in the document toolbar or by a shortcut. Read
//! shows the rendered page. Source Edit shows and edits the Markdown text. Edit (WYSIWYG) edits the
//! rendered page.

use nagira_i18n::{Localizer, Message};
use rune::tok;
use rune::{Chord, El, Icon, KeyEvent, KeyPlatform, PopupItem, PopupMenu, Shortcut, Tx};

use crate::{State, icon_button, set_mode};

/// How the shown document is presented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The rendered page, read only.
    #[default]
    Read,
    /// The Markdown source, edited as text.
    Source,
    /// The rendered page, edited in place.
    Edit,
}

impl Mode {
    /// Every mode, in menu order.
    pub const ALL: [Self; 3] = [Self::Read, Self::Source, Self::Edit];

    /// Whether the mode can be chosen. Edit (WYSIWYG) is greyed out on a phone, which has no buttons for it.
    pub const fn available(self) -> bool {
        !matches!(self, Self::Edit) || !cfg!(any(target_os = "android", target_os = "ios"))
    }

    /// The mode's name in the menu.
    pub const fn message(self) -> Message {
        match self {
            Self::Read => Message::ReadMode,
            Self::Source => Message::SourceMode,
            Self::Edit => Message::EditMode,
        }
    }

    /// The keyboard shortcut that chooses the mode, in Rune's chord syntax. Ctrl+Shift+1, 2 and 3
    /// (Cmd on macOS) keep clear of the Ctrl shortcuts of common IDEs. On macOS the system takes a
    /// screenshot with Cmd+Shift+3, so Edit (WYSIWYG) has none there.
    const fn chord(self, platform: KeyPlatform) -> Option<&'static str> {
        match self {
            Self::Read => Some("mod+shift+1"),
            Self::Source => Some("mod+shift+2"),
            Self::Edit if matches!(platform, KeyPlatform::Mac) => None,
            Self::Edit => Some("mod+shift+3"),
        }
    }

    /// The menu item's id.
    const fn id(self) -> &'static str {
        match self {
            Self::Read => "mode-read",
            Self::Source => "mode-source",
            Self::Edit => "mode-edit",
        }
    }

    /// The mode a menu item id names.
    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// The glyph shown on the toolbar button while the mode is current.
    const fn icon(self) -> &'static Icon {
        match self {
            Self::Read => &ICON_READ,
            Self::Source => &ICON_SOURCE,
            Self::Edit => &ICON_EDIT,
        }
    }
}

/// The mode a key press chooses, if it is a mode shortcut.
pub fn from_key(ev: &KeyEvent, tx: &Tx) -> Option<Mode> {
    Mode::ALL.into_iter().find(|mode| {
        mode.chord(tx.key_platform())
            .and_then(|chord| Chord::parse(chord).ok())
            .is_some_and(|chord| chord.matches_tx(ev, tx))
    })
}

/// The toolbar button that opens the mode menu. It shows the current mode's icon.
pub fn button(current: Mode, t: &tok::Theme, localizer: &Localizer) -> El {
    let name = localizer.text(current.message());
    let label = localizer.text_with(Message::ModeButton, &[("mode", &name)]);
    icon_button("mode-button", current.icon(), label, t).on_press(open_menu)
}

/// Opens the mode menu under the button. Picking an item chooses its mode.
fn open_menu(s: &mut State, tx: &mut Tx) {
    let platform = tx.key_platform();
    let menu = Mode::ALL.into_iter().fold(PopupMenu::new(), |menu, mode| {
        menu.item(menu_item(mode, s.mode, platform, &s.localizer))
    });
    tx.popup_menu(
        menu,
        "mode-button",
        |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            if let Some(mode) = picked.and_then(Mode::from_id) {
                set_mode(s, tx, mode);
            }
        },
    );
}

/// One mode in the menu: checked when it is the current mode, with its shortcut beside it.
fn menu_item(mode: Mode, current: Mode, platform: KeyPlatform, localizer: &Localizer) -> PopupItem {
    let item = PopupItem::new(mode.id(), localizer.text(mode.message()))
        .checked(mode == current)
        .enabled(mode.available());
    let shortcut = mode
        .chord(platform)
        .and_then(|chord| chord.parse::<Shortcut>().ok());
    match shortcut {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

static ICON_READ: Icon = Icon {
    name: "nagira-mode-read",
    view: 16.0,
    body: r#"<path d="M2.5 3.5C4.2 2.8 6.3 2.8 8 4.1C9.7 2.8 11.8 2.8 13.5 3.5V12.5C11.8 11.8 9.7 11.8 8 13.1C6.3 11.8 4.2 11.8 2.5 12.5Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none"/><path d="M8 4.1V13.1" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
};
static ICON_SOURCE: Icon = Icon {
    name: "nagira-mode-source",
    view: 16.0,
    body: r#"<path d="M5.5 4.5L2.5 8L5.5 11.5M10.5 4.5L13.5 8L10.5 11.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
static ICON_EDIT: Icon = Icon {
    name: "nagira-mode-edit",
    view: 16.0,
    body: r#"<path d="M10.2 3.2L12.8 5.8L5.6 13H3V10.4Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none"/><path d="M9 4.4L11.6 7" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_keeps_its_screenshot_key() {
        assert_eq!(Mode::Edit.chord(KeyPlatform::Mac), None);
        assert_eq!(Mode::Source.chord(KeyPlatform::Mac), Some("mod+shift+2"));
        for platform in [KeyPlatform::Windows, KeyPlatform::Linux] {
            assert_eq!(Mode::Edit.chord(platform), Some("mod+shift+3"));
        }
    }
}
