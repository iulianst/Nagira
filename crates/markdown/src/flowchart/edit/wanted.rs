//! What a chart says, to compare the one that came out with the one that is wanted.

use std::collections::HashMap;

use nagira_core::ByteRange;

use super::numbers::number_at;
use super::{link_items, slice};
use crate::flowchart::label::is_markdown;
use crate::flowchart::lines::keyword;
use crate::flowchart::statement::Kind;
use crate::flowchart::{
    ArrowKind, Chart, ChartBox, ChartPart, Direction, End, Head, Line, Shape, Subgraph,
};

/// All that a chart says, without the places in the code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Meaning<'a> {
    direction: Direction,
    boxes: Vec<BoxMeaning<'a>>,
    arrows: Vec<ArrowMeaning<'a>>,
    /// The name and the title of each, and the one that it is in.
    subgraphs: Vec<(Option<&'a str>, &'a str, Option<u32>)>,
    /// The statements that are about no part or are not understood. Those that name a part which is not there have its
    /// name at the end, and no number.
    others: Vec<String>,
}

/// What an arrow starts or ends at. Boxes have other numbers when one comes or goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EndMeaning<'a> {
    Box(&'a str),
    Subgraph(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BoxMeaning<'a> {
    name: &'a str,
    text: String,
    is_markdown: bool,
    shape: Shape,
    /// The opener without its closer that gives the shape is around the text.
    is_loose_text: bool,
    kind: BoxKind,
    subgraph: Option<u32>,
    /// Its classes, and what `style`, `class` and `click` say of it.
    styles: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BoxKind {
    Usual,
    /// It has an icon or a picture.
    Picture,
    /// It stands for a subgraph without a box, and goes when that gets one.
    Subgraph,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ArrowMeaning<'a> {
    ends: [EndMeaning<'a>; 2],
    text: String,
    is_markdown: bool,
    kind: ArrowKind,
    length: u32,
    /// The name that `e1@{ }` has for it.
    name: Option<&'a str>,
    /// What each `linkStyle` says of it.
    styles: Vec<String>,
}

impl<'a> Meaning<'a> {
    pub(super) fn of(code: &'a str, chart: &'a Chart) -> Self {
        let mut own = Self {
            direction: chart.direction,
            boxes: chart
                .boxes
                .iter()
                .map(|own| box_meaning(code, chart, own))
                .collect(),
            arrows: arrows(code, chart),
            subgraphs: Vec::new(),
            others: Vec::new(),
        };
        own.add_statements(code, chart);
        own
    }

    /// What the statements that are no chain say.
    fn add_statements(&mut self, code: &'a str, chart: &'a Chart) {
        let boxes = self
            .boxes
            .iter()
            .zip(0..)
            .filter(|(own, _)| own.kind != BoxKind::Subgraph);
        let numbers: HashMap<&str, usize> = boxes.map(|(own, number)| (own.name, number)).collect();
        // If more have the same name, it is that of the first for Mermaid.
        let arrows = self.arrows.iter().enumerate().rev();
        let of_arrows: HashMap<&str, usize> = arrows
            .filter_map(|(number, own)| Some((own.name?, number)))
            .collect();
        let both = [&numbers, &of_arrows];
        let named_subgraphs = chart.named_subgraphs(code);
        let mut subgraphs = chart.subgraphs.iter();
        for (at, statement) in (0..).zip(&chart.statements) {
            let own = slice(code, statement.range);
            match &statement.kind {
                Kind::Subgraph { title, .. } => {
                    let Some(subgraph) = subgraphs.next() else {
                        continue;
                    };
                    let name = subgraph.name.as_deref();
                    (self.subgraphs).push((name, slice(code, *title), subgraph.parent));
                }
                Kind::Names(names) => {
                    let rest = without(code, statement.range, names);
                    let is_style = keyword(own) == "style";
                    for &name in names {
                        let name = slice(code, name);
                        let number = numbers.get(name);
                        let first = number.and_then(|own| chart.boxes[*own].mentions.first());
                        // Mermaid leaves a class or a link out if the box comes later. A `style` makes the box.
                        if !is_style && first.is_some_and(|first| first.statement > at) {
                            self.add_style(both, name, &format!("{rest} too early"));
                        } else {
                            self.add_style(both, name, &rest);
                        }
                        let is_part = number.is_some() || of_arrows.contains_key(name);
                        if is_part && named_subgraphs.contains_key(name) {
                            self.others.push(format!("{rest} {name}"));
                        }
                    }
                }
                Kind::LinkStyle(arrows) => {
                    let items = link_items(code, statement.range);
                    let rest = without(code, statement.range, &items);
                    for item in &items {
                        let Some(number) = number_at(arrows, *item) else {
                            // Such as `default`.
                            self.others.push(format!("{rest} {}", slice(code, *item)));
                            continue;
                        };
                        match self.arrows.get_mut(number as usize) {
                            Some(arrow) => arrow.styles.push(rest.clone()),
                            None => self.others.push(rest.clone()),
                        }
                    }
                    if items.is_empty() {
                        self.others.push(own.to_owned());
                    }
                }
                Kind::Chain { groups, .. } => {
                    // A box has its classes already.
                    for mention in groups.iter().flatten() {
                        let name = slice(code, mention.name);
                        if let Some(class) = mention.class
                            && !numbers.contains_key(name)
                        {
                            self.others.push(class_of_none(code, class, name));
                        }
                    }
                }
                Kind::End | Kind::Direction(..) => {}
                Kind::LinkSettings(name) => {
                    let rest = without(code, statement.range, &[*name]);
                    self.add_style(both, slice(code, *name), &rest);
                }
                Kind::Other | Kind::Unknown => {
                    self.others.push(own.to_owned());
                }
            }
        }
    }

    /// Adds what a statement says of `name`: of the box that `boxes` has with it, or of the arrow that `arrows` has.
    fn add_style(&mut self, [boxes, arrows]: [&HashMap<&str, usize>; 2], name: &str, rest: &str) {
        if let Some(&number) = boxes.get(name) {
            self.boxes[number].styles.push(rest.to_owned());
        } else if let Some(&number) = arrows.get(name) {
            self.arrows[number].styles.push(rest.to_owned());
        } else {
            self.others.push(format!("{rest} {name}"));
        }
    }

    /// The text that `part` shows, without what is blank at its end. It is empty for an arrow without one. `None` if it is not there.
    pub(super) fn text(&self, part: ChartPart) -> Option<&str> {
        match part {
            ChartPart::Box(number) => self.boxes.get(number as usize).map(|own| &own.text),
            ChartPart::Arrow(number) => self.arrows.get(number as usize).map(|own| &own.text),
        }
        .map(String::as_str)
    }

    /// What is wanted once `part` has `text`: that and nothing else. A text with Markdown stays one, and an opener without
    /// its closer gets it.
    pub(super) fn with_text(mut self, part: ChartPart, text: String) -> Self {
        match part {
            ChartPart::Box(number) => {
                if let Some(own) = self.boxes.get_mut(number as usize) {
                    own.is_markdown &= !text.is_empty();
                    if own.is_loose_text {
                        own.shape = Shape::Rectangle;
                        own.is_loose_text = false;
                    }
                    own.text = text;
                }
            }
            ChartPart::Arrow(number) => {
                if let Some(own) = self.arrows.get_mut(number as usize) {
                    own.is_markdown &= !text.is_empty();
                    own.text = text;
                }
            }
        }
        self
    }

    /// What is wanted once the box `number` has this shape. An opener without its closer is gone then.
    pub(super) fn with_shape(mut self, number: u32, shape: Shape) -> Self {
        if let Some(own) = self.boxes.get_mut(number as usize) {
            own.shape = shape;
            own.is_loose_text = false;
        }
        self
    }

    /// What is wanted once the arrow `number` is of this kind.
    pub(super) fn with_kind(mut self, number: u32, kind: ArrowKind) -> Self {
        if let Some(own) = self.arrows.get_mut(number as usize) {
            own.kind = kind;
        }
        self
    }

    /// What is wanted once the chart runs to this side.
    pub(super) fn with_direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    /// What is wanted once there is a box `name` with `text` in `subgraph`.
    pub(super) fn with_box(mut self, name: &'a str, text: &str, subgraph: Option<u32>) -> Self {
        self.boxes.push(BoxMeaning {
            name,
            text: text.to_owned(),
            is_markdown: false,
            shape: Shape::Rectangle,
            is_loose_text: false,
            kind: BoxKind::Usual,
            subgraph,
            styles: Vec::new(),
        });
        self
    }

    /// What is wanted once there is an arrow `-->` between the boxes with these numbers. All of `with_box` count.
    pub(super) fn with_arrow(mut self, chart: &'a Chart, [from, to]: [u32; 2]) -> Self {
        let end = |number: u32| match chart.boxes.get(number as usize) {
            Some(_) => end_meaning(chart, End::Box(number)),
            None => EndMeaning::Box(self.boxes[number as usize].name),
        };
        let ends = [end(from), end(to)];
        self.arrows.push(ArrowMeaning {
            ends,
            text: String::new(),
            is_markdown: false,
            kind: ArrowKind {
                line: Line::Solid,
                start: Head::None,
                end: Head::Arrow,
            },
            length: 1,
            name: None,
            styles: Vec::new(),
        });
        self
    }

    /// Whether an arrow starts or ends at the box with this number.
    pub(super) fn has_arrow(&self, chart: &'a Chart, number: u32) -> bool {
        let own = end_meaning(chart, End::Box(number));
        self.arrows.iter().any(|arrow| arrow.ends.contains(&own))
    }

    /// What is wanted once `part` is gone, a box with its arrows. Nothing else changes.
    pub(super) fn without(mut self, code: &str, chart: &'a Chart, part: ChartPart) -> Self {
        match part {
            ChartPart::Box(number) => {
                let own = end_meaning(chart, End::Box(number));
                self.arrows.retain(|arrow| !arrow.ends.contains(&own));
                self.boxes.remove(number as usize);
                let own = &chart.boxes[number as usize];
                let mentions = own.mentions.iter().filter(|_| own.is_subgraph);
                for class in mentions.filter_map(|at| chart.mention(*at)?.class) {
                    let class = class_of_none(code, class, &own.name);
                    if let Some(at) = self.others.iter().position(|own| *own == class) {
                        self.others.swap_remove(at);
                    }
                }
            }
            ChartPart::Arrow(number) => {
                self.arrows.remove(number as usize);
            }
        }
        self
    }

    /// Whether the boxes and the arrows of both are in the same order. The box `new` and its arrows do not count.
    pub(super) fn is_in_order_of(&self, other: &Self, new: Option<&str>) -> bool {
        self.order(new) == other.order(new)
    }

    fn order(&self, new: Option<&str>) -> (Vec<&str>, Vec<[EndMeaning<'a>; 2]>) {
        let boxes = self
            .boxes
            .iter()
            .filter(|own| own.kind != BoxKind::Subgraph);
        let boxes = boxes.map(|own| own.name).filter(|name| Some(*name) != new);
        let is_new =
            |end: &EndMeaning<'_>| matches!(end, EndMeaning::Box(name) if Some(*name) == new);
        let arrows = self.arrows.iter().map(|own| own.ends);
        let arrows = arrows.filter(|ends| !ends.iter().any(is_new));
        (boxes.collect(), arrows.collect())
    }

    /// Whether both say the same, in whatever order. A box that stands for a subgraph is no part of what is said.
    pub(super) fn is_alike(&self, other: &Self) -> bool {
        self.sorted() == other.sorted()
    }

    fn sorted(&self) -> Self {
        let mut own = self.clone();
        own.boxes.retain(|own| own.kind != BoxKind::Subgraph);
        own.boxes.sort_by_key(|own| own.name);
        own.arrows.sort_by_cached_key(|own| format!("{own:?}"));
        own.others.sort_unstable();
        own
    }
}

fn box_meaning<'a>(code: &'a str, chart: &Chart, own: &'a ChartBox) -> BoxMeaning<'a> {
    let text_at = own.text_at.map(|(at, _)| at);
    let mentions = own.mentions.iter().filter_map(|&at| chart.mention(at));
    let classes = mentions.filter_map(|mention| mention.class);
    let kind = if own.is_subgraph {
        BoxKind::Subgraph
    } else if own.has_picture {
        BoxKind::Picture
    } else {
        BoxKind::Usual
    };
    BoxMeaning {
        name: &own.name,
        text: own.text.trim_end().to_owned(),
        is_markdown: own
            .text_at
            .is_some_and(|(_, text)| is_markdown(slice(code, text))),
        shape: own.shape.clone(),
        is_loose_text: own.shape == Shape::Loose && text_at == own.marks,
        kind,
        subgraph: own.subgraph,
        styles: classes.map(|class| slice(code, class).to_owned()).collect(),
    }
}

fn arrows<'a>(code: &'a str, chart: &'a Chart) -> Vec<ArrowMeaning<'a>> {
    let meaning = |own: &crate::flowchart::Arrow| {
        let link = chart.link(own.link);
        let text = own.text.as_deref().unwrap_or_default();
        ArrowMeaning {
            ends: [own.from, own.to].map(|end| end_meaning(chart, end)),
            text: text.trim_end().to_owned(),
            is_markdown: own.text.is_some() && is_markdown(slice(code, own.place)),
            kind: own.kind,
            length: link.map_or(1, |link| link.length),
            name: chart.arrow_name(own).map(|name| slice(code, name)),
            styles: Vec::new(),
        }
    };
    chart.arrows.iter().map(meaning).collect()
}

fn end_meaning(chart: &Chart, end: End) -> EndMeaning<'_> {
    let number = match end {
        End::Subgraph(number) => return EndMeaning::Subgraph(number),
        End::Box(number) => number,
    };
    let own = &chart.boxes[number as usize];
    let is_own = |subgraph: &Subgraph| subgraph.name.as_ref() == Some(&own.name);
    // The last one with the name counts.
    let subgraph = chart.subgraphs.iter().rposition(is_own);
    match subgraph.filter(|_| own.is_subgraph) {
        Some(number) => EndMeaning::Subgraph(number as u32),
        None => EndMeaning::Box(&own.name),
    }
}

/// What `name:::class` says of a name that is no box.
fn class_of_none(code: &str, class: ByteRange, name: &str) -> String {
    format!("{} {name}", slice(code, class))
}

/// The statement at `range` without `names`, which are parts of it in order, and what is between them.
pub(super) fn without(code: &str, range: ByteRange, names: &[ByteRange]) -> String {
    let (Some(first), Some(last)) = (names.first(), names.last()) else {
        return slice(code, range).to_owned();
    };
    let before = slice(code, ByteRange::new(range.start, first.start));
    let behind = slice(code, ByteRange::new(last.end, range.end));
    format!("{before}{behind}")
}
