//! The file panel at the left and the toggle that shows it.

use crate::dialog::Next;
use crate::files::{Listed, file_name, leave_listed, open_file_dialog};
use crate::style::{PANEL_PAD_X, PANEL_PAD_Y, icon_button};
use crate::{State, toggle_panel};
use nagira_i18n::Message;
use rune::tok::{self};
use rune::{
    Cursor, El, Icon, Label, PointerPress, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, labels,
    row, text,
};

/// The thin left column holding the panel toggle, always present so the panel can be reopened.
pub(crate) fn toggle_col(s: &State, t: &tok::Theme) -> El {
    let (glyph, message) = if s.panel_open {
        (&ICON_CHEVRON_LEFT, Message::HideFilePanel)
    } else {
        (&ICON_CHEVRON_RIGHT, Message::ShowFilePanel)
    };
    col()
        .key("toggle-col")
        .h_full()
        .fill(t.bg)
        .items_center()
        .py(PANEL_PAD_Y)
        .child(
            icon_button("panel-toggle", glyph, s.localizer.text(message), t).on_press(toggle_panel),
        )
}

/// The left panel: a toolbar with the open button over the scrollable list of open files.
pub(crate) fn panel_col(s: &State, t: &tok::Theme, fill: rune::Color) -> El {
    col()
        .key("panel")
        .w(PANEL_WIDTH)
        .h_full()
        .fill(fill)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.separator)
        .child(panel_toolbar(s, t))
        .child(file_list(s, t))
}

/// The file panel's background, one step darker than the window's. Rune's theme does not define a
/// color darker than the window background, so this is set here, per appearance.
pub(crate) fn panel_fill(dark: bool) -> rune::Color {
    if dark {
        rune::oklch(0.15, 0.004, 265.0)
    } else {
        rune::oklch(0.93, 0.004, 265.0)
    }
}

/// The panel toolbar: the open-file button.
pub(crate) fn panel_toolbar(s: &State, t: &tok::Theme) -> El {
    row()
        .key("panel-toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .child(
            icon_button(
                "open-button",
                &ICON_OPEN,
                s.localizer.text(Message::OpenFile),
                t,
            )
            .on_press(open_file_dialog),
        )
}

/// The scrollable list of open files.
pub(crate) fn file_list(s: &State, t: &tok::Theme) -> El {
    col()
        .key("file-list")
        .w_full()
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(PANEL_PAD_X)
        .pb(PANEL_PAD_Y)
        .gap(PANEL_GAP)
        .children(
            s.files
                .iter()
                .enumerate()
                .map(|(index, listed)| file_item(s, index, listed, t)),
        )
}

/// One file row in the panel: the name, which shows the file when pressed. A right press opens the
/// item menu, whose Close item closes the file. The name stays on one line and fades out at the end
/// of the row when it is too long. A file that is missing has its name struck through.
pub(crate) fn file_item(s: &State, index: usize, listed: &Listed, t: &tok::Theme) -> El {
    let active = s.active == Some(index);
    let name = file_name(&listed.file.path);
    let mut label = text(name.as_str())
        .key(format!("file-name-{index}"))
        .font(PANEL_ITEM_FONT)
        .color(t.text);
    if listed.missing {
        label = label.strike(0, name.len(), None);
    }
    row()
        .key(format!("file-{index}"))
        .w_full()
        .items_center()
        .px(ITEM_PAD_X)
        .py(ITEM_PAD_Y)
        .radius(ITEM_RADIUS)
        .fill(if active {
            t.control_track
        } else {
            rune::Color::TRANSPARENT
        })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut State, tx: &mut Tx| leave_listed(s, tx, index, Next::Show))
        .on_secondary_press(move |_: &mut State, press, tx: &mut Tx| {
            open_file_menu(press, index, tx);
        })
        .child(
            el().w_full()
                .clip_fade_x_edges(0.0, PANEL_FADE)
                .child(label),
        )
}

/// Opens the item menu for `files[index]` at the press point. Its Close item closes the file.
pub(crate) fn open_file_menu(press: PointerPress, index: usize, tx: &mut Tx) {
    let menu = PopupMenu::new().item(PopupItem::new(CLOSE_FILE, labels::label(Label::Close)));
    tx.popup_menu(
        menu,
        press,
        move |s: &mut State, picked: Option<&str>, tx: &mut Tx| {
            if picked == Some(CLOSE_FILE) {
                leave_listed(s, tx, index, Next::Close);
            }
        },
    );
}

/// Width of the left file panel, in points.
pub(crate) const PANEL_WIDTH: f32 = 220.0;

/// Gap between panel toolbar controls and between file list rows, in points.
pub(crate) const PANEL_GAP: f32 = 6.0;

/// The item menu's Close entry, which closes the file the menu was opened on.
pub(crate) const CLOSE_FILE: &str = "close-file";

/// Font of the file names in the panel: smaller than the body text, so long names fit.
pub(crate) const PANEL_ITEM_FONT: tok::TextStyle = tok::TextStyle::new(12.0, 400.0);

/// Width of the fade at the end of a file name that is too long for the row, in points.
pub(crate) const PANEL_FADE: f32 = 16.0;

/// Space between a file row's name and the row's left and right edges, in points.
pub(crate) const ITEM_PAD_X: f32 = 8.0;

/// Space between a file row's name and the row's top and bottom edges, in points.
pub(crate) const ITEM_PAD_Y: f32 = 4.0;

/// Corner radius of a file row, in points: smaller than the panel's buttons.
pub(crate) const ITEM_RADIUS: f32 = 3.0;

/// Opens a file: a folder.
pub(crate) static ICON_OPEN: Icon = Icon {
    name: "nagira-open",
    view: 16.0,
    body: r#"<path d="M2.25 4.25C2.25 3.7 2.7 3.25 3.25 3.25H6.25L7.5 4.75H12.75C13.3 4.75 13.75 5.2 13.75 5.75V11.75C13.75 12.3 13.3 12.75 12.75 12.75H3.25C2.7 12.75 2.25 12.3 2.25 11.75Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none"/>"#,
};

/// Closes a file: an X.
pub(crate) static ICON_CLOSE: Icon = Icon {
    name: "nagira-close",
    view: 16.0,
    body: r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"#,
};

/// Collapses the panel: a left chevron.
pub(crate) static ICON_CHEVRON_LEFT: Icon = Icon {
    name: "nagira-chevron-left",
    view: 16.0,
    body: r#"<path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Expands the panel: a right chevron.
pub(crate) static ICON_CHEVRON_RIGHT: Icon = Icon {
    name: "nagira-chevron-right",
    view: 16.0,
    body: r#"<path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
