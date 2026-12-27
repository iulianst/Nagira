//! What Mermaid refuses or reads in another way, and this reader does not. An edit must not bring any of it.

use std::collections::HashSet;
use std::ops::Range;

use super::slice;
use super::wanted::without;
use crate::edit::CodeChange;
use crate::flowchart::lines::keyword;
use crate::flowchart::open::needs_marks;
use crate::flowchart::statement::{Kind, Mention, Statement};
use crate::flowchart::{Chart, End, Shape, Subgraph};

/// The faults of a chart.
pub(super) struct Faults {
    /// How many there are of each kind.
    counts: [usize; 3],
    /// What [`ignored`] finds, sorted.
    ignored: Vec<String>,
    /// Whether it [`has_loop`]. Such a chart is not edited at all.
    has_loop: bool,
}

impl Faults {
    /// Those of the chart of `code`.
    pub(super) fn of(code: &str, chart: &Chart) -> Self {
        let counts = [
            words(code, chart),
            swapped(code, chart),
            usize::from(has_taken_name(code, chart)),
        ];
        let mut ignored = ignored(code, chart);
        ignored.sort_unstable();
        Self {
            counts,
            ignored,
            has_loop: has_loop(code, chart),
        }
    }

    /// Whether `before` has all of them. One that goes does not make up for a new one of another kind.
    pub(super) fn are_all_in(&self, before: &Self) -> bool {
        let mut counts = self.counts.iter().zip(&before.counts);
        // Both are sorted, so what is before a match is not needed any more.
        let mut left = before.ignored.iter();
        let mut ignored = self.ignored.iter();
        !self.has_loop
            && !before.has_loop
            && counts.all(|(now, was)| now <= was)
            && ignored.all(|own| left.any(|other| other == own))
    }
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

/// `text` as Mermaid reads it, with each `="a"` in a tag as `='a'`. So these quote marks end no text.
pub(super) fn with_single_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in lost_quotes(text) {
        out.push_str(&text[from..at]);
        out.push('\'');
        from = at + 1;
    }
    out.push_str(&text[from..]);
    out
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
    groups(own).iter().flatten()
}

/// The lists of boxes that a statement has.
fn groups(own: &Statement) -> &[Vec<Mention>] {
    match &own.kind {
        Kind::Chain { groups, .. } => groups,
        _ => &[],
    }
}

/// The places such as `A@{ } & A[ ]`. There Mermaid reads the `@{ }` last, so the shape or the text is another one.
fn swapped(code: &str, chart: &Chart) -> usize {
    let has_settings = |own: &Mention| {
        let marks = own.marks.as_ref();
        marks.map(|marks| matches!(marks.shape, Shape::Named(_)))
    };
    let is_swapped = |pair: &&[Mention]| {
        slice(code, pair[0].name) == slice(code, pair[1].name)
            && has_settings(&pair[0]) == Some(true)
            && has_settings(&pair[1]) == Some(false)
    };
    let pairs = chart
        .statements
        .iter()
        .flat_map(groups)
        .flat_map(|group| group.windows(2));
    pairs.filter(is_swapped).count()
}

/// The classes of subgraphs that do nothing, each with the name. Mermaid makes a box for a subgraph too if a chain or a
/// `style` names it, and shows only the classes of that box then. A box or a subgraph gets those that are behind it.
fn ignored(code: &str, chart: &Chart) -> Vec<String> {
    let subgraphs = chart.named_subgraphs(code);
    if subgraphs.is_empty() {
        return Vec::new();
    }
    let mut boxes = HashSet::new();
    let mut classes = Vec::new();
    for (number, own) in (0..).zip(&chart.statements) {
        boxes.extend(
            groups(own)
                .iter()
                .flatten()
                .map(|own| slice(code, own.name)),
        );
        let Kind::Names(names) = &own.kind else {
            continue;
        };
        match (keyword(slice(code, own.range)), &names[..]) {
            // More names are one box for Mermaid, with another name.
            ("style", [name]) => {
                boxes.insert(slice(code, *name));
            }
            ("class", _) => {
                let rest = without(code, own.range, names);
                for name in names.iter().map(|name| slice(code, *name)) {
                    if let Some(own) = subgraphs.get(name) {
                        let is_ended = own.end.is_some_and(|end| end < number);
                        let own = format!("{rest} {name}");
                        classes.push((name, own, boxes.contains(name), is_ended));
                    }
                }
            }
            _ => {}
        }
    }
    let ignored = classes
        .into_iter()
        .filter_map(|(name, own, is_of_box, is_ended)| {
            let counts = if boxes.contains(name) {
                is_of_box
            } else {
                is_ended
            };
            (!counts).then_some(own)
        });
    ignored.collect()
}

/// Whether there is an arrow from a subgraph to itself. Mermaid 11 draws no chart with one if the subgraph is empty for it,
/// and each rule for when that is had a case that it got wrong. So one at a box counts too if a subgraph has its name.
fn has_loop(code: &str, chart: &Chart) -> bool {
    let subgraphs = chart.named_subgraphs(code);
    // Mermaid gives a subgraph without a name a number, as in `subGraph0`. Any number counts here.
    let is_counted = |name: &str| {
        let number = name.strip_prefix("subGraph");
        !chart.subgraphs.is_empty()
            && number.is_some_and(|number| number.bytes().all(|sign| sign.is_ascii_digit()))
    };
    let mut own = chart.arrows.iter().filter(|own| own.from == own.to);
    own.any(|own| match own.from {
        End::Subgraph(_) => true,
        End::Box(number) => {
            let own = chart.boxes.get(number as usize);
            own.is_some_and(|own| subgraphs.contains_key(&*own.name) || is_counted(&own.name))
        }
    })
}

/// The name of a subgraph, or its title if it has none, [`bare`].
fn bare_name<'a>(code: &'a str, own: &'a Subgraph) -> &'a str {
    bare(own.name.as_deref().unwrap_or(slice(code, own.title)))
}

/// `name` without the signs around it. Mermaid takes quotes, backticks and more away from the name of a subgraph.
fn bare(name: &str) -> &str {
    name.trim_matches(|sign: char| !sign.is_alphanumeric() && sign != '_')
}
