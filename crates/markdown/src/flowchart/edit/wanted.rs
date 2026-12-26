//! What a chart says, to compare the one that came out with the one that is wanted.

use std::collections::HashMap;

use nagira_core::ByteRange;

use super::slice;
use crate::flowchart::label::is_markdown;
use crate::flowchart::statement::Kind;
use crate::flowchart::{ArrowKind, Chart, ChartBox, ChartPart, Direction, End, Shape};

/// All that a chart says, without the places in the code. Two charts that say the same are drawn the same.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Meaning<'a> {
    direction: Direction,
    boxes: Vec<BoxMeaning<'a>>,
    arrows: Vec<ArrowMeaning<'a>>,
    /// The name and the title of each, and the one that it is in.
    subgraphs: Vec<(Option<&'a str>, &'a str, Option<u32>)>,
    /// The statements that are about no part or are not understood, as they are.
    others: Vec<&'a str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BoxMeaning<'a> {
    name: &'a str,
    text: String,
    is_markdown: bool,
    shape: Shape,
    /// The opener without its closer that gives the shape is around the text.
    is_loose_text: bool,
    has_picture: bool,
    subgraph: Option<u32>,
    /// Its classes, and what `style`, `class` and `click` say of it.
    styles: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ArrowMeaning<'a> {
    ends: [End; 2],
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
        let numbers: HashMap<&str, usize> =
            (self.boxes.iter().map(|own| own.name)).zip(0..).collect();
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
                        match numbers.get(slice(code, name)) {
                            Some(&number) => self.boxes[number].styles.push(rest.clone()),
                            None => self.others.push(own),
                        }
                    }
                }
                Kind::LinkStyle(arrows) => {
                    let rest = without(code, statement.range, arrows.iter().map(|own| own.0));
                    for &(_, number) in arrows {
                        match self.arrows.get_mut(number as usize) {
                            Some(arrow) => arrow.styles.push(rest.clone()),
                            None => self.others.push(own),
                        }
                    }
                    if arrows.is_empty() {
                        self.others.push(own);
                    }
                }
                Kind::Chain { .. } | Kind::End | Kind::Direction(..) => {}
                Kind::LinkSettings(_) | Kind::Other | Kind::Unknown => self.others.push(own),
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
}

fn box_meaning<'a>(code: &'a str, chart: &Chart, own: &'a ChartBox) -> BoxMeaning<'a> {
    let text_at = own.text_at.map(|(at, _)| at);
    let mentions = own.mentions.iter().filter_map(|&at| chart.mention(at));
    let classes = mentions.filter_map(|mention| mention.class);
    BoxMeaning {
        name: &own.name,
        text: own.text.trim_end().to_owned(),
        is_markdown: own
            .text_at
            .is_some_and(|(_, text)| is_markdown(slice(code, text))),
        shape: own.shape.clone(),
        is_loose_text: own.shape == Shape::Loose && text_at == own.marks,
        has_picture: own.has_picture,
        subgraph: own.subgraph,
        styles: classes.map(|class| slice(code, class).to_owned()).collect(),
    }
}

fn arrows<'a>(code: &'a str, chart: &Chart) -> Vec<ArrowMeaning<'a>> {
    let meaning = |own: &crate::flowchart::Arrow| {
        let link = chart.link(own.link);
        let text = own.text.as_deref().unwrap_or_default();
        ArrowMeaning {
            ends: [own.from, own.to],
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
