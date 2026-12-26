//! What a chart says, to compare the one that came out with the one that is wanted.

use std::collections::HashMap;

use nagira_core::ByteRange;

use super::slice;
use crate::flowchart::label::is_markdown;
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
        let mut subgraphs = chart.subgraphs.iter();
        for statement in &chart.statements {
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
                    let rest = without(code, statement.range, names.iter().copied());
                    for &name in names {
                        let name = slice(code, name);
                        match numbers.get(name) {
                            Some(&number) => self.boxes[number].styles.push(rest.clone()),
                            None => self.others.push(format!("{rest} {name}")),
                        }
                    }
                }
                Kind::LinkStyle(arrows) => {
                    let rest = without(code, statement.range, arrows.iter().map(|own| own.0));
                    for &(_, number) in arrows {
                        match self.arrows.get_mut(number as usize) {
                            Some(arrow) => arrow.styles.push(rest.clone()),
                            None => self.others.push(rest.clone()),
                        }
                    }
                    if arrows.is_empty() {
                        self.others.push(own.to_owned());
                    }
                }
                Kind::Chain { .. } | Kind::End | Kind::Direction(..) => {}
                Kind::LinkSettings(_) | Kind::Other | Kind::Unknown => {
                    self.others.push(own.to_owned());
                }
            }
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
            name: link
                .and_then(|link| link.name)
                .map(|name| slice(code, name)),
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

/// The statement at `range` without `names`, which are parts of it in order.
fn without(code: &str, range: ByteRange, names: impl Iterator<Item = ByteRange>) -> String {
    let mut rest = String::new();
    let mut from = range.start;
    for name in names {
        rest.push_str(slice(code, ByteRange::new(from, name.start)));
        from = name.end;
    }
    rest + slice(code, ByteRange::new(from, range.end))
}
