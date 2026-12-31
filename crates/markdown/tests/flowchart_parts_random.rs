//! Random boxes and arrows that come, go and look different: the chart has what is wanted, and all else is as it was.

use std::collections::HashMap;

use nagira_markdown::edit::CodeChange;
use nagira_markdown::flowchart::{
    Action, ArrowKind, Chart, ChartBox, ChartPart, End, Head, Limits, Line, Offered, Refused,
    Shape, change, read,
};
use proptest::prelude::*;

#[allow(dead_code, reason = "only what is around a block is used")]
#[path = "common/blocks.rs"]
mod blocks;
#[path = "common/chart_documents.rs"]
mod chart_documents;
#[path = "common/charts.rs"]
mod charts;
#[path = "common/loops.rs"]
mod loops;
#[path = "common/steps.rs"]
mod steps;

use chart_documents::{applied, check, document};
use charts::{changed_charts, charts};
use loops::has_loop;
use steps::{Step, steps};

/// Those of the app.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024,
    line: 1_000,
    items: 400,
    depth: 8,
};

const BREAKS: [char; 2] = ['\n', '\r'];

/// What a chart shows, sorted. It is found without what the edits use.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Shown {
    /// The name of each box, and all else of it.
    boxes: Vec<(String, String)>,
    arrows: Vec<ShownArrow>,
    others: String,
}

/// The ends of an arrow, its text and its kind, and what each `linkStyle` says of it.
type ShownArrow = ([String; 2], String, String, Vec<String>);

impl Shown {
    fn of(code: &str, chart: &Chart) -> Self {
        let boxes = chart
            .boxes()
            .iter()
            .filter(|own| !is_for_subgraph(chart, own));
        let boxes = boxes.map(|own| (own.name.clone(), described(own)));
        let subgraphs = chart.subgraphs().iter().map(|own| (&own.name, own.parent));
        let own = Self {
            boxes: boxes.collect(),
            arrows: Self::arrows(code, chart),
            others: format!(
                "{:?} {:?} {}",
                chart.direction(),
                subgraphs.collect::<Vec<_>>(),
                chart.unknown_lines().len()
            ),
        };
        own.sorted()
    }

    /// The arrows in the order of the chart.
    fn arrows(code: &str, chart: &Chart) -> Vec<ShownArrow> {
        let mut styles = HashMap::<u32, Vec<String>>::new();
        for (numbers, rest) in statements(code).filter_map(link_style) {
            for number in numbers {
                styles.entry(number).or_default().push(rest.clone());
            }
        }
        let arrows = (0..).zip(chart.arrows()).map(|(number, own)| {
            (
                [own.from, own.to].map(|end| end_name(chart, end)),
                own.text.clone().unwrap_or_default(),
                format!("{:?}", own.kind),
                styles.remove(&number).unwrap_or_default(),
            )
        });
        arrows.collect()
    }

    fn sorted(mut self) -> Self {
        self.boxes.sort();
        self.arrows.sort();
        self
    }
}

fn described(own: &ChartBox) -> String {
    format!("{:?} {:?} {:?}", own.text, own.shape, own.subgraph)
}

/// Whether the box is there only since its subgraph has none. Such a box takes no text and no other shape.
fn is_for_subgraph(chart: &Chart, own: &ChartBox) -> bool {
    let number = chart
        .boxes()
        .iter()
        .position(|other| other.name == own.name);
    let number = number.expect("a box of the chart") as u32;
    own.shape == Shape::Rectangle
        && !chart.takes_text(ChartPart::Box(number))
        && !chart.takes_shape(number)
}

/// The name of what an arrow starts or ends at, with the number of a subgraph.
fn end_name(chart: &Chart, end: End) -> String {
    let subgraph = |name: &str| {
        let mut all = chart.subgraphs().iter();
        all.rposition(|own| own.name.as_deref() == Some(name))
    };
    let number = match end {
        End::Subgraph(number) => number as usize,
        End::Box(number) => {
            let own = &chart.boxes()[number as usize];
            match subgraph(&own.name).filter(|_| is_for_subgraph(chart, own)) {
                Some(number) => number,
                None => return own.name.clone(),
            }
        }
    };
    format!("subgraph {number}")
}

/// The parts of the code that can be statements of their own.
fn statements(code: &str) -> impl Iterator<Item = &str> {
    code.split(BREAKS).map(str::trim)
}

/// The numbers of a `linkStyle` and what it says.
fn link_style(statement: &str) -> Option<(Vec<u32>, String)> {
    let rest = statement.strip_prefix("linkStyle ")?.trim_start();
    let end = rest.find(char::is_whitespace)?;
    let numbers = rest[..end].split(',').filter_map(|own| own.parse().ok());
    Some((numbers.collect(), rest[end..].to_owned()))
}

/// The lines of `code` that are not blank. A `linkStyle` has no numbers here.
fn lines(code: &str) -> Vec<String> {
    let lines = code.split(BREAKS).filter(|line| !line.trim().is_empty());
    let line = |line: &str| match link_style(line.trim()) {
        Some((numbers, rest)) => format!("linkStyle {} {rest}", numbers.len()),
        None => line.to_owned(),
    };
    lines.map(line).collect()
}

/// What has to be shown after `action`. `new` is the name of a new box.
fn wanted(before: &Shown, code: &str, chart: &Chart, action: &Action, new: Option<&str>) -> Shown {
    let mut shown = before.clone();
    let mut add_box = |subgraph: Option<u32>| {
        let name = new.expect("a new box").to_owned();
        let own = format!("{:?} {:?} {subgraph:?}", "New", Shape::Rectangle);
        shown.boxes.push((name.clone(), own));
        name
    };
    let end = |number: u32| end_name(chart, End::Box(number));
    let ends = match action {
        Action::Connect { from, to } => Some([end(*from), end(*to)]),
        Action::NewFrom(from) => {
            let name = add_box(chart.boxes()[*from as usize].subgraph);
            Some([end(*from), name])
        }
        Action::NewAlone => {
            add_box(None);
            None
        }
        Action::Delete(ChartPart::Box(number)) => {
            let own = &chart.boxes()[*number as usize];
            let name = end(*number);
            shown.boxes.retain(|(other, _)| *other != own.name);
            shown.arrows.retain(|arrow| !arrow.0.contains(&name));
            None
        }
        Action::Delete(ChartPart::Arrow(number)) => {
            let own = &Shown::arrows(code, chart)[*number as usize];
            let place = shown.arrows.iter().position(|other| other == own);
            shown.arrows.remove(place.expect("the arrow"));
            None
        }
        Action::Shape(number, to) => {
            let own = &chart.boxes()[*number as usize];
            let shape = shape_of(&own.shape, *to);
            let place = shown.boxes.iter().position(|(name, _)| *name == own.name);
            let place = place.expect("the box");
            shown.boxes[place].1 = format!("{:?} {shape:?} {:?}", own.text, own.subgraph);
            None
        }
        Action::Kind(number, kind) => {
            let own = &Shown::arrows(code, chart)[*number as usize];
            let place = shown.arrows.iter().position(|other| other == own);
            shown.arrows[place.expect("the arrow")].2 = format!("{kind:?}");
            None
        }
        Action::Direction(to) => {
            let old = format!("{:?} ", chart.direction());
            let others = shown.others.strip_prefix(&old).expect("the direction");
            shown.others = format!("{to:?} {others}");
            None
        }
        Action::Text(..) => None,
    };
    let kind = ArrowKind {
        line: Line::Solid,
        start: Head::None,
        end: Head::Arrow,
    };
    let arrow = ends.map(|ends| (ends, String::new(), format!("{kind:?}"), Vec::new()));
    shown.arrows.extend(arrow);
    shown.sorted()
}

/// The shape that a box with the shape `old` has once it gets `to`.
fn shape_of(old: &Shape, to: Offered) -> Shape {
    if Offered::of(old) == Some(to) {
        return old.clone();
    }
    let (name, shape) = match to {
        Offered::Rectangle => ("rect", Shape::Rectangle),
        Offered::Rounded => ("rounded", Shape::Rounded),
        Offered::Pill => ("stadium", Shape::Pill),
        Offered::Diamond => ("diam", Shape::Diamond),
        Offered::Circle => ("circle", Shape::Circle),
        Offered::Hexagon => ("hex", Shape::Hexagon),
        Offered::Cylinder => ("cyl", Shape::Cylinder),
        Offered::Slanted => ("lean-r", Shape::Slanted),
    };
    match old {
        Shape::Named(_) => Shape::Named(name.to_owned()),
        _ => shape,
    }
}

/// Makes the step in `code`, and checks what comes out.
fn act(code: &str, step: &Step) -> Result<Option<Vec<CodeChange>>, String> {
    let Ok(chart) = read(code, &LIMITS) else {
        return Ok(None);
    };
    let Some(action) = step.action(&chart) else {
        return Ok(None);
    };
    let changed = match change(code, &chart, &action, &LIMITS) {
        Ok(changed) => changed,
        Err(why) if can_be_refused(why, code, &chart, &action) => return Ok(None),
        Err(why) => return Err(format!("{why:?} for {action:?}")),
    };
    if !changed.changes.is_empty() && (has_loop(&chart) || has_loop(&changed.chart)) {
        return Err(format!("{action:?} beside an arrow to itself"));
    }
    let after = applied(code, &changed.changes);
    let new = match changed.part {
        Some(ChartPart::Box(number)) if matches!(action, Action::NewFrom(_) | Action::NewAlone) => {
            Some(&*changed.chart.boxes()[number as usize].name)
        }
        _ => None,
    };
    if new
        .is_some_and(|name| code.contains(name) && chart.boxes().iter().any(|own| own.name == name))
    {
        return Err(format!("{new:?} is not new"));
    }
    let wanted = wanted(&Shown::of(code, &chart), code, &chart, &action, new);
    let shown = Shown::of(&after, &changed.chart);
    if shown != wanted {
        return Err(format!(
            "{shown:?} and not {wanted:?} for {action:?} in {after:?}"
        ));
    }
    // Nothing else has gone or changed its place.
    let words = words_of(&chart, &action);
    let is_other = |line: &String| !words.iter().any(|word| line.contains(word));
    let mut left = lines(&after).into_iter();
    if !lines(code)
        .into_iter()
        .filter(is_other)
        .all(|line| left.any(|own| own == line))
    {
        return Err(format!("a line has changed: {after:?}"));
    }
    Ok(Some(changed.changes))
}

/// What is in each line that `action` may change.
fn words_of(chart: &Chart, action: &Action) -> Vec<String> {
    let part = match action {
        Action::Delete(part) => *part,
        Action::Shape(number, _) => ChartPart::Box(*number),
        Action::Kind(number, _) => ChartPart::Arrow(*number),
        Action::Direction(_) => {
            return ["direction", "graph", "flowchart"]
                .map(str::to_owned)
                .to_vec();
        }
        _ => return Vec::new(),
    };
    let name = |end| match end {
        End::Box(number) => chart.boxes()[number as usize].name.clone(),
        End::Subgraph(number) => {
            let name = &chart.subgraphs()[number as usize].name;
            name.clone().expect("the name of an end")
        }
    };
    let own = match part {
        ChartPart::Box(number) => name(End::Box(number)),
        ChartPart::Arrow(number) => name(chart.arrows()[number as usize].from),
    };
    // The name of an arrow, and a line that would begin to count.
    [&own, "e1", "e2", "direction", "linkStyle"]
        .map(str::to_owned)
        .to_vec()
}

/// Whether two arrows have the same name, or an arrow and a box. What is said of it can then be before the arrow that is
/// left, and is a box there, or be of the arrow once the box is gone.
fn has_name_twice(code: &str, chart: &Chart) -> bool {
    let is_twice = |name: &str| {
        let named = code.matches(name).count();
        let count = code.matches(&format!("{name}{{")).count();
        let is_box = |own: &ChartBox| name.strip_suffix('@') == Some(&*own.name);
        named > count + 1 || named > count && chart.boxes().iter().any(is_box)
    };
    ["e1@", "e2@"].into_iter().any(is_twice)
}

/// Whether the last box before the name of an arrow is in its list twice. The name is that of the first of them then.
fn has_box_twice(code: &str) -> bool {
    let is_twice = |before: &str| {
        let line = before.rsplit(['\n', '\r']).next().unwrap_or_default();
        let is_end = |sign: char| !(sign.is_alphanumeric() || "-_".contains(sign));
        // An `&` can be in a text too.
        line.match_indices('&').any(|(at, _)| {
            let last = line[at + 1..].trim_start().split(is_end).next();
            last.is_some_and(|name| !name.is_empty() && line[..at].contains(name))
        })
    };
    let mut places = code.match_indices("e1@").chain(code.match_indices("e2@"));
    places.any(|(at, _)| is_twice(&code[..at]))
}

/// Whether the box `name` can be in a list between two places of another one, the first of them with `@{ }`.
fn is_between_marks(code: &str, name: &str) -> bool {
    let is_list = |line: &str| {
        let (_, behind) = line.split_once("@{").unwrap_or_default();
        behind.matches('&').count() > 1 && behind.contains(name)
    };
    code.split(['\n', '\r']).any(is_list)
}

/// Whether nothing is wrong if `action` is refused.
fn can_be_refused(why: Refused, code: &str, chart: &Chart, action: &Action) -> bool {
    match why {
        Refused::TooLarge => code.len() > LIMITS.bytes / 2,
        Refused::Counted => {
            let has_number = statements(code)
                .filter_map(link_style)
                .any(|own| !own.0.is_empty());
            let can_move = !matches!(
                action,
                Action::NewAlone | Action::Shape(..) | Action::Direction(_)
            );
            can_move && !chart.unknown_lines().is_empty() && has_number
        }
        Refused::Unwritable if has_loop(chart) => true,
        Refused::Unwritable => match action {
            Action::Connect { from, to } if from == to => {
                let name = &chart.boxes()[*from as usize].name;
                let mut subgraphs = chart.subgraphs().iter();
                subgraphs.any(|own| own.name.as_ref() == Some(name))
            }
            // One that is there for an empty subgraph, or has a picture.
            Action::Shape(number, _) => !chart.takes_shape(*number),
            Action::Delete(_) | Action::Kind(..)
                if has_name_twice(code, chart) || has_box_twice(code) =>
            {
                true
            }
            // Mermaid would read the `@{ }` before the box that goes behind the marks after it.
            Action::Delete(ChartPart::Box(number))
                if is_between_marks(code, &chart.boxes()[*number as usize].name) =>
            {
                true
            }
            // An empty subgraph without arrows has a box that is nowhere in the code.
            Action::Delete(ChartPart::Box(number)) => {
                is_for_subgraph(chart, &chart.boxes()[*number as usize])
            }
            _ => false,
        },
    }
}

proptest! {
    #[test]
    fn parts_in_documents(
        code in prop_oneof![3 => charts(false), 1 => charts(true)],
        document in document(),
        steps in steps(),
    ) {
        let made = check(&document.text(&code), &steps, act);
        prop_assert!(made.is_ok(), "{}", made.unwrap_err());
    }

    /// In broken code a step can be refused, but what it writes says what is wanted.
    #[test]
    fn a_step_never_panics(code in prop_oneof![changed_charts(), any::<String>()], steps in steps()) {
        let Ok(chart) = read(&code, &LIMITS) else { return Ok(()) };
        for action in steps.iter().filter_map(|step| step.action(&chart)) {
            let Ok(changed) = change(&code, &chart, &action, &LIMITS) else { continue };
            let after = applied(&code, &changed.changes);
            let again = read(&after, &LIMITS);
            prop_assert_eq!(again.as_ref(), Ok(&changed.chart));
            let boxes = chart.boxes().iter().filter(|own| !is_for_subgraph(&chart, own));
            let changed_box = match &action {
                Action::Delete(ChartPart::Box(number)) | Action::Shape(number, _) => &chart.boxes()[*number as usize].name,
                _ => "",
            };
            for own in boxes.filter(|own| own.name != changed_box) {
                let stays = changed.chart.boxes().iter().any(|new| {
                    new.name == own.name && described(new) == described(own)
                });
                prop_assert!(stays, "{} in {after:?}", own.name);
            }
        }
    }
}
