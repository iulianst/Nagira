//! What Mermaid refuses or reads in another way, and this reader does not. An edit must not bring any of it.

use std::ops::Range;

use super::slice;
use crate::edit::CodeChange;
use crate::flowchart::open::needs_marks;
use crate::flowchart::statement::{Kind, Mention, Statement};
use crate::flowchart::{Chart, End, Subgraph};

/// How many faults the chart of `code` has.
pub(super) fn count(code: &str, chart: &Chart) -> usize {
    words(code, chart) + loops(code, chart) + usize::from(has_taken_name(code, chart))
}

/// Whether Mermaid makes the same quote marks into `'` after `changes`. It does so with both of each `="a"` in a tag, which
/// can be over many lines, so the `>` of an arrow can end it. Those in a tag that is new do not count.
pub(super) fn keep_quotes(code: &str, after: &str, changes: &[CodeChange]) -> bool {
    // Where each change is before and after, in order.
    let mut places = Vec::with_capacity(changes.len());
    let (mut new, mut old) = (0, 0);
    for CodeChange { range, text } in changes {
        let [start, end] = [range.start, range.end].map(|at| at as usize);
        let from = start + new - old;
        places.push((start..end, from..from + text.len()));
        new += text.len();
        old += end - start;
    }
    let was = lost_quotes(code).into_iter().filter_map(|(at, _)| {
        let behind = places.partition_point(|(old, _)| old.start <= at);
        match behind.checked_sub(1).map(|last| &places[last]) {
            None => Some(at),
            Some((old, new)) => (old.end <= at).then(|| at - old.end + new.end),
        }
    });
    let is_now = lost_quotes(after).into_iter().filter(|(at, tag)| {
        let own = places.partition_point(|(_, new)| new.end <= *at);
        let own = places.get(own).map(|(_, new)| new);
        own.is_none_or(|new| !new.contains(at) || !new.contains(tag))
    });
    was.eq(is_now.map(|(at, _)| at))
}

/// Each `"` of `code` that Mermaid makes a `'`, and where its tag starts. What is in a comment does not matter.
fn lost_quotes(code: &str) -> Vec<(usize, usize)> {
    let mut quotes = Vec::new();
    let mut from = 0;
    while let Some(tag) = next_tag(code, from) {
        let mut marks = code[tag.clone()].match_indices('"').peekable();
        while let Some((start, _)) = marks.next() {
            let start = tag.start + start;
            if code[..start].ends_with('=')
                && let Some((end, _)) = marks.next()
            {
                quotes.extend([(start, tag.start), (tag.start + end, tag.start)]);
            }
        }
        from = tag.end;
    }
    let mut end = 0;
    let lines = crate::lines(code).map(|line| {
        end += line.len();
        (end, line.trim_start().starts_with("%%"))
    });
    let mut lines = lines.peekable();
    quotes.retain(|(at, _)| {
        while lines.next_if(|(end, _)| end <= at).is_some() {}
        lines.peek().is_none_or(|(_, is_comment)| !is_comment)
    });
    quotes
}

/// The first tag from byte `from` on, without its `>`.
fn next_tag(code: &str, from: usize) -> Option<Range<usize>> {
    let is_name = |char: char| char.is_ascii_alphanumeric() || char == '_';
    let mut starts = code[from..].match_indices('<').map(|(at, _)| from + at);
    let start = starts.find(|at| code[at + 1..].starts_with(is_name))?;
    Some(start..start + code[start..].find('>')?)
}

/// The boxes that are named where Mermaid takes the name for a word of its own.
fn words(code: &str, chart: &Chart) -> usize {
    let is_word = |own: &&Mention| {
        let behind = code.get(own.name.end as usize..).unwrap_or_default();
        needs_marks(slice(code, own.name))
            && (behind.is_empty() || behind.starts_with(char::is_whitespace))
    };
    let named = chart.statements.iter().flat_map(mentions);
    named.filter(is_word).count()
}

/// The names that each object of JavaScript has.
const TAKEN_NAMES: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
];

/// Whether there is an arrow and a box or a subgraph with one of [`TAKEN_NAMES`]. Up to version 11, Mermaid draws nearly
/// no such chart.
fn has_taken_name(code: &str, chart: &Chart) -> bool {
    let is_taken = |name: &str| TAKEN_NAMES.contains(&name);
    let mut subgraphs = chart.subgraphs.iter();
    !chart.arrows.is_empty()
        && (chart.boxes.iter().any(|own| is_taken(&own.name))
            || subgraphs.any(|own| is_taken(bare_name(code, own))))
}

/// The boxes that a statement names.
fn mentions(own: &Statement) -> impl Iterator<Item = &Mention> {
    let groups = match &own.kind {
        Kind::Chain { groups, .. } => &groups[..],
        _ => &[],
    };
    groups.iter().flatten()
}

/// The arrows from a subgraph to itself. Mermaid 11 draws no chart with one if the subgraph is empty for it, and that is not
/// the same as here. So one with a box counts too, but less than one that is a box itself.
fn loops(code: &str, chart: &Chart) -> usize {
    let own = chart.arrows.iter().filter(|own| own.from == own.to);
    let counts = own.map(|own| match own.from {
        End::Subgraph(_) => 1,
        End::Box(number) => {
            let own = chart.boxes.get(number as usize);
            2 * usize::from(own.is_some_and(|own| can_be_subgraph(code, chart, &own.name)))
        }
    });
    counts.sum()
}

/// Whether a subgraph can have this name for Mermaid, which gives one without a name a number, as in `subGraph0`. Any number
/// counts here.
fn can_be_subgraph(code: &str, chart: &Chart, name: &str) -> bool {
    let number = name.strip_prefix("subGraph");
    let is_counted = number.is_some_and(|number| number.bytes().all(|sign| sign.is_ascii_digit()));
    let name = bare(name);
    let mut subgraphs = chart.subgraphs.iter();
    subgraphs.any(|own| is_counted || bare_name(code, own) == name)
}

/// The name of a subgraph, or its title if it has none, [`bare`].
fn bare_name<'a>(code: &'a str, own: &'a Subgraph) -> &'a str {
    bare(own.name.as_deref().unwrap_or(slice(code, own.title)))
}

/// `name` without the signs around it. Mermaid takes quotes, backticks and more away from the name of a subgraph.
fn bare(name: &str) -> &str {
    name.trim_matches(|sign: char| !sign.is_alphanumeric() && sign != '_')
}
