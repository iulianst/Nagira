//! Random boxes and arrows that come: the chart has them and what it had, and all else is as it was.

use std::collections::HashMap;

use nagira_markdown::edit::CodeChange;
use nagira_markdown::flowchart::{
    Action, ArrowKind, Chart, ChartBox, ChartPart, End, Head, Limits, Line, Refused, Shape, change,
    read,
};
use proptest::prelude::*;

#[path = "common/blocks.rs"]
mod blocks;
#[path = "common/charts.rs"]
mod charts;
#[path = "common/steps.rs"]
mod steps;

use blocks::{applied, check, document};
use charts::{changed_charts, charts};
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
        let mut styles = HashMap::<u32, Vec<String>>::new();
        for (numbers, rest) in statements(code).filter_map(link_style) {
            for number in numbers {
                styles.entry(number).or_default().push(rest.clone());
            }
        }
        let boxes = chart
            .boxes()
            .iter()
            .filter(|own| !is_for_subgraph(chart, own));
        let boxes = boxes.map(|own| (own.name.clone(), described(own)));
        let arrows = (0..).zip(chart.arrows()).map(|(number, own)| {
            (
                [own.from, own.to].map(|end| end_name(chart, end)),
                own.text.clone().unwrap_or_default(),
                format!("{:?}", own.kind),
                styles.remove(&number).unwrap_or_default(),
            )
        });
        let subgraphs = chart.subgraphs().iter().map(|own| (&own.name, own.parent));
        let own = Self {
            boxes: boxes.collect(),
            arrows: arrows.collect(),
            others: format!(
                "{:?} {:?} {}",
                chart.direction(),
                subgraphs.collect::<Vec<_>>(),
                chart.unknown_lines().len()
            ),
        };
        own.sorted()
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
fn wanted(before: &Shown, chart: &Chart, action: &Action, new: Option<&str>) -> Shown {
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
    let after = applied(code, &changed.changes);
    let new = match changed.part {
        Some(ChartPart::Box(number)) => Some(&*changed.chart.boxes()[number as usize].name),
        _ => None,
    };
    if new
        .is_some_and(|name| code.contains(name) && chart.boxes().iter().any(|own| own.name == name))
    {
        return Err(format!("{new:?} is not new"));
    }
    let wanted = wanted(&Shown::of(code, &chart), &chart, &action, new);
    let shown = Shown::of(&after, &changed.chart);
    if shown != wanted {
        return Err(format!(
            "{shown:?} and not {wanted:?} for {action:?} in {after:?}"
        ));
    }
    // Nothing that was there has gone or changed its place.
    let mut left = lines(&after).into_iter();
    if !lines(code)
        .into_iter()
        .all(|line| left.any(|own| own == line))
    {
        return Err(format!("a line has changed: {after:?}"));
    }
    Ok(Some(changed.changes))
}

/// Whether nothing is wrong if `action` is refused.
fn can_be_refused(why: Refused, code: &str, chart: &Chart, action: &Action) -> bool {
    match why {
        Refused::TooLarge => code.len() > LIMITS.bytes / 2,
        Refused::Counted => {
            let has_number = statements(code)
                .filter_map(link_style)
                .any(|own| !own.0.is_empty());
            *action != Action::NewAlone && !chart.unknown_lines().is_empty() && has_number
        }
        // Mermaid 11 draws no arrow from an empty subgraph to itself.
        Refused::Unwritable => match action {
            Action::Connect { from, to } if from == to => {
                let name = &chart.boxes()[*from as usize].name;
                let mut subgraphs = chart.subgraphs().iter();
                subgraphs.any(|own| own.name.as_ref() == Some(name))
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
            for own in boxes {
                let stays = changed.chart.boxes().iter().any(|new| {
                    new.name == own.name && described(new) == described(own)
                });
                prop_assert!(stays, "{} in {after:?}", own.name);
            }
        }
    }
}
