//! What the caret adds to the drawing of a diagram: the frame of the part that is selected, and the field with its text.

use nagira_core::BlockId;
use nagira_markdown::flowchart::{Arrow, Chart, ChartPart, End, read};
use rune::text::measure;
use rune::{Color, El, Shape, TextStyle, canvas, el};

use super::find::{handle, middle, middle_of_rect, plus_size, runs};
use crate::diagrams::{ArrowPlace, LIMITS, Places, Seen, TextPlace, end_name, scaled, text_font};
use crate::page::mouse::Under;
use crate::view::diagrams::Layers;

/// How wide the line of the frame of a part is, in points. It does not scale with the drawing.
pub(super) const FRAME_WIDTH: f32 = 2.0;

/// How far that is outside the part, in points.
pub(super) const FRAME_GAP: f32 = 2.0;

const FRAME_RADIUS: f32 = 4.0;

/// How wide a selected line is, in points.
const LINE_WIDTH: f32 = 6.0;

/// The size of the place that stands for an arrow without a text, in points.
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
    /// Where a selected box has its field that is not in the drawing yet, in points of the drawing.
    pub(in crate::page) new: Option<[f32; 2]>,
    pub(in crate::page) color: Color,
    /// What the field of the part shows.
    pub(in crate::page) text: &'a str,
    /// Whether the field shows it, and not the picture.
    pub(in crate::page) is_shown: bool,
    /// Builds the field of the part.
    pub(in crate::page) field: &'a dyn Fn(&FieldPlace) -> El,
    /// Builds the plus on a box, in this size. `None` while a text is open.
    pub(in crate::page) plus: Option<&'a dyn Fn(ChartPart, f32) -> El>,
}

/// Where the field of a part is, in points from the corner of the drawing, and how it looks.
pub(in crate::page) struct FieldPlace {
    pub(in crate::page) left: f32,
    pub(in crate::page) top: f32,
    pub(in crate::page) width: f32,
    pub(in crate::page) font: TextStyle,
    /// `None` for the usual one.
    pub(in crate::page) color: Option<Color>,
    /// Whether something else can be under it, as the line of an arrow without a text.
    pub(in crate::page) has_ground: bool,
}

/// The place of the field of `part`, whose text is now `text`. It is over the text in the drawing, which is scaled by
/// `scale`. `None` if the drawing does not have the part.
fn field_place(seen: &Seen, part: ChartPart, text: &str, scale: f32) -> Option<FieldPlace> {
    let picture = &seen.picture;
    // The next one waits for a pause, and the text grows over this one until then.
    let is_late = seen.is_old && picture.is_very_large();
    let places = picture.places.as_ref()?;
    let shown = text_of(places, part);
    let at = match (shown, part) {
        (Some(text), _) => middle_of_rect(text.rect),
        (None, ChartPart::Box(number)) => {
            middle_of_rect(places.boxes.get(number as usize)?.as_ref()?.rect)
        }
        (None, ChartPart::Arrow(number)) => middle(&places.arrows.get(number as usize)?.line)?,
    };
    let look = shown.and_then(|text| picture.look_of(&text.labels));
    let is_arrow = matches!(part, ChartPart::Arrow(_));
    let mut font = text_font(is_arrow);
    let code = look.as_ref().and_then(|look| look.code);
    if let Some(size) = code {
        font = TextStyle { size, ..font }.mono();
    }
    Some(FieldPlace {
        color: look.map(|look| look.color),
        has_ground: is_arrow && shown.is_none() || is_late,
        ..field_at(at, text, font, code.is_some(), scale)
    })
}

/// The field with `text` whose middle is at this point of the drawing.
fn field_at(at: [f32; 2], text: &str, font: TextStyle, is_code: bool, scale: f32) -> FieldPlace {
    let [x, y] = at.map(|side| side * scale);
    let [width, height] = size_of(text, font, is_code);
    let width = (width + CARET_ROOM) * scale + CARET_ROOM;
    FieldPlace {
        left: x - width / 2.0,
        top: y - height * scale / 2.0,
        width,
        font: scaled(font, scale),
        color: None,
        has_ground: true,
    }
}

/// Where a box has its field that the drawing lacks: on the side of the box that an arrow comes from, to which the chart
/// runs. If the drawing lacks that one too, since both were made at once, it is the one before. `None` if there is none.
/// `code` is that of now.
pub(in crate::page) fn place_of_new(seen: &Seen, part: ChartPart, code: &str) -> Option<[f32; 2]> {
    let ChartPart::Box(mut number) = part else {
        return None;
    };
    let chart = read(code, &LIMITS).ok()?;
    let places = seen.picture.places.as_ref()?;
    let drawn = |from: u32| {
        let name = &*chart.boxes().get(from as usize)?.name;
        let mut drawn = places.boxes.iter().flatten();
        drawn.find(|own| *own.name == *name).map(|own| own.rect)
    };
    loop {
        let arrows = chart.arrows().iter();
        let mut before = arrows.filter_map(|arrow| match (arrow.from, arrow.to) {
            (End::Box(from), End::Box(to)) if to == number => Some(from),
            _ => None,
        });
        if let Some(rect) = before.clone().find_map(drawn) {
            return Some(handle(rect, runs(places)));
        }
        // A new box is behind the one that it was made from. So this also ends in a circle.
        number = before.find(|from| *from < number)?;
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
            let place = places.arrows.get(number as usize)?;
            let text = place.text.as_ref().map(|text| text.rect[1]);
            text.or_else(|| middle(&place.line).map(|[_, y]| y))
        }
    }
}

/// The part of the drawing that is `part` of the chart with the code `code`. In a drawing of older code, that is the box
/// with the same name, or the arrow between the same ends, counted among those. If one of those came or
/// went, nobody knows which it is.
pub(in crate::page) fn part_in(seen: &Seen, part: ChartPart, code: &str) -> Option<ChartPart> {
    if !seen.is_old {
        return Some(part);
    }
    drawn_part(seen, part, &read(code, &LIMITS).ok()?)
}

/// The same for the chart of that code.
pub(super) fn drawn_part(seen: &Seen, part: ChartPart, chart: &Chart) -> Option<ChartPart> {
    if !seen.is_old {
        return Some(part);
    }
    let places = seen.picture.places.as_ref()?;
    match part {
        ChartPart::Box(number) => {
            let name = &*chart.boxes().get(number as usize)?.name;
            let mut boxes = (0..).zip(&places.boxes);
            let own = boxes.find(|(_, own)| own.as_ref().is_some_and(|own| *own.name == *name));
            own.map(|(number, _)| ChartPart::Box(number))
        }
        ChartPart::Arrow(number) => {
            let ends = |own: &Arrow| [own.from, own.to].map(|end| end_name(chart, end));
            let arrows = chart.arrows();
            let own = ends(arrows.get(number as usize)?);
            let count = |arrows: &[Arrow]| arrows.iter().filter(|other| ends(other) == own).count();
            let drawn = (0..).zip(&places.arrows);
            let alike = drawn.filter(|(_, place)| {
                [&place.from, &place.to].map(Some) == own.each_ref().map(Option::as_ref)
            });
            let alike: Vec<u32> = alike.map(|(number, _)| number).collect();
            let place = alike.get(count(&arrows[..number as usize]));
            let place = place.filter(|_| alike.len() == count(arrows));
            place.map(|&number| ChartPart::Arrow(number))
        }
    }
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
    let mut plus = None;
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
                if let Some(place) = places.arrows.get(number as usize) {
                    below = below.child(line(place, picture.size, scale, own.color));
                    let text = place.text.as_ref();
                    above = above.children(text.map(|text| frame(text.rect, scale, own.color)));
                }
            }
            None => {}
        }
        let is_current = !seen.is_old && seen.failure.is_none();
        plus = own
            .part
            .zip(own.plus)
            .filter(|_| is_current)
            .and_then(|(part, plus)| plus_on(places, part, scale, plus));
        let of_part = |part| field_place(seen, part, own.text, scale);
        let of_new = |at| field_at(at, own.text, text_font(false), false, scale);
        let field = own.part.and_then(of_part);
        let field = field.or_else(|| own.new.map(of_new));
        above = above.children(field.map(|place| (own.field)(&place)));
        if own.is_shown {
            hidden = own
                .part
                .and_then(|part| text_of(places, part))
                .map_or(hidden, |text| text.labels.clone());
        }
    }
    let under = if seen.is_old {
        Under::Last
    } else {
        Under::Drawing(id)
    };
    Layers {
        below,
        // The plus is above what takes the mouse for the drawing.
        above: above.child(layer().data(under)).children(plus),
        hidden,
    }
}

/// The plus on the side of a box to which the chart runs. An arrow has none.
fn plus_on(
    places: &Places,
    part: ChartPart,
    scale: f32,
    plus: impl Fn(ChartPart, f32) -> El,
) -> Option<El> {
    let ChartPart::Box(number) = part else {
        return None;
    };
    let rect = places.boxes.get(number as usize)?.as_ref()?.rect;
    let rect = rect.map(|side| side * scale);
    let [x, y] = handle(rect, runs(places));
    let size = plus_size([rect[2], rect[3]]);
    let [left, top] = [x, y].map(|side| side - size / 2.0);
    Some(plus(part, size).absolute(left, top).size(size, size))
}

/// The text of a part in the drawing.
fn text_of(places: &Places, part: ChartPart) -> Option<&TextPlace> {
    let text = match part {
        ChartPart::Box(number) => &places.boxes.get(number as usize)?.as_ref()?.text,
        ChartPart::Arrow(number) => &places.arrows.get(number as usize)?.text,
    };
    text.as_ref()
}

/// The name of the place of a part.
pub(super) fn part_key(id: BlockId, part: ChartPart) -> String {
    match part {
        ChartPart::Box(number) => format!("chart-{id}-box-{number}"),
        ChartPart::Arrow(number) => format!("chart-{id}-arrow-{number}"),
    }
}

/// A place with a name for each part, by which the page scrolls to it, and tests find it.
fn places_of(id: BlockId, places: &Places, scale: f32) -> Vec<El> {
    let named = |key: String, [left, top, width, height]: [f32; 4]| {
        el().key(key).absolute(left, top).size(width, height)
    };
    let boxes = (0..).zip(&places.boxes);
    let boxes = boxes.filter_map(|(number, place)| {
        let rect = place.as_ref()?.rect;
        let key = part_key(id, ChartPart::Box(number));
        Some(named(key, rect.map(|side| side * scale)))
    });
    let arrows = (0..).zip(&places.arrows);
    let arrows = arrows.filter_map(|(number, place)| {
        let part = ChartPart::Arrow(number);
        let rect = if let Some(text) = &place.text {
            text.rect.map(|side| side * scale)
        } else {
            let at = middle(&place.line)?;
            let [left, top] = at.map(|side| side * scale - ARROW_PLACE / 2.0);
            [left, top, ARROW_PLACE, ARROW_PLACE]
        };
        Some(named(part_key(id, part), rect))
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
