//! Draws the diagrams of the page in place of their code.

use nagira_i18n::{Localizer, Message};
use nagira_render::Row;
use rune::{Color, El, TextStyle, col, el, text, tok};

use crate::diagrams::{Failure, Look, Picture, Shown};
use crate::style::body_font;
use crate::view::items::{INDENT, code_el};
use crate::view::pictures::Pictures;

#[cfg(test)]
mod tests;

/// The least of its size at the zoom that a drawing is shrunk to. Smaller labels could not be read.
const LEAST_SHARE: f32 = 0.6;

/// A page whose text is narrower than this gets the layout for a narrow page, in points.
const NARROW_PAGE: f32 = 480.0;

/// The size of a text that is not seen, in points. A text without a height would be left out of a copy.
const UNSEEN: f32 = 0.01;

/// Between the code of a diagram and the reason why it is not drawn, in points.
const REASON_GAP: f32 = 4.0;

/// A row that is a diagram: its drawing or, until there is one, its code. If it cannot be drawn, a line says why.
///
/// The text with the code has the same place in the row in each case. Else Rune would drop a selection over it when one
/// takes the place of another.
pub(crate) fn diagram_el(row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let look = Look {
        dark: lightness(t.text) > lightness(t.bg),
        // The page and not the row, since a diagram that is on it twice has one drawing.
        narrow: pictures.width < NARROW_PAGE,
    };
    let indent = row.depth as f32 * INDENT;
    let pictures = pictures.within(pictures.width - indent);
    let drawn = col().w_full().pl(indent).gap(REASON_GAP);
    let code = || code_el(&row.text, t, pictures.scale);
    match pictures.s.diagrams.get(&row.text, look) {
        Shown::Picture(picture) => {
            drawn.child(figure_el(&row.text, picture.size, Some(&picture), pictures))
        }
        Shown::Room(size) => drawn.child(figure_el(&row.text, size, None, pictures)),
        Shown::Working => drawn.child(code()),
        Shown::Failed(failure) => {
            let why = reason(&failure, &pictures.s.localizer);
            // Not selectable, so that a copy has only the code.
            let line = text(why)
                .w_full()
                .font(body_font(pictures.scale))
                .color(t.text_secondary)
                // The type of a diagram can be one long word.
                .wrap_anywhere();
            drawn.child(code()).child(line)
        }
    }
}

/// The drawing of `code`, or an empty room of its `size`, as wide as `pictures` has room.
fn figure_el(code: &str, size: [f32; 2], picture: Option<&Picture>, pictures: Pictures<'_>) -> El {
    let room = pictures.width;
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
    el().role("figure")
        .label(pictures.s.localizer.text(Message::Diagram))
        .description(code)
        .w_full()
        .child(copied(code))
        .child(drawing)
}

/// The line under a diagram that stays code.
fn reason(failure: &Failure, localizer: &Localizer) -> String {
    match failure {
        Failure::Type(name) => localizer.text_with(Message::DiagramType, &[("type", name)]),
        Failure::TooLarge => localizer.text(Message::DiagramTooLarge),
        Failure::Line(line) => {
            localizer.text_with(Message::DiagramLine, &[("line", &line.to_string())])
        }
        Failure::Other => localizer.text(Message::DiagramFailed),
    }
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
/// many lines it has, it is as high as one. Else a drag to the top of the drawing would end within the code. The family
/// makes it code in a copy with formats, which keeps its indents.
fn copied(code: &str) -> El {
    text(code)
        .font(TextStyle::new(UNSEEN, 400.0).lh(UNSEEN).mono())
        .color(Color::TRANSPARENT)
        .selectable(true)
        .selection_color(Color::TRANSPARENT)
        .absolute(0.0, 0.0)
        .h(UNSEEN)
        .a11y_hidden()
}
