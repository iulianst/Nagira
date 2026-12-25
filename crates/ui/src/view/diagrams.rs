//! Draws the diagrams of the page in place of their code.

use nagira_i18n::Message;
use nagira_render::Row;
use rune::{Color, El, TextStyle, el, text, tok};

use crate::diagrams::{Look, Shown};
use crate::view::items::{INDENT, code_el, indented};
use crate::view::pictures::Pictures;

#[cfg(test)]
mod tests;

/// The least of its size at the zoom that a drawing is shrunk to. Smaller labels could not be read.
const LEAST_SHARE: f32 = 0.6;

/// A page whose text is narrower than this gets the layout for a narrow page, in points.
const NARROW_PAGE: f32 = 480.0;

/// The size of a text that is not seen, in points. A text without a height would be left out of a copy.
const UNSEEN: f32 = 0.01;

/// A row that is a diagram: its drawing or, until there is one, its code.
pub(crate) fn diagram_el(row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let look = Look {
        dark: lightness(t.text) > lightness(t.bg),
        // The page and not the row, since a diagram that is on it twice has one drawing.
        narrow: pictures.width < NARROW_PAGE,
    };
    let (size, picture) = match pictures.s.diagrams.get(&row.text, look) {
        Shown::Picture(picture) => (picture.size, Some(picture)),
        Shown::Room(size) => (size, None),
        Shown::Working | Shown::Failed(_) => return code_el(row, t, pictures.scale),
    };
    let room = pictures.width - row.depth as f32 * INDENT;
    let scale = drawn_scale(size[0], pictures.scale, room);
    let [width, height] = size.map(|side| side * scale);
    let drawing = match picture {
        Some(picture) => picture.el(scale),
        None => el().size(width, height),
    };
    let drawing = drawing.a11y_hidden();
    let is_too_wide = size[0] * pictures.scale * LEAST_SHARE > room;
    let drawing = if is_too_wide {
        el().key("diagram-scroll")
            .w_full()
            .scroll_x()
            .child(drawing)
    } else {
        drawing
    };
    let figure = el()
        .role("figure")
        .label(pictures.s.localizer.text(Message::Diagram))
        .description(row.text.as_str())
        .w_full()
        .child(copied(&row.text))
        .child(drawing);
    indented(figure, row)
}

fn lightness(color: Color) -> f32 {
    color.to_oklab()[0]
}

/// The scale of a drawing `width` points wide, at the zoom `scale`, with `room` points for it.
fn drawn_scale(width: f32, scale: f32, room: f32) -> f32 {
    scale * (room / (width * scale)).clamp(LEAST_SHARE, 1.0)
}

/// The code as a text that is not seen, so that a selection that goes over the drawing copies it. It has the content and
/// the place in the row that it has in the code card. Else Rune would drop a selection when the drawing arrives. However
/// many lines it has, it is as high as one. Else a drag to the top of the drawing would end within the code.
fn copied(code: &str) -> El {
    text(code)
        .font(TextStyle::new(UNSEEN, 400.0).lh(UNSEEN))
        .color(Color::TRANSPARENT)
        .selectable(true)
        .selection_color(Color::TRANSPARENT)
        .absolute(0.0, 0.0)
        .h(UNSEEN)
        .a11y_hidden()
}
