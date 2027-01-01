//! Draws the diagrams of the page in place of their code.

use std::ops::Range;

use nagira_core::BlockId;
use nagira_i18n::{Localizer, Message};
use nagira_render::Row;
use rune::{Color, El, TextStyle, col, el, row, text, tok};

use crate::diagrams::{Failure, Look, Owner, Picture, Room, Seen, Shown};
use crate::style::{BORDER_WIDTH, body_font, is_dark_theme};
use crate::view::items::{CARD_RADIUS, CODE_PAD_X, CODE_PAD_Y, INDENT, code_el};
use crate::view::pictures::Pictures;

#[cfg(test)]
mod tests;

/// The least of its size at the zoom that a drawing is shrunk to. Smaller labels could not be read.
const LEAST_SHARE: f32 = 0.6;

/// A page whose text is narrower than this gets the layout for a narrow page, in points.
const NARROW_PAGE: f32 = 480.0;

/// The size of a text that is not seen, in points. A text without a height would be left out of a copy.
const UNSEEN: f32 = 0.01;

/// The room on each side of a drawing in Edit mode, in points.
const DRAWING_PAD: f32 = 8.0;

/// How high the room for a diagram is in Edit mode whose size is not known yet, in points.
const WAITING_HEIGHT: f32 = 48.0;

/// Between the code of a diagram and the reason why it is not drawn, in points.
const REASON_GAP: f32 = 4.0;

/// Between the button of an empty diagram and its name, in points.
const EMPTY_GAP: f32 = 8.0;

/// A row that is a diagram: its drawing or, until there is one, its code. If it cannot be drawn, a line says why.
///
/// The text with the code has the same place in the row in each case. Else Rune would drop a selection over it when one
/// takes the place of another.
pub(crate) fn diagram_el(row: &Row, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let look = look_of(t, pictures.width);
    let indent = row.depth as f32 * INDENT;
    let pictures = pictures.within(pictures.width - indent);
    let drawn = col().w_full().pl(indent).gap(REASON_GAP);
    let code = || code_el(row, t, pictures);
    match pictures.s.diagrams.get(&row.text, look) {
        Shown::Picture(picture) | Shown::Last(picture) => {
            drawn.child(figure_el(&row.text, picture.size, Some(&picture), pictures))
        }
        Shown::Room(size, _) => drawn.child(figure_el(&row.text, size, None, pictures)),
        Shown::Working => drawn.child(code()),
        Shown::Failed(failure) => drawn.child(code()).child(reason_el(&failure, t, pictures)),
    }
}

/// What is added to a drawing.
pub(crate) struct Layers {
    pub(crate) below: El,
    pub(crate) above: El,
    /// The lines of its text that are left out, by their places in the picture.
    pub(crate) hidden: Range<usize>,
}

/// What is added to a drawing, which is scaled by the number.
pub(crate) type Around<'a> = &'a dyn Fn(&Seen, f32) -> Layers;

/// How much of the last drawing is seen if the code of now cannot be drawn.
const FAILED_OPACITY: f32 = 0.5;

/// Where a diagram is on the page of Edit mode.
pub(crate) struct Placed<'a> {
    /// The id of its block, which the key of what scrolls has.
    pub(crate) id: BlockId,
    /// How far it is from the start of the line, in points.
    pub(crate) indent: f32,
    /// There if it has the caret. Then the last drawing stays until there is a new one.
    pub(crate) owner: Option<Owner>,
    pub(crate) around: Around<'a>,
}

/// The diagram with this `code` in Edit mode, where that never shows: its drawing with room around it, an empty room until
/// there is one, or a frame with the reason why there is none. A note under the drawing tells of lines that are not in it.
/// `begin` is the button that makes the first box of one that has nothing to draw. `to_source` makes a button of a kind,
/// for its key, and a text. It leads to the line to look at.
pub(crate) fn in_page(
    code: &str,
    placed: &Placed<'_>,
    t: &tok::Theme,
    pictures: Pictures<'_>,
    begin: impl FnOnce() -> El,
    to_source: impl Fn(&'static str, String) -> El,
) -> El {
    let Placed {
        id,
        indent,
        owner,
        around,
    } = *placed;
    let look = look_of(t, pictures.width);
    let pictures = within_page(pictures, indent);
    let localizer = &pictures.s.localizer;
    let place = |drawing: El, unknown: usize| {
        let note = (unknown > 0).then(|| {
            let counts = [("count", unknown)];
            let text = localizer.text_with_counts(Message::LinesNotShown, &[], &counts);
            el().px(DRAWING_PAD).child(to_source("unknown", text))
        });
        let place = col().w_full().pl(indent);
        // A button is only as wide as its text.
        place.items_start().child(drawing).children(note)
    };
    let drawing = |size, seen: Option<&Seen>| {
        let key = scroll_key(id);
        let picture = seen.map(|seen| &*seen.picture);
        let layers = |scale| seen.map(|seen| around(seen, scale));
        let on_page = OnPage {
            layers: &layers,
            shift: owner.map_or(0.0, |owner| pictures.s.diagrams.shift(owner)),
            has_caret: owner.is_some(),
        };
        drawing_el(size, picture, key, pictures, Some(&on_page))
    };
    let diagrams = &pictures.s.diagrams;
    let shown = match owner {
        Some(owner) => diagrams.get_open(owner, code, look),
        None => diagrams.get(code, look),
    };
    let room = Room {
        width: pictures.width,
        scale: pictures.scale,
    };
    let follow = |owner| pictures.s.diagrams.follow_open(owner, code, &shown, room);
    let last = owner.and_then(follow);
    if let Some(last) = last {
        let drawing = drawing(last.picture.size, Some(&last));
        return if last.failure.is_some() {
            // The number is of older code, and the button would lead to the line of the failure.
            place(drawing.opacity(FAILED_OPACITY), 0)
        } else {
            place(drawing, last.picture.unknown)
        };
    }
    match shown {
        Shown::Picture(picture) => {
            let seen = Seen::now(picture);
            place(
                drawing(seen.picture.size, Some(&seen)),
                seen.picture.unknown,
            )
        }
        Shown::Last(picture) => {
            let seen = Seen::last(picture);
            place(drawing(seen.picture.size, Some(&seen)), 0)
        }
        Shown::Room(size, unknown) => place(drawing(size, None), unknown),
        Shown::Working => place(el().w_full().h(WAITING_HEIGHT), 0),
        Shown::Failed(Failure::NoBoxes) => {
            place(empty_el(Message::EmptyFlowchart, begin(), t, pictures), 0)
        }
        Shown::Failed(Failure::NoCode) => {
            place(empty_el(Message::EmptyDiagram, begin(), t, pictures), 0)
        }
        Shown::Failed(failure) => {
            let text = localizer.text(Message::ShowInSource);
            let reason = reason_el(&failure, t, pictures);
            let card = col()
                .w_full()
                // The button is only as wide as its text.
                .items_start()
                .gap(REASON_GAP)
                .px(CODE_PAD_X)
                .py(CODE_PAD_Y)
                .border(BORDER_WIDTH, t.card_border)
                .radius(CARD_RADIUS)
                .child(reason)
                .child(to_source("source", text));
            place(card, 0)
        }
    }
}

/// The frame in place of a diagram that has nothing to draw: what it is, behind the button that makes the first box.
fn empty_el(name: Message, begin: El, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    let name = text(pictures.s.localizer.text(name))
        .font(body_font(pictures.scale))
        .color(t.text_secondary)
        .unselectable();
    row()
        .w_full()
        .min_h(WAITING_HEIGHT)
        .items_center()
        .justify_center()
        .gap(EMPTY_GAP)
        .border(BORDER_WIDTH, t.card_border)
        .radius(CARD_RADIUS)
        .child(begin)
        .child(name)
}

/// How far below the top of its row the point `y` of a drawing is that [`in_page`] shows.
pub(crate) fn top_in_page(picture: &Picture, y: f32, indent: f32, pictures: Pictures<'_>) -> f32 {
    let pictures = within_page(pictures, indent);
    DRAWING_PAD + y * drawn_scale(picture.size[0], pictures.scale, pictures.width)
}

/// The room for a drawing in Edit mode.
fn within_page(pictures: Pictures<'_>, indent: f32) -> Pictures<'_> {
    pictures.within(pictures.width - indent - 2.0 * DRAWING_PAD)
}

/// The line that says why a diagram is not drawn.
fn reason_el(failure: &Failure, t: &tok::Theme, pictures: Pictures<'_>) -> El {
    // Not selectable, so that a copy has only the code.
    text(reason(failure, &pictures.s.localizer))
        .w_full()
        .font(body_font(pictures.scale))
        .color(t.text_secondary)
        // The type of a diagram can be one long word.
        .wrap_anywhere()
}

/// Which layout and colors a page wants whose text is `page_width` points wide. It is the page and not the row, since a
/// diagram that is on it twice has one drawing.
fn look_of(t: &tok::Theme, page_width: f32) -> Look {
    Look {
        dark: is_dark_theme(t),
        narrow: page_width < NARROW_PAGE,
    }
}

/// The drawing of `code`, or an empty room of its `size`, as wide as `pictures` has room.
fn figure_el(code: &str, size: [f32; 2], picture: Option<&Picture>, pictures: Pictures<'_>) -> El {
    let drawing = drawing_el(size, picture, "diagram-scroll".to_owned(), pictures, None);
    el().role("figure")
        .label(pictures.s.localizer.text(Message::Diagram))
        .description(code)
        .w_full()
        .child(copied(code))
        .child(drawing)
}

/// What a drawing has on the page of Edit mode.
struct OnPage<'a> {
    /// What is below and above it, at a scale.
    layers: &'a dyn Fn(f32) -> Option<Layers>,
    /// How far it is moved to the right, as far as there is room.
    shift: f32,
    has_caret: bool,
}

/// A drawing of this `size`, or an empty room for it. One that is too wide scrolls, in an element with the key `scroll`.
/// On the page of Edit mode it has room on each side. That scrolls along, or the frame of a part at the edge would be cut
/// off.
fn drawing_el(
    size: [f32; 2],
    picture: Option<&Picture>,
    scroll: String,
    pictures: Pictures<'_>,
    on_page: Option<&OnPage<'_>>,
) -> El {
    let room = Room {
        width: pictures.width,
        scale: pictures.scale,
    };
    let lay = Lay::of(size, room);
    let Lay { scale, free } = lay;
    let [width, height] = size.map(|side| side * scale);
    let layers = on_page.and_then(|own| (own.layers)(scale));
    let hidden = layers.as_ref().map_or(0..0, |layers| layers.hidden.clone());
    let drawing = match picture {
        Some(picture) => {
            // It gets a new drawing with each letter. One of a very large drawing would take too long.
            let is_sharp = on_page.is_some_and(|own| own.has_caret) && !picture.is_very_large();
            picture.el(scale, &hidden, is_sharp)
        }
        None => el().size(width, height),
    };
    let drawing = drawing.a11y_hidden();
    let drawing = match layers {
        Some(Layers { below, above, .. }) => el()
            .size(width, height)
            .instant_changes()
            .child(below)
            .child(drawing)
            .child(above),
        None => drawing,
    };
    let drawing = if let Some(OnPage { shift, .. }) = on_page {
        el().px(DRAWING_PAD)
            .py(DRAWING_PAD)
            .ml(lay.shift(*shift))
            .child(drawing)
    } else {
        drawing
    };
    if free < 0.0 {
        el().key(scroll).w_full().scroll_x().child(drawing)
    } else {
        drawing
    }
}

/// The line under a diagram that stays code.
pub(crate) fn reason(failure: &Failure, localizer: &Localizer) -> String {
    match failure {
        Failure::Type(name) => localizer.text_with(Message::DiagramType, &[("type", name)]),
        Failure::TooLarge => localizer.text(Message::DiagramTooLarge),
        Failure::Line(line) => {
            localizer.text_with(Message::DiagramLine, &[("line", &line.to_string())])
        }
        Failure::NoBoxes | Failure::NoCode | Failure::Other => {
            localizer.text(Message::DiagramFailed)
        }
    }
}

/// How a drawing lies in its room.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lay {
    /// What it is scaled by.
    pub(crate) scale: f32,
    /// How much of the width it leaves, in points. If that is less than nothing, it scrolls by so much.
    pub(crate) free: f32,
}

impl Lay {
    pub(crate) fn of([width, _]: [f32; 2], room: Room) -> Self {
        let scale = drawn_scale(width, room.scale, room.width);
        let is_too_wide = width * room.scale * LEAST_SHARE > room.width;
        let free = room.width - width * scale;
        Self {
            scale,
            // One that is shrunk to fit leaves nothing, whatever rounding says.
            free: if is_too_wide { free } else { free.max(0.0) },
        }
    }

    /// How far the drawing is moved to the right if it is to be by `wanted`. The room can be less than it was then.
    pub(crate) fn shift(self, wanted: f32) -> f32 {
        wanted.min(self.free).max(0.0)
    }
}

/// The key of what scrolls a drawing on the page of Edit mode that is too wide.
pub(crate) fn scroll_key(id: BlockId) -> String {
    format!("diagram-scroll-{id}")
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
