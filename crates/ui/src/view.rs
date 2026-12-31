//! The window: the toolbar, the file panel, the document area and any dialog over them.

pub(crate) mod code_head;
pub(crate) mod diagrams;
pub(crate) mod formulas;
pub(crate) mod items;
pub(crate) mod options;
pub(crate) mod panel;
pub(crate) mod pictures;
pub(crate) mod quotes;

use std::borrow::Cow;

use crate::dialog::Dialog;
use crate::document::Document;
use crate::files::drop_open;
use crate::links::menu::{copy_item, pick_of_text};
use crate::links::{hear_presses, shown};
use crate::mode::Mode;
use crate::preferences::{accent_color, is_dark};
use crate::style::{ICON_BUTTON, PANEL_PAD_X, PANEL_PAD_Y, icon_button, theme, toolbar_font};
use crate::view::items::item_el;
use crate::view::options::settings_scrim;
use crate::view::panel::{PANEL_WIDTH, panel_col, panel_fill, toggle_col};
use crate::view::pictures::Pictures;
use crate::zoom::{SCROLL_BAR_WIDTH, magnify_zoom, scroll_track, track_scroll, wheel_zoom};
use crate::{State, open_settings};
use crate::{commands, dialog, form, icons, mode, page, picker, popup, source, undo};
use nagira_i18n::Message;
use rune::tok;
use rune::{
    Cx, El, GrowthSpec, Label, PopupItem, PopupMenu, ScrollSpec, SelectionMenuContext, Shortcut,
    Tx, col, el, labels, row, spacer, text,
};

/// The app view: the toolbar across the top, then the toggle, the optional file panel on the left
/// and the document area filling the rest, with its own toolbar over a centered page column. A
/// dialog, when open, covers the window. A pop-up menu that the window draws is over them all.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let system_accent = cx.accent();
    let dark = is_dark(s.settings.theme, cx.system_dark());
    let t = theme(dark);
    let link = accent_color(s.settings.accent, dark, system_accent);
    let scale = s.font_scale();
    let pixels = formulas::pixels(cx.env().scale);
    // A phone's status bar, navigation bar and cutout; all zero on a desktop.
    let [top, right, bottom, left] = cx.safe_area();
    let mut width = cx.window_width() - left - right;
    let mut body = row().key("body").w_full().grow(1.0);
    // A phone has no list of files, and the panel would leave its text a sliver.
    if s.phone.is_none() {
        body = body.child(toggle_col(s, &t));
        width -= ICON_BUTTON;
        if s.panel_open {
            body = body.child(panel_col(s, &t, panel_fill(dark)));
            width -= PANEL_WIDTH;
        }
    }
    let mut root = col()
        .key("app")
        .w_full()
        .h_full()
        .fill(t.bg)
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .on_magnify(magnify_zoom)
        .on_wheel(wheel_zoom)
        .on_drop_files(drop_open)
        .child(toolbar(s, &t))
        .child(body.child(doc_area(s, &t, link, scale, width, pixels)));
    match &s.dialog {
        Some(Dialog::Settings) => root = root.child(settings_scrim(s, &t, dark, system_accent)),
        Some(Dialog::Prompt(prompt)) => {
            root = root.child(dialog::prompt_scrim(s, prompt, &t, link));
        }
        Some(Dialog::Form(form)) => root = root.child(form::scrim_of(s, form, &t, link)),
        Some(Dialog::Error(failure)) => {
            let height = cx.window_height() - top - bottom;
            root = root.child(dialog::error_scrim(s, failure, &t, link, height));
        }
        None => {}
    }
    root.children(popup::layer(s, &t, dark, cx.system_text_scale()))
}

/// The app toolbar across the top of the window. Its icons sit at the right, settings first.
pub(crate) fn toolbar(s: &State, t: &tok::Theme) -> El {
    let pick = if s.phone.is_some() {
        icon_button(
            "pick-button",
            &icons::OPEN,
            s.localizer.text(Message::OpenFile),
            t,
        )
        .on_press(picker::open)
    } else {
        el()
    };
    row()
        .key("toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.separator)
        .child(spacer())
        .child(pick)
        .child(
            icon_button(
                "settings-button",
                &icons::SETTINGS,
                s.localizer.text(Message::Settings),
                t,
            )
            .on_press(open_settings),
        )
}

/// The document area, `width` points wide: its toolbar over the scrolling page column and the scroll track. A formula
/// gets so many `pixels` for a point.
pub(crate) fn doc_area(
    s: &State,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
    width: f32,
    pixels: f32,
) -> El {
    col()
        .key("doc-column")
        .w_full()
        // Not wider than what the panel leaves, whatever the toolbar would like.
        .min_w(0.0)
        .grow(1.0)
        .h_full()
        .child(doc_toolbar(s, t, width))
        .child(
            row()
                .key("doc-row")
                .grow(1.0)
                .h_full()
                .child(
                    pointed_area(s)
                        .key("doc-area")
                        // Not wider than that either, whatever a table with many columns would need.
                        .min_w(0.0)
                        .grow(1.0)
                        .h_full()
                        .items_center()
                        .child(doc_viewport(s, t, link, scale, text_width(width), pixels))
                        .child(s.page.as_ref().map_or_else(el, page::mouse::layer))
                        .children(page::float::layer(s, t))
                        .children(shown::box_el(s, t)),
                )
                .child(scroll_track(s, t)),
        )
}

/// Whether the page shows where its links lead.
fn has_link_box(s: &State) -> bool {
    s.mode == Mode::Read && s.phone.is_none()
}

/// An empty column, which follows the mouse where links are clicked.
fn pointed_area(s: &State) -> El {
    if has_link_box(s) {
        col().on_pointer_move_local(shown::track_mouse)
    } else {
        col()
    }
}

/// The toolbar of the document area, which is `width` points wide: the mode buttons, Undo and Redo, the commands of
/// Edit mode, and a note while the document has unsaved edits.
pub(crate) fn doc_toolbar(s: &State, t: &tok::Theme, width: f32) -> El {
    let unsaved = if s.doc.as_ref().is_some_and(Document::is_dirty) {
        text(s.localizer.text(Message::UnsavedChanges))
            .font(toolbar_font())
            .color(t.text_secondary)
            .truncate()
    } else {
        el()
    };
    row()
        .key("doc-toolbar")
        .w_full()
        .items_center()
        .px(PANEL_PAD_X)
        .py(PANEL_PAD_Y)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.separator)
        .child(mode::buttons(s, t))
        .child(undo::buttons::buttons(s, t))
        .child(commands::toolbar::buttons(s, t, width))
        .child(
            match s.phone.as_ref().and_then(|phone| phone.picked.as_ref()) {
                Some(name) => text(name.clone())
                    .font(toolbar_font())
                    .color(t.text_secondary)
                    .truncate(),
                None => el(),
            },
        )
        .child(spacer())
        .child(unsaved)
}

/// The scrolling page column, centered and capped at the page width. It holds the rendered items,
/// or the source editor when the Source Edit mode shows the shown document. Its text is `width` points wide.
pub(crate) fn doc_viewport(
    s: &State,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
    width: f32,
    pixels: f32,
) -> El {
    let content = match (s.mode, &s.doc) {
        (Mode::Source, Some(doc)) => source::editor(doc, t, scale),
        (Mode::Edit, Some(_)) => match &s.page {
            Some(page) => page::draw::page_el(s, page, t, link, scale, width, pixels),
            None => el(),
        },
        _ => rendered_items(s, t, link, scale, width, pixels),
    };
    // A link that Tab brings into view stops above the box.
    let margin = if has_link_box(s) {
        shown::CORNER_HEIGHT
    } else {
        0.0
    };
    col()
        .key("doc")
        .w_full()
        .max_w(PAGE_WIDTH)
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(margin)
        .on_scroll_offset_state(track_scroll)
        .selection_group(true)
        .selection_menu(doc_menu, doc_menu_pick)
        .px(PAGE_PAD_X)
        .py(PAGE_PAD_Y)
        .child(content)
}

/// The key of the row of Read mode for this item. Another document or a zoom measures the rows again.
pub(crate) fn item_key(s: &State, item: usize) -> String {
    format!("{}-{}-{item}", s.items_revision, s.font_scale().to_bits())
}

/// The rendered page's items, built only near the viewport: the rest is spacing that Rune sizes
/// from the estimate, then the measured heights.
pub(crate) fn rendered_items(
    s: &State,
    t: &tok::Theme,
    link: rune::Color,
    scale: f32,
    width: f32,
    pixels: f32,
) -> El {
    let t = *t;
    s.formulas.page_is_built();
    let texts = s.formulas.texts.clone();
    hear_presses(col())
        .w_full()
        .growth(GrowthSpec::default())
        .gap(ITEM_GAP)
        // Else each event builds every row of a selection. Those far from view would have their code read, and would ask
        // for their formulas and diagrams. A copy still takes them all.
        .virtual_selection_skip_eager(true)
        .selection_copy(move |selection| texts.copy(selection))
        // Asked only when a copy takes more than what is selected, which the formatted text would not have.
        .selection_copy_html(|_| None)
        .virtual_rows_version((
            s.items_revision,
            scale.to_bits(),
            s.images.revision,
            s.diagrams.revision,
            s.formulas.revision,
            width.to_bits(),
            pixels.to_bits(),
        ))
        .virtual_rows(
            s.items.len(),
            ESTIMATED_ITEM_HEIGHT * scale,
            move |s: &State, i| Cow::Owned(item_key(s, i)),
            move |s: &State, i| {
                s.diagrams.row_built();
                let pictures = Pictures {
                    s,
                    scale,
                    width,
                    pixels,
                    at: (i, None),
                    are_links_followed: true,
                };
                item_el(&s.items[i], &t, link, pictures)
            },
        )
}

/// The pick id of the context menu's Select All item.
pub(crate) const SELECT_ALL: &str = "select-all";

/// The menu on the text of Read mode: Copy and Select All. A phone shows it as a bar of its own system, which knows
/// Rune's Copy item only.
pub(crate) fn doc_menu(s: &State, _ctx: &SelectionMenuContext, menu: PopupMenu) -> PopupMenu {
    let menu = if s.phone.is_some() {
        menu
    } else {
        let has_selection = menu.find("copy").is_some_and(PopupItem::is_enabled);
        PopupMenu::new().item(copy_item(has_selection))
    };
    menu.separator().item(select_all_item())
}

/// Does what was picked in the menu on the text.
pub(crate) fn doc_menu_pick(s: &mut State, id: &str, _ctx: &SelectionMenuContext, tx: &mut Tx) {
    pick_of_text(s, id, tx);
}

/// The Select All item, with its keyboard shortcut shown beside it.
pub(crate) fn select_all_item() -> PopupItem {
    let item = PopupItem::new(SELECT_ALL, labels::label(Label::SelectAll));
    match "mod+a".parse::<Shortcut>() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}

/// How wide the text of the page is in a document area `width` points wide.
fn text_width(width: f32) -> f32 {
    (width - SCROLL_BAR_WIDTH).min(PAGE_WIDTH) - 2.0 * PAGE_PAD_X
}

/// Maximum width of the readable page column, in points.
pub(crate) const PAGE_WIDTH: f32 = 800.0;

/// Page column horizontal padding, in points.
pub(crate) const PAGE_PAD_X: f32 = 24.0;

/// Page column vertical padding, in points.
pub(crate) const PAGE_PAD_Y: f32 = 16.0;

/// Vertical gap between display items, in points.
pub(crate) const ITEM_GAP: f32 = 6.0;

/// Height of an item not drawn yet, in points at the default zoom. Once drawn, its measured height
/// replaces this estimate, so it only sets the scroll height until the reader gets there.
pub(crate) const ESTIMATED_ITEM_HEIGHT: f32 = 40.0;
