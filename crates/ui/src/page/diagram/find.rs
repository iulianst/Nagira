//! Which part of a drawn flowchart is at a point.

use std::cmp::Ordering;

use nagira_markdown::flowchart::{ChartPart, Direction};

use crate::diagrams::{BoxPlace, Places};

/// How far from a line a click still hits it, in points of the screen.
const REACH: f32 = 6.0;

/// How wide the plus on a large box is, in points of the screen. One half of it is in the room around the drawing.
const PLUS_SIZE: f32 = 16.0;

/// How far off a box is at least to be on a side, in points of the drawing. The middles of boxes in one column or row can
/// differ by less.
const LEAST_OFF: f32 = 1.0;

type Point = [f32; 2];

/// Where to look from a part.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Side {
    Up,
    Down,
    Left,
    Right,
}

/// What is at a point of the drawing, which is scaled by `scale`: a box, else the text of an arrow, else the nearest line
/// of one within reach.
pub(super) fn part_at(places: &Places, at: Point, scale: f32) -> Option<ChartPart> {
    let boxes = (0..).zip(&places.boxes);
    let mut boxes = boxes.filter_map(|(number, place)| Some((number, place.as_ref()?)));
    if let Some((number, _)) = boxes.find(|(_, place)| is_inside(&place.outline, at)) {
        return Some(ChartPart::Box(number));
    }
    let arrows = || (0..).zip(&places.arrows);
    let has_text_at = |(_, text): &(u32, [f32; 4])| is_in_rect(*text, at);
    let mut texts =
        arrows().filter_map(|(number, place)| Some((number, place.text.as_ref()?.rect)));
    if let Some((number, _)) = texts.find(has_text_at) {
        return Some(ChartPart::Arrow(number));
    }
    let far = |(number, line): (u32, &[Point])| {
        let sides = line.windows(2).map(|ends| distance(ends[0], ends[1], at));
        Some((number, sides.min_by(f32::total_cmp)?))
    };
    let lines = arrows().filter_map(|(number, place)| far((number, &place.line)));
    let nearest = lines.min_by(|a, b| a.1.total_cmp(&b.1));
    let hit = nearest.filter(|(_, distance)| *distance * scale <= REACH);
    hit.map(|(number, _)| ChartPart::Arrow(number))
}

fn is_in_rect([left, top, width, height]: [f32; 4], [x, y]: Point) -> bool {
    left <= x && x <= left + width && top <= y && y <= top + height
}

/// Whether a point is inside an outline: a line from it to the right crosses that an odd number of times.
fn is_inside(outline: &[Point], [x, y]: Point) -> bool {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let crossed = ends.filter(|&(&[x1, y1], &[x2, y2])| {
        (y1 > y) != (y2 > y) && x < x1 + (y - y1) / (y2 - y1) * (x2 - x1)
    });
    crossed.count() % 2 == 1
}

/// How far a point is from the line between two others.
fn distance(from: Point, to: Point, at: Point) -> f32 {
    let [dx, dy] = [to[0] - from[0], to[1] - from[1]];
    let [x, y] = [at[0] - from[0], at[1] - from[1]];
    let length = dx * dx + dy * dy;
    let share = if length > 0.0 {
        ((x * dx + y * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - share * dx).hypot(y - share * dy)
}

/// The middle of a line by its length.
pub(super) fn middle(line: &[Point]) -> Option<Point> {
    let length = |ends: &[Point]| (ends[1][0] - ends[0][0]).hypot(ends[1][1] - ends[0][1]);
    let mut left = line.windows(2).map(length).sum::<f32>() / 2.0;
    for ends in line.windows(2) {
        let own = length(ends);
        if left <= own {
            let share = if own > 0.0 { left / own } else { 0.0 };
            let between = |side: usize| ends[0][side] + share * (ends[1][side] - ends[0][side]);
            return Some([between(0), between(1)]);
        }
        left -= own;
    }
    line.last().copied()
}

/// The middle of a part of the drawing.
pub(super) fn middle_of(places: &Places, part: ChartPart) -> Option<Point> {
    match part {
        ChartPart::Box(number) => {
            let own = places.boxes.get(number as usize)?.as_ref();
            own.map(BoxPlace::middle)
        }
        ChartPart::Arrow(number) => {
            let place = places.arrows.get(number as usize)?;
            let text = || place.text.as_ref().map(|text| middle_of_rect(text.rect));
            middle(&place.line).or_else(text)
        }
    }
}

/// The name of the box that is nearest to `from`, of those on that side, or of all, for which `is_left` holds. On a side,
/// what a box is off the straight way counts twice.
pub(super) fn nearest(
    places: &Places,
    from: Point,
    side: Option<Side>,
    is_left: impl Fn(&str) -> bool,
) -> Option<&str> {
    let left = places
        .boxes
        .iter()
        .flatten()
        .filter(|own| is_left(&own.name));
    let far = |own: &BoxPlace| {
        let [x, y] = own.middle();
        let [x, y] = [x - from[0], y - from[1]];
        let (along, across) = match side {
            None => return Some(x.hypot(y)),
            Some(Side::Up) => (-y, x),
            Some(Side::Down) => (y, x),
            Some(Side::Left) => (-x, y),
            Some(Side::Right) => (x, y),
        };
        (along > LEAST_OFF).then(|| along + 2.0 * across.abs())
    };
    let left = left.filter_map(|own| Some((own, far(own)?)));
    let nearest = left.min_by(|a, b| a.1.total_cmp(&b.1));
    nearest.map(|(own, _)| &*own.name)
}

/// The side to which a chart runs at the box `own` as it is drawn. Each arrow counts for where its end is in height and in
/// width, by the middles of its boxes, or by its line if an end is a subgraph, and two in opposite directions cancel each other out: the boxes behind one spread to both
/// sides, and can be farther apart than the rows. Only arrows in the scope of `own` count, since a subgraph can run to
/// another side than the chart. If neither way wins, it is the direction of the code, which alone does not tell: the
/// engine turns a wide chart around.
pub(super) fn runs(places: &Places, own: &BoxPlace) -> Side {
    let middle = |name: &str| {
        let mut boxes = places.boxes.iter().flatten();
        boxes.find(|end| *end.name == *name).map(BoxPlace::middle)
    };
    let way = |off: f32| i32::from(off > LEAST_OFF) - i32::from(off < -LEAST_OFF);
    let (mut across, mut down) = (0, 0);
    for arrow in places
        .arrows
        .iter()
        .filter(|arrow| arrow.scope == own.scope)
    {
        let boxes = middle(&arrow.from).zip(middle(&arrow.to));
        let line = || Some((*arrow.line.first()?, *arrow.line.last()?));
        if let Some((from, to)) = boxes.or_else(line) {
            across += way(to[0] - from[0]);
            down += way(to[1] - from[1]);
        }
    }
    match across.abs().cmp(&down.abs()) {
        Ordering::Greater if across > 0 => Side::Right,
        Ordering::Greater => Side::Left,
        Ordering::Less if down > 0 => Side::Down,
        Ordering::Less => Side::Up,
        Ordering::Equal => match own.direction {
            Direction::Up => Side::Up,
            Direction::Down => Side::Down,
            Direction::Left => Side::Left,
            Direction::Right => Side::Right,
        },
    }
}

/// How wide the plus on a box of this size is, which has its middle on a side of that, in points of the screen. The half of
/// it that is on the box covers a quarter of that at most.
pub(super) fn plus_size([width, height]: [f32; 2]) -> f32 {
    PLUS_SIZE.min((width * height / 2.0).sqrt())
}

/// The middle of this side of a box, where a new one goes on from it.
pub(super) fn handle([left, top, width, height]: [f32; 4], side: Side) -> Point {
    let [x, y] = middle_of_rect([left, top, width, height]);
    match side {
        Side::Up => [x, top],
        Side::Down => [x, top + height],
        Side::Left => [left, y],
        Side::Right => [left + width, y],
    }
}

pub(super) fn middle_of_rect([left, top, width, height]: [f32; 4]) -> Point {
    [left + width / 2.0, top + height / 2.0]
}

impl BoxPlace {
    fn middle(&self) -> Point {
        middle_of_rect(self.rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagrams::{ArrowPlace, TextPlace};

    fn rect([left, top, width, height]: [f32; 4]) -> Vec<Point> {
        let (right, bottom) = (left + width, top + height);
        vec![[left, top], [right, top], [right, bottom], [left, bottom]]
    }

    fn own_box(place: [f32; 4], outline: Vec<Point>) -> BoxPlace {
        BoxPlace {
            name: "A".into(),
            rect: place,
            outline,
            text: None,
            scope: None,
            direction: Direction::Down,
        }
    }

    fn arrow(line: &[Point], text: Option<[f32; 4]>) -> ArrowPlace {
        ArrowPlace {
            from: "A".into(),
            to: "B".into(),
            scope: None,
            line: line.to_vec(),
            text: text.map(|rect| TextPlace { rect, labels: 0..1 }),
        }
    }

    #[test]
    fn what_a_point_hits() {
        let diamond = vec![[100.0, 0.0], [120.0, 20.0], [100.0, 40.0], [80.0, 20.0]];
        let places = Places {
            boxes: vec![
                Some(own_box(
                    [0.0, 0.0, 40.0, 40.0],
                    rect([0.0, 0.0, 40.0, 40.0]),
                )),
                None,
                Some(own_box([80.0, 0.0, 40.0, 40.0], diamond)),
            ],
            arrows: vec![
                // Over the first box, and on to the right.
                arrow(&[[20.0, 20.0], [200.0, 20.0]], None),
                // Two lines that are 4 points apart.
                arrow(&[[0.0, 100.0], [200.0, 100.0]], None),
                arrow(
                    &[[0.0, 104.0], [200.0, 104.0]],
                    Some([90.0, 92.0, 20.0, 24.0]),
                ),
                arrow(&[], None),
                // Not seen, but for its text.
                arrow(&[], Some([0.0, 200.0, 20.0, 20.0])),
                arrow(&[[0.0, 300.0], [50.0, 300.0], [50.0, 350.0]], None),
            ],
        };
        let own = |number| Some(ChartPart::Box(number));
        let line = |number| Some(ChartPart::Arrow(number));
        for (at, scale, expected) in [
            ([1.0, 1.0], 1.0, own(0)),
            ([30.0, 20.0], 1.0, own(0)),
            ([60.0, 20.0], 1.0, line(0)),
            ([60.0, 25.9], 1.0, line(0)),
            ([60.0, 26.1], 1.0, None),
            // 6 points on the screen.
            ([60.0, 31.9], 0.5, line(0)),
            ([60.0, 22.1], 3.0, None),
            ([100.0, 20.0], 1.0, own(2)),
            // In the corner of its rectangle, but not in the diamond.
            ([82.0, 2.0], 1.0, None),
            ([20.0, 101.9], 1.0, line(1)),
            ([20.0, 102.1], 1.0, line(2)),
            // The text is over both.
            ([100.0, 100.0], 1.0, line(2)),
            ([10.0, 210.0], 1.0, line(4)),
            ([10.0, 230.0], 1.0, None),
            ([50.0, 340.0], 1.0, line(5)),
            ([50.0, 357.0], 1.0, None),
        ] {
            assert_eq!(part_at(&places, at, scale), expected, "{at:?} at {scale}");
        }
    }

    #[test]
    fn the_nearest_box() {
        let own = |name: &str, x: f32, y: f32| BoxPlace {
            name: name.into(),
            ..own_box([x - 10.0, y - 10.0, 20.0, 20.0], Vec::new())
        };
        let boxes = [
            own("middle", 0.0, 0.0),
            own("up", 5.0, -100.0),
            own("down", 0.0, 100.0),
            own("left", -100.0, 0.0),
            own("right", 100.0, 10.0),
            // Nearer, but far off the way.
            own("aside", 60.0, 50.0),
        ];
        let places = Places {
            boxes: boxes.into_iter().map(Some).chain([None]).collect(),
            arrows: Vec::new(),
        };
        let find = |from, side| nearest(&places, from, side, |_| true);
        for (side, name) in [
            (Side::Up, "up"),
            (Side::Down, "down"),
            (Side::Left, "left"),
            (Side::Right, "right"),
        ] {
            assert_eq!(find([0.0, 0.0], Some(side)), Some(name), "{side:?}");
        }
        assert_eq!(find([0.0, 0.0], None), Some("middle"));
        assert_eq!(find([5.0, -100.0], Some(Side::Up)), None);
        // From the middle of a line, beside the boxes.
        assert_eq!(find([-50.0, 0.0], Some(Side::Right)), Some("middle"));
        let right = nearest(&places, [0.0, 0.0], Some(Side::Right), |name| {
            name != "right"
        });
        assert_eq!(right, Some("aside"));
    }

    #[test]
    fn a_handle_is_on_the_middle_of_a_side() {
        for (side, at) in [
            (Side::Up, [30.0, 20.0]),
            (Side::Down, [30.0, 60.0]),
            (Side::Left, [10.0, 40.0]),
            (Side::Right, [50.0, 40.0]),
        ] {
            assert_eq!(handle([10.0, 20.0, 40.0, 40.0], side), at, "{side:?}");
        }
    }

    #[test]
    fn the_handle_covers_a_quarter_at_most() {
        for (width, height) in [
            (10.0, 10.0),
            (10.0, 100.0),
            (40.0, 20.0),
            (90.0, 40.0),
            (300.0, 100.0),
        ] {
            let [width, height] = [width, height].map(|side: f32| side * 0.5);
            let size = plus_size([width, height]);
            assert!(0.0 < size && size <= PLUS_SIZE);
            for (side, depth) in [(width, height), (height, width)] {
                let covered = size.min(side) * (size / 2.0).min(depth);
                assert!(
                    covered <= width * height / 4.0 + 0.001,
                    "{width} x {height}"
                );
            }
        }
        assert_eq!(plus_size([150.0, 50.0]), PLUS_SIZE);
    }

    #[test]
    fn the_middle_of_a_line() {
        assert_eq!(middle(&[]), None);
        assert_eq!(middle(&[[1.0, 2.0]]), Some([1.0, 2.0]));
        let bent = [[0.0, 0.0], [10.0, 0.0], [10.0, 30.0]];
        assert_eq!(middle(&bent), Some([10.0, 10.0]));
    }
}
