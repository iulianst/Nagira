//! Where the boxes and arrows of a flowchart are in its drawing.
//!
//! The SVG of the engine does not say what belongs to which part. The elements that it makes of the same drawing have a
//! key for each. Their fields are hidden, so they can change with the engine: only this module reads them, and it gives
//! nothing when they are not as expected.

use std::collections::HashMap;
use std::mem::size_of;
use std::ops::Range;
use std::slice;

use nagira_markdown::flowchart::{Arrow, ArrowKind, Chart, ChartBox, End, Head, Line, Shape};
use rune::El;
use rune::shape::Op;

use super::picture::Picture;

#[cfg(test)]
mod tests;

type Point = [f32; 2];

/// Where the parts of a flowchart are, in the points of the drawing. In the order of the chart. `None` for a part
/// without a place, which the mouse cannot select.
#[derive(Clone, Debug)]
pub(crate) struct Places {
    pub(crate) boxes: Vec<Option<BoxPlace>>,
    pub(crate) arrows: Vec<Option<ArrowPlace>>,
}

#[derive(Clone, Debug)]
pub(crate) struct BoxPlace {
    pub(crate) name: Box<str>,
    /// The left top corner, the width and the height of all that is drawn of it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a click is looked for with it later")
    )]
    pub(crate) rect: [f32; 4],
    /// Its outline, or the corners of `rect`.
    pub(crate) outline: Vec<Point>,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the field over it is placed with it later")
    )]
    pub(crate) text: Option<TextPlace>,
}

#[derive(Clone, Debug)]
pub(crate) struct ArrowPlace {
    /// The names of its ends in the code. That can be a subgraph.
    pub(crate) from: Box<str>,
    pub(crate) to: Box<str>,
    /// Its line from start to end, without the heads. It goes on under the text. Empty for an arrow that is not seen.
    pub(crate) line: Vec<Point>,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the field over it is placed with it later")
    )]
    pub(crate) text: Option<TextPlace>,
}

/// A text of the drawing, and which lines of the picture it is.
#[derive(Clone, Debug)]
pub(crate) struct TextPlace {
    pub(crate) rect: [f32; 4],
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the field over it hides them later")
    )]
    pub(crate) labels: Range<usize>,
}

/// Where the parts of `chart` are in `picture`, which was made of the same drawing as `tree`. `None` if the engine has
/// other boxes and arrows than `chart`.
pub(super) fn places(tree: &El, chart: &Chart, picture: &Picture) -> Option<Places> {
    let mut drawn = Drawn::of(tree, picture).ok()?;
    let boxes = chart.boxes().iter().map(|own| drawn.take_box(own));
    let boxes = boxes.collect::<Result<_, _>>().ok()?;
    let mut repeats = HashMap::new();
    let arrows = chart.arrows().iter().map(|arrow| {
        let ends = [(arrow.from, false), (arrow.to, true)];
        let [from, to] = ends.map(|(end, is_first)| drawn_end(chart, end, is_first));
        let (from, to) = (&*from.ok_or(Unlike)?.name, &*to.ok_or(Unlike)?.name);
        let repeat = repeats.entry((from, to)).or_insert(0_u32);
        let key = match *repeat {
            0 => format!("e:{from}>{to}"),
            count => format!("e:{from}>{to}~{count}"),
        };
        *repeat += 1;
        drawn.take_arrow(chart, arrow, &key)
    });
    let arrows = arrows.collect::<Result<_, _>>().ok()?;
    drawn.is_all_taken().then_some(Places { boxes, arrows })
}

/// The box that an arrow is drawn to: for a subgraph the first one in it, or the last one if the arrow starts there.
pub(super) fn drawn_end(chart: &Chart, end: End, is_first: bool) -> Option<&ChartBox> {
    let subgraph = match end {
        End::Box(number) => return chart.boxes().get(number as usize),
        End::Subgraph(number) => number,
    };
    let is_in = |own: &&ChartBox| {
        let parent = |&own: &u32| chart.subgraphs().get(own as usize)?.parent;
        std::iter::successors(own.subgraph, parent).any(|own| own == subgraph)
    };
    let mut inner = chart.boxes().iter().filter(is_in);
    if is_first {
        inner.next()
    } else {
        inner.next_back()
    }
}

/// The drawing is not that of the chart, or the engine has changed.
struct Unlike;

/// The lines and areas of a part.
#[derive(Default)]
struct Ink {
    /// The areas, and the lines that end where they start.
    areas: Vec<Vec<Point>>,
    lines: Vec<Vec<Point>>,
}

/// All that is drawn, by the keys of the engine.
#[derive(Default)]
struct Drawn<'a> {
    ink: HashMap<&'a str, Ink>,
    texts: HashMap<&'a str, TextPlace>,
}

impl<'a> Drawn<'a> {
    fn of(tree: &'a El, picture: &Picture) -> Result<Self, Unlike> {
        let mut drawn = Self::default();
        let mut texts = picture.texts.iter();
        drawn.add(tree, picture, &mut texts)?;
        if texts.next().is_some() {
            return Err(Unlike);
        }
        Ok(drawn)
    }

    /// Adds `el` and all in it. `texts` are those of the picture that are not taken yet: it has them in the same order.
    fn add(
        &mut self,
        el: &'a El,
        picture: &Picture,
        texts: &mut slice::Iter<'_, Range<usize>>,
    ) -> Result<(), Unlike> {
        if let Some(key) = el.key.as_deref() {
            if let Some(ink) = ink(el, picture.origin)? {
                let own = self.ink.entry(key).or_default();
                own.areas.extend(ink.areas);
                own.lines.extend(ink.lines);
            } else if el.text.is_none() && el.children.is_empty() {
                // A shape of lines alone has none when its style makes them 0 wide.
                self.ink.entry(key).or_default();
            } else if key != "title" && has_text(el) {
                let labels = texts.next().ok_or(Unlike)?;
                self.texts
                    .insert(key, text_place(picture, labels).ok_or(Unlike)?);
            }
        }
        let mut children = el.children.iter();
        children.try_for_each(|child| self.add(child, picture, texts))
    }

    /// The place of a box. An error if the engine has no such box.
    fn take_box(&mut self, own: &ChartBox) -> Result<Option<BoxPlace>, Unlike> {
        let key = format!("n:{}", own.name);
        let text = self.take_text(&key);
        let ink = self.ink.remove(&*key);
        // This shape has only a text, which can be blank.
        let is_text = own.shape == Shape::Named("text".to_owned());
        if ink.is_none() && !is_text {
            return Err(Unlike);
        }
        let ink = ink.unwrap_or_default();
        if ink.areas.is_empty() && ink.lines.is_empty() && text.is_none() {
            return Ok(None);
        }
        let points = ink.areas.iter().chain(&ink.lines).flatten().copied();
        let rect = bounds(points.chain(text.iter().flat_map(|text| corners(text.rect))));
        let is_around = |area: &Vec<Point>| {
            let sides = bounds(area.iter().copied()).into_iter().zip(rect);
            sides.into_iter().all(|(own, all)| (own - all).abs() < 0.5)
        };
        let outline = ink.areas.into_iter().find(is_around);
        Ok(Some(BoxPlace {
            name: own.name.as_str().into(),
            rect,
            outline: outline.unwrap_or_else(|| corners(rect).to_vec()),
            text,
        }))
    }

    /// The place of the arrow with this key. An error if the engine does not draw it, but should.
    fn take_arrow(
        &mut self,
        chart: &Chart,
        arrow: &Arrow,
        key: &str,
    ) -> Result<Option<ArrowPlace>, Unlike> {
        let text = self.take_text(key);
        let ink = self.ink.remove(key);
        let line = if arrow.kind.line == Line::Unseen {
            Vec::new()
        } else {
            shaft(ink.ok_or(Unlike)?.lines, arrow.kind)
        };
        if line.is_empty() && text.is_none() {
            return Ok(None);
        }
        Ok(Some(ArrowPlace {
            from: name(chart, arrow.from).ok_or(Unlike)?,
            to: name(chart, arrow.to).ok_or(Unlike)?,
            line,
            text,
        }))
    }

    fn take_text(&mut self, key: &str) -> Option<TextPlace> {
        self.texts.remove(&*format!("{key}.t0"))
    }

    /// Whether nothing of a box or an arrow is left.
    fn is_all_taken(&self) -> bool {
        let is_part = |key: &&str| key.starts_with("n:") || key.starts_with("e:");
        !self.ink.keys().chain(self.texts.keys()).any(is_part)
    }
}

impl Places {
    /// How much memory they take.
    pub(super) fn bytes(&self) -> usize {
        let boxes = self.boxes.iter().flatten();
        let boxes = boxes.map(|own| own.name.len() + size_of::<Point>() * own.outline.len());
        let arrows = self.arrows.iter().flatten();
        let arrows =
            arrows.map(|own| own.from.len() + own.to.len() + size_of::<Point>() * own.line.len());
        boxes.chain(arrows).sum::<usize>()
            + size_of::<Option<BoxPlace>>() * self.boxes.len()
            + size_of::<Option<ArrowPlace>>() * self.arrows.len()
    }
}

/// What `el` itself draws, moved by `origin`. An error for a form that the engine does not use today.
fn ink(el: &El, origin: Point) -> Result<Option<Ink>, Unlike> {
    let cold = el.vis.cold.get();
    let shape = cold.and_then(|cold| cold.rare.get()?.shape.as_ref());
    let (Some(cold), Some(shape)) = (cold, shape) else {
        return Ok(None);
    };
    let [x, y] = [0, 1].map(|axis| cold.offset[axis] + origin[axis]);
    let moved = |points: &[Point]| points.iter().map(|at| [at[0] + x, at[1] + y]).collect();
    let mut ink = Ink::default();
    for op in &shape.ops {
        match op {
            Op::Fill { points, .. }
            | Op::Stroke {
                points,
                closed: true,
                ..
            } => ink.areas.push(moved(points)),
            Op::Stroke { points, .. } => ink.lines.push(moved(points)),
            Op::Segment { a, b, .. } => ink.lines.push(moved(&[*a, *b])),
            _ => return Err(Unlike),
        }
    }
    Ok(Some(ink))
}

/// Whether the SVG has the text of `el`: the engine leaves out one that would not be seen.
fn has_text(el: &El) -> bool {
    let is_blank = |sign: char| sign.is_whitespace() || sign < ' ';
    el.text
        .as_ref()
        .is_some_and(|text| text.color.a > 1e-4 && !text.content.chars().all(is_blank))
}

fn text_place(picture: &Picture, labels: &Range<usize>) -> Option<TextPlace> {
    let lines = picture.labels.get(labels.clone())?.iter();
    let points = lines.flat_map(|line| {
        let [x, y] = line.at;
        corners([x, y, line.width, line.height])
    });
    Some(TextPlace {
        rect: bounds(points),
        labels: labels.clone(),
    })
}

/// The line of an arrow in one piece. It is drawn in several, for its dashes and around texts. The two lines of a cross at
/// an end are drawn behind them.
fn shaft(mut lines: Vec<Vec<Point>>, kind: ArrowKind) -> Vec<Point> {
    let heads = [kind.start, kind.end].into_iter();
    let crosses = heads.filter(|&head| head == Head::Cross).count();
    lines.truncate(lines.len().saturating_sub(2 * crosses));
    lines.concat()
}

/// The name of what an arrow starts or ends at.
fn name(chart: &Chart, end: End) -> Option<Box<str>> {
    let name = match end {
        End::Box(number) => Some(&chart.boxes().get(number as usize)?.name),
        End::Subgraph(number) => chart.subgraphs().get(number as usize)?.name.as_ref(),
    };
    name.map(|name| name.as_str().into())
}

/// The smallest rectangle around `points`.
fn bounds(points: impl Iterator<Item = Point>) -> [f32; 4] {
    let none = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let [left, top, right, bottom] = points.fold(none, |[left, top, right, bottom], [x, y]| {
        [left.min(x), top.min(y), right.max(x), bottom.max(y)]
    });
    [left, top, right - left, bottom - top]
}

fn corners([x, y, width, height]: [f32; 4]) -> [Point; 4] {
    let [right, bottom] = [x + width, y + height];
    [[x, y], [right, y], [right, bottom], [x, bottom]]
}
