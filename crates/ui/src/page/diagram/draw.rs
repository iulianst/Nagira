//! What the caret adds to the drawing of a diagram: the frame of the part that is selected.

use nagira_core::BlockId;
use nagira_markdown::flowchart::{ChartPart, read};
use rune::{Color, El, Shape, canvas, el};

use super::find::middle;
use crate::diagrams::{ArrowPlace, LIMITS, Places, Seen};
use crate::page::mouse::Under;

/// How wide the line of the frame of a part is, in points. It does not scale with the drawing.
pub(super) const FRAME_WIDTH: f32 = 2.0;

/// How far that is outside the part, in points.
pub(super) const FRAME_GAP: f32 = 2.0;

const FRAME_RADIUS: f32 = 4.0;

/// How wide a selected line is, in points.
const LINE_WIDTH: f32 = 6.0;

/// The size of the place that stands for an arrow, in points.
const ARROW_PLACE: f32 = 8.0;

/// The caret in a diagram.
#[derive(Clone, Copy)]
pub(in crate::page) struct Own {
    /// The part that is selected. Without one the caret is on the diagram.
    pub(in crate::page) part: Option<ChartPart>,
    pub(in crate::page) color: Color,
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

/// What is below and above the drawing of the diagram `id`, which is scaled by `scale`. The last one takes the mouse.
/// `own` is there if it has the caret.
pub(in crate::page) fn around_drawing(
    id: BlockId,
    seen: &Seen,
    scale: f32,
    own: Option<Own>,
) -> [El; 2] {
    let picture = &seen.picture;
    let edge = Some(0.0);
    let layer = || el().pin(edge, edge, edge, edge).instant_changes();
    let (mut below, mut above) = (layer(), layer());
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
    }
    let under = if seen.is_old {
        Under::Last
    } else {
        Under::Drawing(id)
    };
    [below, above.child(layer().data(under))]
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
