//! The right-click menu of a link, and of a task box.

use nagira_i18n::Message;
use rune::{
    Key, KeyEvent, KeyPlatform, Label, Mods, PointerPress, PopupItem, PopupMenu, Shortcut, Tx,
    labels,
};

use super::open::{follow, target};
use super::{Place, expect_rest};
use crate::State;
use crate::view::{SELECT_ALL, select_all_item};

const OPEN: &str = "open-link";
const COPY_ADDRESS: &str = "copy-link";
/// Not the name of Rune's own item: Rune does not tell when that one is picked.
pub(crate) const COPY: &str = "copy-text";

/// Opens the menu of the link at `place`, or that of a task box for `None`, which has no address. `id` is what Rune
/// calls the link or the box in a text. A picture has none.
pub(super) fn open(
    s: &mut State,
    place: Option<Place>,
    id: Option<&str>,
    at: PointerPress,
    tx: &mut Tx,
) {
    let focused = id.filter(|_| tx.by_keys()).map(str::to_owned);
    let dest = place.and_then(|place| place.dest(s));
    let address = dest.as_ref().map(|dest| target(s, dest).address);
    let mut menu = PopupMenu::new();
    if dest.is_some() {
        menu = menu
            .item(PopupItem::new(OPEN, s.localizer.text(Message::OpenLink)))
            .item(PopupItem::new(
                COPY_ADDRESS,
                s.localizer.text(Message::CopyLinkAddress),
            ))
            .separator();
    }
    // All text of the page is in its rows. This does not put the selected text together, which can be long.
    let has_selection = tx.virtual_document_selection().is_some();
    let menu = menu.item(copy_item(has_selection)).item(select_all_item());
    let revision = s.items_revision;
    tx.popup_menu(menu, at, move |s: &mut State, picked, tx| {
        // A menu that the window draws gives the focus back to the text, and so to its first link.
        if let Some(id) = focused.filter(|_| s.items_revision == revision) {
            tx.return_focus(id, true);
        }
        let Some(picked) = picked else {
            return;
        };
        pick_of_text(s, picked, tx);
        match (picked, &dest, &address) {
            // A path would start from the folder of another document.
            (OPEN, Some(dest), _) if s.items_revision == revision => follow(s, dest, tx),
            (COPY_ADDRESS, _, Some(address)) => tx.copy(address.clone()),
            _ => {}
        }
    });
}

/// Does what the item `picked` of a menu on the text of Read mode does for that text.
pub(crate) fn pick_of_text(s: &mut State, picked: &str, tx: &mut Tx) {
    // The rest of a double click in the menu would press what is below it.
    expect_rest(s, tx);
    match picked {
        COPY => tx.send_key(copy_key(tx)),
        SELECT_ALL => tx.select_all_text("doc"),
        _ => {}
    }
}

/// The Copy item, which is off when nothing is selected.
pub(crate) fn copy_item(has_selection: bool) -> PopupItem {
    let item = PopupItem::new(COPY, labels::label(Label::Copy)).enabled(has_selection);
    match "mod+c".parse::<Shortcut>() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}

/// The keys that copy, so that Rune copies all formats as it does for them.
fn copy_key(tx: &Tx) -> KeyEvent {
    KeyEvent {
        key: Key::Command('c'),
        mods: Mods {
            ctrl: tx.key_platform() != KeyPlatform::Mac,
            ..Mods::CMD
        },
    }
}

#[cfg(test)]
mod tests;
