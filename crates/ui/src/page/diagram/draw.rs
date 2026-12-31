//! What the caret adds to the drawing of a diagram: the frame of the part that is selected, and the field with its text.

use std::ops::Range;

use nagira_core::BlockId;
use nagira_markdown::flowchart::{ChartPart, read};
use rune::text::measure;
use rune::{Color, El, Shape, TextStyle, canvas, el};

use super::find::{middle, middle_of_rect};
use crate::diagrams::{ArrowPlace, LIMITS, Picture, Places, Seen, text_font};
use crate::page::mouse::Under;
use crate::view::diagrams::Layers;

/// How wide the line of the frame of a part is, in points. It does not scale with the drawing.
pub(super) const FRAME_WIDTH: f32 = 2.0;

/// How far that is outside the part, in points.
pub(super) const FRAME_GAP: f32 = 2.0;

const FRAME_RADIUS: f32 = 4.0;

/// How wide a selected line is, in points.
const LINE_WIDTH: f32 = 6.0;

/// The size of the place that stands for an arrow, in points.
const ARROW_PLACE: f32 = 8.0;

/// The room for the caret behind a text, in points.
const CARET_ROOM: f32 = 2.0;

/// The most that a line of a text is wide before it wraps, in points of the drawing. The engine has the same.
const MOST: f32 = 200.0;

/// The same for a text that is all code.
const MOST_CODE: f32 = 320.0;

/// The caret in a diagram.
#[derive(Clone, Copy)]
pub(in crate::page) struct Own<'a> {
    /// The part that is selected. Without one the caret is on the diagram.
    pub(in crate::page) part: Option<ChartPart>,
    pub(in crate::page) color: Color,
    /// What the field of the part shows.
    pub(in crate::page) text: &'a str,
    /// Whether that is open, and not only there to be typed over.
    pub(in crate::page) is_open: bool,
    /// Builds the field of the part.
    pub(in crate::page) field: &'a dyn Fn(&FieldPlace) -> El,
}

/// Where the field of a part is, in points from the corner of the drawing, and how its text looks.
pub(in crate::page) struct FieldPlace {
    pub(in crate::page) left: f32,
    pub(in crate::page) top: f32,
    pub(in crate::page) width: f32,
    pub(in crate::page) font: TextStyle,
    /// `None` for the usual one.
    pub(in crate::page) color: Option<Color>,
}

/// The place of the field of `part`, whose text is now `text`. It is over the text in the drawing, which is scaled by
/// `scale`. `None` if the drawing does not have the part.
fn field_place(picture: &Picture, part: ChartPart, text: &str, scale: f32) -> Option<FieldPlace> {
    let ChartPart::Box(number) = part else {
        return None;
    };
    let place = picture.places.as_ref()?.boxes.get(number as usize)?;
    let place = place.as_ref()?;
    let look = place.text.as_ref();
    let look = look.and_then(|text| picture.look_of(&text.labels));
    let rect = place.text.as_ref().map_or(place.rect, |text| text.rect);
    let [x, y] = middle_of_rect(rect).map(|side| side * scale);
    let mut font = text_font(false);
    let code = look.as_ref().and_then(|look| look.code);
    if let Some(size) = code {
        font = TextStyle { size, ..font }.mono();
    }
    let [width, height] = size_of(text, font, code.is_some());
    let width = (width + CARET_ROOM) * scale + CARET_ROOM;
    Some(FieldPlace {
        left: x - width / 2.0,
        top: y - height * scale / 2.0,
        width,
        font: scaled(font, scale),
        color: look.map(|look| look.color),
    })
}

pub(in crate::page) fn scaled(font: TextStyle, scale: f32) -> TextStyle {
    TextStyle {
        size: font.size * scale,
        line_height: font.line_height * scale,
        ..font
    }
}

/// How large the lines of a text are, as the engine breaks them: a text that is too wide gets the least width that has as
/// many lines, and code is as wide as it may be.
fn size_of(text: &str, font: TextStyle, is_code: bool) -> [f32; 2] {
    let size = |most| measure(text, &[], font, most);
    let most = if is_code { MOST_CODE } else { MOST };
    let (width, height) = size(None);
    if width <= most {
        return [width, height];
    }
    let (mut width, height) = size(Some(most));
    if is_code {
        return [width, height];
    }
    let (mut low, mut high) = (0.0, width);
    while high - low > 1.0 {
        let middle = f32::midpoint(low, high);
        let (own, lines) = size(Some(middle));
        if lines > height + 0.5 {
            low = middle;
        } else {
            (high, width) = (middle, own);
        }
    }
    [width, height]
}

/// How far down in the drawing the part is: the top of a box or of a text, or the middle of a line. `None` if it is not
/// seen, so that no frame can go around it.
pub(in crate::page) fn top_of(places: &Places, part: ChartPart) -> Option<f32> {
    match part {
        ChartPart::Box(number) => Some(places.boxes.get(number as usize)?.as_ref()?.rect[1]),
        ChartPart::Arrow(number) => {
            let place = places.arrows.get(number as usize)?.as_ref()?;
            let text = place.text.as_ref().map(|text| text.rect[1]);
            text.or_else(|| middle(&place.line).map(|[_, y]| y))
        }
    }
}

/// The part of the drawing that is `part` of the chart with the code `code`. In a drawing of older code, that is the box
/// with the same name.
pub(in crate::page) fn part_in(seen: &Seen, part: ChartPart, code: &str) -> Option<ChartPart> {
    if !seen.is_old {
        return Some(part);
    }
    let ChartPart::Box(number) = part else {
        return None;
    };
    let chart = read(code, &LIMITS).ok()?;
    let name = &*chart.boxes().get(number as usize)?.name;
    let boxes = seen.picture.places.as_ref()?.boxes.iter();
    let mut boxes = (0..).zip(boxes);
    let own = boxes.find(|(_, own)| own.as_ref().is_some_and(|own| *own.name == *name));
    own.map(|(number, _)| ChartPart::Box(number))
}

/// What is added to the drawing of the diagram `id`, which is scaled by `scale`. What is above it ends with what takes the
/// mouse. `own` is there if it has the caret.
pub(in crate::page) fn around_drawing(
    id: BlockId,
    seen: &Seen,
    scale: f32,
    own: Option<Own<'_>>,
) -> Layers {
    let picture = &seen.picture;
    let edge = Some(0.0);
    let layer = || el().pin(edge, edge, edge, edge).instant_changes();
    let (mut below, mut above) = (layer(), layer());
    let mut hidden = 0..0;
    if let (Some(own), Some(places)) = (own, &picture.places) {
        if !seen.is_old {
            above = above.children(places_of(id, places, scale));
        }
        match own.part {
            Some(ChartPart::Box(number)) => {
                if let Some(Some(place)) = places.boxes.get(number as usize) {
                    above = above.child(frame(place.rect, scale, own.color));
                }
            }
            Some(ChartPart::Arrow(number)) => {
                if let Some(Some(place)) = places.arrows.get(number as usize) {
                    below = below.child(line(place, picture.size, scale, own.color));
                    let text = place.text.as_ref();
                    above = above.children(text.map(|text| frame(text.rect, scale, own.color)));
                }
            }
            None => {}
        }
        let field = own
            .part
            .and_then(|part| field_place(picture, part, own.text, scale));
        above = above.children(field.map(|place| (own.field)(&place)));
        if own.is_open {
            hidden = own
                .part
                .and_then(|part| labels_of(places, part))
                .unwrap_or(hidden);
        }
    }
    let under = if seen.is_old {
        Under::Last
    } else {
        Under::Drawing(id)
    };
    Layers {
        below,
        above: above.child(layer().data(under)),
        hidden,
    }
}

/// Which lines of the picture the text of a part is.
fn labels_of(places: &Places, part: ChartPart) -> Option<Range<usize>> {
    let text = match part {
        ChartPart::Box(number) => &places.boxes.get(number as usize)?.as_ref()?.text,
        ChartPart::Arrow(number) => &places.arrows.get(number as usize)?.as_ref()?.text,
    };
    text.as_ref().map(|text| text.labels.clone())
}

/// The name of the place of a box.
pub(super) fn box_key(id: BlockId, number: u32) -> String {
    format!("chart-{id}-box-{number}")
}

/// A place with a name for each part, by which the page scrolls to a box, and tests find it.
fn places_of(id: BlockId, places: &Places, scale: f32) -> Vec<El> {
    let named = |key: String, [left, top, width, height]: [f32; 4]| {
        el().key(key).absolute(left, top).size(width, height)
    };
    let boxes = (0..).zip(&places.boxes);
    let boxes = boxes.filter_map(|(number, place)| {
        let rect = place.as_ref()?.rect;
        Some(named(box_key(id, number), rect.map(|side| side * scale)))
    });
    let arrows = places.arrows.iter().enumerate();
    let arrows = arrows.filter_map(|(number, place)| {
        let [x, y] = middle(&place.as_ref()?.line)?.map(|side| side * scale);
        let [left, top] = [x, y].map(|side| side - ARROW_PLACE / 2.0);
        Some(named(
            format!("chart-{id}-arrow-{number}"),
            [left, top, ARROW_PLACE, ARROW_PLACE],
        ))
    });
    boxes.chain(arrows).collect()
}

fn frame(rect: [f32; 4], scale: f32, color: Color) -> El {
    let [left, top, width, height] = rect.map(|side| side * scale);
    let outside = FRAME_GAP + FRAME_WIDTH;
    el().absolute(left - outside, top - outside)
        .size(width + 2.0 * outside, height + 2.0 * outside)
        .border(FRAME_WIDTH, color)
        .radius(FRAME_RADIUS)
}

/// The line of a selected arrow. It is below the drawing, where the texts and boxes cover it.
fn line(place: &ArrowPlace, size: [f32; 2], scale: f32, color: Color) -> El {
    let points: Vec<_> = place
        .line
        .iter()
        .map(|at| at.map(|side| side * scale))
        .collect();
    let [width, height] = size.map(|side| side * scale);
    let shape = Shape::new().stroke(points, LINE_WIDTH, color);
    canvas(shape).absolute(0.0, 0.0).size(width, height)
}
