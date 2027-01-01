//! New boxes and arrows. Each is a statement of its own, behind the last one of the subgraph that it goes to.

use std::collections::HashSet;

use super::numbers::{are_uncertain, count_again};
use super::wanted::Meaning;
use super::{Action, CodeChange, Kind, Made, Plan, Refused, put};
use crate::flowchart::statement::Statement;
use crate::flowchart::{Arrow, Chart, ChartBox, ChartPart};

/// The text of a new box, in all languages of the app.
pub(super) const TEXT: &str = "New";

/// What `action`, which makes something new, is meant to do. `name` is for a new box, and `before` what the chart says.
pub(super) fn plan<'a>(
    code: &str,
    chart: &'a Chart,
    action: &Action,
    before: Meaning<'a>,
    name: &'a str,
) -> Result<Plan<'a>, Refused> {
    let all = Place::behind_all(code, chart);
    let own = |number: u32| chart.boxes.get(number as usize).ok_or(Refused::Unwritable);
    let count = || {
        if are_uncertain(chart) {
            Err(Refused::Counted)
        } else {
            Ok(())
        }
    };
    let new = chart.boxes.len() as u32;
    Ok(match *action {
        Action::Connect { from, to } => {
            let statement = format!("{} --> {}", own(from)?.name, own(to)?.name);
            count()?;
            Plan {
                ways: vec![all.with_arrow(chart, &statement)],
                wanted: before.with_arrow(chart, [from, to]),
                made: Made::Part(ChartPart::Arrow(all.arrows as u32)),
            }
        }
        Action::NewFrom(from) => {
            let old = own(from)?;
            count()?;
            let wanted = before.with_box(name, TEXT, old.subgraph);
            Plan {
                ways: behind(code, chart, old, name),
                wanted: wanted.with_arrow(chart, [from, new]),
                made: Made::Box(name),
            }
        }
        Action::NewAlone => Plan {
            ways: vec![vec![all.put(&format!("{name}[{TEXT}]"))]],
            wanted: before.with_box(name, TEXT, None),
            made: Made::Box(name),
        },
        // The others make nothing new.
        _ => return Err(Refused::Unwritable),
    })
}

/// The ways to add the box `name` with an arrow to it from the box `old`, in the same subgraph.
fn behind(code: &str, chart: &Chart, old: &ChartBox, name: &str) -> Vec<Vec<CodeChange>> {
    let all = Place::behind_all(code, chart);
    let from = &old.name;
    let both = format!("{from} --> {name}[{TEXT}]");
    let Some(subgraph) = old.subgraph else {
        return vec![all.with_arrow(chart, &both)];
    };
    let Some(own) = Place::in_subgraph(code, chart, subgraph) else {
        return Vec::new();
    };
    // The engine goes by no `direction` line behind an arrow, so the arrow must not come before it.
    let mut apart = all.with_arrow(chart, &format!("{from} --> {name}"));
    let at = apart.partition_point(|change| change.range.start <= own.at);
    apart.insert(at, own.put(&format!("{name}[{TEXT}]")));
    vec![own.with_arrow(chart, &both), apart]
}

/// Where a new statement goes, and what is around it.
struct Place {
    at: u32,
    before: String,
    behind: &'static str,
    /// How many arrows are before it.
    arrows: usize,
}

impl Place {
    /// Behind the last statement outside all subgraphs, or behind the header.
    fn behind_all(code: &str, chart: &Chart) -> Self {
        let last = last_in(chart, None);
        Self::behind(code, chart, last)
    }

    fn in_subgraph(code: &str, chart: &Chart, subgraph: u32) -> Option<Self> {
        last_in(chart, Some(subgraph)).map(|last| Self::behind(code, chart, Some(last)))
    }

    /// Behind the statement `last`, or behind the header.
    fn behind(code: &str, chart: &Chart, last: Option<usize>) -> Self {
        let next = chart.statements.get(last.map_or(0, |last| last + 1));
        let last = last.map(|last| (last, &chart.statements[last]));
        let arrows = last.map_or(0, |(number, _)| {
            let is_before = |own: &Arrow| own.link.statement as usize <= number;
            chart.arrows.partition_point(is_before)
        });
        let end = last.map_or(chart.header.keyword.end, |(_, own)| own.range.end);
        let line_end = end + line_len(&code[end as usize..]);
        if let Some(next) = next.filter(|next| next.range.start < line_end) {
            // More follows on the line.
            let (at, before, behind) = match last {
                Some(_) => (end, "; ", ""),
                None => (next.range.start, "", "; "),
            };
            return Self {
                at,
                before: before.to_owned(),
                behind,
                arrows,
            };
        }
        let beside = last.map(|(_, own)| own).or(next);
        let indent = beside.map_or("    ", |own| indent(code, own.range.start));
        Self {
            at: line_end,
            before: format!("\n{indent}"),
            behind: "",
            arrows,
        }
    }

    fn put(&self, statement: &str) -> CodeChange {
        put(self.at, [&self.before, statement, self.behind].concat())
    }

    /// Puts `statement` there, which has one arrow, and counts it.
    fn with_arrow(&self, chart: &Chart, statement: &str) -> Vec<CodeChange> {
        let mut order: Vec<_> = (0..chart.arrows.len() as u32).map(Some).collect();
        order.insert(self.arrows, None);
        let mut changes = count_again(chart, &order);
        let behind = changes.partition_point(|own| own.range.end <= self.at);
        changes.insert(behind, self.put(statement));
        changes
    }
}

/// The last statement right in `subgraph`. The line that opens another one is none: what is behind it is in that one.
fn last_in(chart: &Chart, subgraph: Option<u32>) -> Option<usize> {
    let is_in =
        |own: &Statement| own.subgraph == subgraph && !matches!(own.kind, Kind::Subgraph { .. });
    chart.statements.iter().rposition(is_in)
}

/// How long the rest of a line is.
fn line_len(text: &str) -> u32 {
    text.find(['\n', '\r']).unwrap_or(text.len()) as u32
}

/// The blanks that the line of byte `at` begins with.
pub(super) fn indent(code: &str, at: u32) -> &str {
    let start = code[..at as usize]
        .rfind(['\n', '\r'])
        .map_or(0, |at| at + 1);
    let line = &code[start..at as usize];
    &line[..line.len() - line.trim_start().len()]
}

/// A name that no word of the code is: the next capital if all names are capitals, else `n1`, `n2` and so on.
pub(super) fn free_name(code: &str, chart: &Chart) -> String {
    let is_end = |sign: char| !sign.is_alphanumeric() && sign != '_';
    let words: HashSet<&str> = code.split(is_end).collect();
    let capital = |name: &str| match name.as_bytes() {
        [letter @ b'A'..=b'Z'] => Some(*letter),
        _ => None,
    };
    let boxes = chart.boxes.iter().filter(|own| !own.is_subgraph);
    let capitals: Option<Vec<u8>> = boxes.map(|own| capital(&own.name)).collect();
    let last = capitals.map(|all| all.into_iter().max().unwrap_or(b'A' - 1));
    let letters = last
        .into_iter()
        .flat_map(|last| (last + 1..=b'Z').chain(b'A'..=last));
    let letters = letters.map(|letter| char::from(letter).to_string());
    let numbered = (1_u32..).map(|number| format!("n{number}"));
    let mut names = letters.chain(numbered);
    names
        .find(|name| !words.contains(&**name))
        .unwrap_or_default()
}
