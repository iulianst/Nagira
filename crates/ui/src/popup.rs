//! The pop-up menus the window draws itself, on Linux: Rune has native ones on Windows and macOS only.

use rune::{El, PopupMenuRequest, Tx, tok};

use crate::State;

/// Opens a menu in the window. The desktop app gives this to Rune, which calls it for every menu on a
/// system without native ones, and nowhere else.
pub fn open_menu(s: &mut State, request: PopupMenuRequest, _tx: &mut Tx) {
    s.popup = Some(request);
}

/// The menu that is open in the window, if one is. It takes the keys then.
pub(crate) fn open_request(s: &State) -> Option<&PopupMenuRequest> {
    s.popup.as_ref().filter(|request| request.is_open())
}

/// The open menu, to draw over the rest of the window. Its text is `text_scale` times its normal size.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn layer(s: &State, t: &tok::Theme, dark: bool, text_scale: f32) -> Vec<El> {
    let mut layer = Vec::new();
    let Some(request) = open_request(s) else {
        return layer;
    };
    let mut kit = rune_kit::Kit::neutral(dark).with_text_scale(text_scale);
    kit.c.text_base = t.text;
    rune_kit::Menu::from_popup_menu(
        "popup",
        request,
        |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            s.popup = None;
            tx.resolve_popup_menu(picked);
        },
    )
    // Without a key the focus goes back to where it was, and not to a button that leaves it in the text.
    .focus_return("")
    // As the cards of the dialogs, which stand out from the page in the dark theme too.
    .surface_fill(t.card)
    .inner_border(crate::style::BORDER_WIDTH)
    .border_color(t.separator)
    .build_overlay(&kit, &mut layer);
    // What is selected stays, for its Copy.
    layer.into_iter().map(El::keeps_text_selection).collect()
}

/// Nothing: the system draws the menus.
#[cfg(not(any(target_os = "linux", test)))]
pub(crate) fn layer(_: &State, _: &tok::Theme, _: bool, _: f32) -> Vec<El> {
    Vec::new()
}
