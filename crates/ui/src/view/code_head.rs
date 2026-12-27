//! The line at the top of a card with code: the tag with its language, and the button that copies it.

use nagira_i18n::Message;
use nagira_render::Row;
use rune::{Cursor, El, Tx, el, icon, row, text, tok};

use crate::copied::{CodeAt, copy_code};
use crate::links::is_rest_of_click;
use crate::style::{BORDER_WIDTH, ICON_SIZE, code_font};
use crate::view::items::{CARD_RADIUS, CODE_PAD_X};
use crate::view::pictures::Pictures;
use crate::{State, icons};

/// How high the line is, in points at the default zoom.
const HEAD_HEIGHT: f32 = 28.0;

/// How wide the part that can be pressed is around the icon, in points.
const COPY_WIDTH: f32 = 44.0;

/// How wide the ring is around the icon when it has the focus, in points.
const RING_WIDTH: f32 = 2.0;

/// What the tag shows for code without a language.
const NO_LANGUAGE: &str = "<>";

/// How high the line is at the zoom `scale`. It has a button, so it is never lower than at the default.
pub(crate) fn head_height(scale: f32) -> f32 {
    HEAD_HEIGHT * scale.max(1.0)
}

/// `card`, which has code in it, with the line at its top. `tag` is what is beside the button, if anything. The line comes
/// last, so that the code has the same place in the card as it has in what else shows it: a selection stays then.
pub(crate) fn with_head(card: El, tag: Option<El>, copy: El, scale: f32) -> El {
    let edge = Some(0.0);
    let height = head_height(scale);
    let line = row()
        .pin(edge, edge, edge, None)
        .h(height)
        .pr(COPY_WIDTH)
        .children(tag)
        .child(copy.pin(None, edge, edge, None));
    card.pt(height).child(line)
}

/// The tag with the `name` of a language, which can be empty.
pub(crate) fn tag_el(s: &State, name: &str, t: &tok::Theme, scale: f32) -> El {
    let label = s.localizer.text(Message::CodeLanguage);
    let shown = if name.is_empty() { NO_LANGUAGE } else { name };
    row()
        .h_full()
        .min_w(0.0)
        .shrink()
        .items_center()
        .pl(CODE_PAD_X)
        .role("group")
        .label(label)
        .description(name)
        .child(
            text(shown)
                .font(code_font(scale))
                .color(t.text_secondary)
                .truncate()
                .unselectable()
                .a11y_hidden(),
        )
}

/// The button that copies the code at `at`, or the sign that it did.
pub(crate) fn copy_el(s: &State, at: CodeAt, t: &tok::Theme) -> El {
    let glyph = if s.is_copied(at) {
        &icons::CHECK
    } else {
        &icons::COPY
    };
    el().role("button")
        .label(s.localizer.text(Message::CopyCode))
        .cursor(Cursor::Pointer)
        .w(COPY_WIDTH)
        .h_full()
        .center()
        .hover(t.hover)
        .press(t.press)
        .child(icon(glyph, ICON_SIZE).color(t.text_secondary))
}

/// `card`, which has the code of `row` in it, with the line of Read mode.
pub(crate) fn with_head_of(card: El, row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let Pictures { s, scale, .. } = pictures;
    let start = row.source.start;
    let at = CodeAt::Item(start);
    let tag = row.tag.as_deref();
    let tag = tag.map(|name| tag_el(s, name, t, scale).key(format!("tag-{start}")));
    let copy = copy_el(s, at, t)
        .key(format!("copy-{start}"))
        .focusable(true)
        .press_on_return()
        .preserve_focus_on_press(true)
        // Within the border of the card, which cuts off what is outside.
        .focus_ring(RING_WIDTH, -RING_WIDTH - BORDER_WIDTH, t.text_secondary)
        .focus_ring_radius(CARD_RADIUS - BORDER_WIDTH)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            // A link or a menu can have brought the button under a double click.
            if !is_rest_of_click(s, tx) {
                copy_code(s, tx, at);
            }
        });
    with_head(card, tag, copy, scale)
}

#[cfg(test)]
pub(crate) mod tests;
