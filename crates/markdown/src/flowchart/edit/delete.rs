//! Boxes and arrows that go, with all that is said only of them.

use std::collections::HashSet;
use std::ops::Range;

use nagira_core::ByteRange;

use super::cut::{Stays, left_of, without_arrow, without_box};
use super::insert::indent;
use super::numbers::{are_uncertain, count_again, number_at};
use super::text::is_blank;
use super::wanted::Meaning;
use super::{CodeChange, Kind, Made, Plan, Refused, link_items, slice};
use crate::flowchart::statement::Statement;
use crate::flowchart::{Chart, ChartPart};

/// How `part` goes. `before` is what the chart says now.
pub(super) fn plan<'a>(
    code: &str,
    chart: &'a Chart,
    part: ChartPart,
    before: Meaning<'a>,
) -> Result<Plan<'a>, Refused> {
    if has_unclear_name(code, chart) {
        return Err(Refused::Unwritable);
    }
    let (ways, name) = match part {
        ChartPart::Box(number) => {
            let own = chart
                .boxes
                .get(number as usize)
                .ok_or(Refused::Unwritable)?;
            // What is said of an empty subgraph stays with it.
            let name = (!own.is_subgraph).then_some(&*own.name);
            (without_box(code, chart, own), name)
        }
        ChartPart::Arrow(number) => {
            let own = chart
                .arrows
                .get(number as usize)
                .ok_or(Refused::Unwritable)?;
            (without_arrow(code, chart, own), None)
        }
    };
    let has_arrow = match part {
        ChartPart::Box(number) => before.has_arrow(chart, number),
        ChartPart::Arrow(_) => true,
    };
    if has_arrow && are_uncertain(chart) {
        return Err(Refused::Counted);
    }
    let ways = ways.iter().map(|stays| changes(code, chart, stays, name));
    let ways: Vec<_> = ways.collect();
    // The box of an empty subgraph is nowhere else in the code.
    if ways.iter().all(Vec::is_empty) {
        return Err(Refused::Unwritable);
    }
    Ok(Plan {
        ways,
        wanted: before.without(code, chart, part),
        made: Made::Nothing,
    })
}

/// The changes that leave only `stays` of some statements, and nothing that is said of the box `name` or of an arrow that
/// is gone.
pub(super) fn changes(
    code: &str,
    chart: &Chart,
    stays: &Stays<'_>,
    name: Option<&str>,
) -> Vec<CodeChange> {
    let order = order(chart, stays);
    let left: HashSet<u32> = order.iter().copied().collect();
    let is_gone = |number: u32| !left.contains(&number);
    let names_gone = names_gone(code, chart, &left);
    let named_subgraphs = chart.named_subgraphs(code);
    let mut changes = Vec::new();
    let mut gone = Vec::with_capacity(chart.statements.len());
    let mut parts = stays.iter().peekable();
    for (number, own) in (0..).zip(&chart.statements) {
        gone.push(match &own.kind {
            Kind::Chain { .. } => match parts.next_if(|part| part.0 == number) {
                Some((_, parts)) if !parts.is_empty() => {
                    let between = between(code, chart, number as usize);
                    changes.extend(left_of(code, chart, number, parts, &between));
                    false
                }
                own => own.is_some(),
            },
            Kind::Names(names) => {
                let is_named = |range: &ByteRange| {
                    let own = slice(code, *range);
                    // Mermaid takes it for a subgraph with this name too.
                    (name == Some(own) || names_gone.contains(own))
                        && !named_subgraphs.contains_key(own)
                };
                without_items(names, is_named, &mut changes)
            }
            Kind::LinkStyle(numbers) => {
                let is_named = |range: &ByteRange| {
                    number_at(numbers, *range)
                        .is_some_and(|own| (own as usize) < chart.arrows.len() && is_gone(own))
                };
                without_items(&link_items(code, own.range), is_named, &mut changes)
            }
            Kind::LinkSettings(name) => names_gone.contains(slice(code, *name)),
            _ => false,
        });
    }
    // Such a line counts only before the first arrow, so it must not begin to.
    let first = |numbers: &mut dyn Iterator<Item = u32>| {
        let statement = |number: u32| chart.arrows[number as usize].link.statement as usize;
        numbers.next().map_or(usize::MAX, statement)
    };
    let was_first = first(&mut (0..chart.arrows.len() as u32));
    let is_first = first(&mut order.iter().copied());
    for number in was_first..is_first.min(gone.len()) {
        let own = &chart.statements[number];
        gone[number] |= matches!(own.kind, Kind::Direction(..)) && own.subgraph.is_none();
    }
    changes.extend(lines(code, chart, &gone));
    let order: Vec<_> = order.into_iter().map(Some).collect();
    changes.extend(count_again(chart, &order));
    changes.sort_by_key(|own| (own.range.start, own.range.end));
    take_blanks(code, &mut changes);
    changes
}

/// Takes the blanks behind what goes at the end of a statement along. Behind marks and brackets, Mermaid refuses one before
/// a `;` or the end of the line.
fn take_blanks(code: &str, changes: &mut [CodeChange]) {
    let mut next = code.len() as u32;
    for CodeChange { range, text } in changes.iter_mut().rev() {
        let behind = &code[range.end as usize..];
        let rest = behind.trim_start_matches(|sign| is_blank(sign) && !BREAKS.contains(&sign));
        let end = range.end + (behind.len() - rest.len()) as u32;
        let is_end = rest.is_empty() || rest.starts_with(';') || rest.starts_with(BREAKS);
        let is_line = code[..range.end as usize].ends_with(BREAKS);
        if text.is_empty() && is_end && !is_line && end <= next {
            range.end = end;
        }
        next = range.start;
    }
}

/// The names of arrows that are not `left`. If more have the same one, it is that of the first for Mermaid.
fn names_gone<'a>(code: &'a str, chart: &'a Chart, left: &HashSet<u32>) -> HashSet<&'a str> {
    let mut names = HashSet::<&str>::new();
    let mut gone = HashSet::new();
    for (number, own) in (0..).zip(&chart.arrows) {
        let name = chart.arrow_name(own).map(|name| slice(code, name));
        if let Some(name) = name.filter(|name| names.insert(name))
            && !left.contains(&number)
        {
            gone.insert(name);
        }
    }
    gone
}

/// Whether it is not clear what the name of an arrow means. If a box has it too, Mermaid takes some places of the box for the
/// arrow. If the last box before the arrow is in its list twice, the name is that of the first of the two.
pub(super) fn has_unclear_name(code: &str, chart: &Chart) -> bool {
    let boxes: HashSet<&str> = chart.boxes.iter().map(|own| &*own.name).collect();
    chart.statements.iter().any(|own| {
        let Kind::Chain { groups, links } = &own.kind else {
            return false;
        };
        links.iter().zip(groups).any(|(link, before)| {
            let mut before = before.iter().rev().map(|own| slice(code, own.name));
            let last = before.next();
            link.name.is_some_and(|name| {
                boxes.contains(slice(code, name)) || before.any(|own| Some(own) == last)
            })
        })
    })
}

/// The numbers of the arrows that are left, in their new order.
fn order(chart: &Chart, stays: &Stays<'_>) -> Vec<u32> {
    let mut order = Vec::with_capacity(chart.arrows.len());
    let mut from = 0;
    for (statement, parts) in stays {
        let own = |number: u32| {
            chart
                .arrows
                .partition_point(|own| own.link.statement < number)
        };
        let [start, end] = [own(*statement), own(*statement + 1)];
        order.extend(from as u32..start as u32);
        order.extend(parts.iter().flat_map(|part| part.arrows(chart, *statement)));
        from = end;
    }
    order.extend(from as u32..chart.arrows.len() as u32);
    order
}

/// Takes the items of a list that `goes` names out of it. Whether none is left, and so the statement has to go.
fn without_items(
    items: &[ByteRange],
    goes: impl Fn(&ByteRange) -> bool,
    changes: &mut Vec<CodeChange>,
) -> bool {
    let goes: Vec<bool> = items.iter().map(goes).collect();
    if !goes.contains(&false) {
        return !goes.is_empty();
    }
    for run in runs(&goes) {
        let range = match items.get(run.end) {
            Some(next) => ByteRange::new(items[run.start].start, next.start),
            None => ByteRange::new(items[run.start - 1].end, items[run.end - 1].end),
        };
        changes.push(cut(range));
    }
    false
}

/// Each run of `true`.
fn runs(all: &[bool]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (number, _) in all.iter().enumerate().filter(|(_, own)| **own) {
        match runs.last_mut().filter(|run| run.end == number) {
            Some(run) => run.end += 1,
            None => runs.push(number..number + 1),
        }
    }
    runs
}

/// Takes out the statements that are `gone`, with their lines if nothing else is on them.
fn lines(code: &str, chart: &Chart, gone: &[bool]) -> Vec<CodeChange> {
    let all = &chart.statements;
    let mut cuts: Vec<ByteRange> = Vec::new();
    let mut start = 0;
    while start < all.len() {
        // The statements of one line.
        let mut end = start + 1;
        while end < all.len() && is_one_line(code, all[end - 1].range.end, all[end].range.start) {
            end += 1;
        }
        for own in cuts_of_line(code, chart, start..end, gone) {
            add_cut(code, &mut cuts, own);
        }
        start = end;
    }
    cuts.into_iter().map(cut).collect()
}

/// What goes of the line with these statements.
fn cuts_of_line(code: &str, chart: &Chart, line: Range<usize>, gone: &[bool]) -> Vec<ByteRange> {
    let all = &chart.statements;
    let header = chart.header.keyword.end;
    let has_header = is_one_line(code, header, all[line.start].range.start);
    let has_comment = |number: usize| {
        let range = ByteRange::new(all[number - 1].range.end, all[number].range.start);
        slice(code, range).contains("%%")
    };
    let mut cuts = Vec::new();
    let mut first = line.start;
    for last in line.clone() {
        let next = last + 1;
        if !gone[last] {
            first = next;
            continue;
        }
        // A comment between two statements stays.
        if next < line.end && gone[next] && !has_comment(next) {
            continue;
        }
        let (from, to) = (all[first].range.start, all[last].range.end);
        let before = match first {
            own if own > line.start => Some(all[own - 1].range.end),
            _ => has_header.then_some(header),
        };
        cuts.push(match before {
            _ if next < line.end && !has_comment(next) => {
                ByteRange::new(from, all[next].range.start)
            }
            Some(before) => ByteRange::new(kept_end(code, before, from), to),
            // Without its `;`, the comment would take the next one with it.
            None if gone[next..line.end].contains(&false) => ByteRange::new(from, to),
            None => whole_line(code, from, to),
        });
        first = next;
    }
    cuts
}

/// Adds `own` to the `cuts` before it. The last line goes with the line break before it.
fn add_cut(code: &str, cuts: &mut Vec<ByteRange>, mut own: ByteRange) {
    // If the line above it goes too, that is the one before both.
    while let Some(before) = cuts.pop_if(|before| own.start < before.end) {
        own.start = without_break(code, before.start);
    }
    // With a blank line between them, those above go with the breaks before them too. Else the two cuts would touch, and
    // the blank line would not be known as one that stays.
    if code[own.start as usize..].starts_with(BREAKS) {
        let mut start = own.start;
        for before in cuts.iter_mut().rev() {
            if before.end != start || !code[..start as usize].ends_with(BREAKS) {
                break;
            }
            start = before.start;
            *before = ByteRange::new(without_break(code, start), without_break(code, before.end));
        }
    }
    cuts.push(own);
}

/// Where what stays between the bytes `from` and `to` of a line ends: before the last `;` and the blanks around it. A comment
/// there can end with a sign that has a `;` of its own, such as `&amp;`, so only one goes behind it.
fn kept_end(code: &str, from: u32, to: u32) -> u32 {
    let text = slice(code, ByteRange::new(from, to));
    let is_between = |sign: char| sign == ';' || sign.is_whitespace();
    let kept = if text.contains("%%") {
        let text = text.trim_end();
        text.strip_suffix(';').unwrap_or(text).trim_end()
    } else {
        text.trim_end_matches(is_between)
    };
    from + kept.len() as u32
}

const BREAKS: [char; 2] = ['\n', '\r'];

fn is_one_line(code: &str, from: u32, to: u32) -> bool {
    !slice(code, ByteRange::new(from, to)).contains(BREAKS)
}

/// The line of the bytes from `start` to `end` with its line break, or with the one before it if it is the last one. If
/// more is on it, that stays.
fn whole_line(code: &str, start: u32, end: u32) -> ByteRange {
    let line_start = code[..start as usize].rfind(BREAKS).map_or(0, |at| at + 1);
    let behind = &code[end as usize..];
    let len = behind.find(BREAKS).unwrap_or(behind.len());
    let rest = &behind[..len];
    let is_all = |text: &str| text.chars().all(|sign| sign == ';' || sign.is_whitespace());
    if !is_all(&code[line_start..start as usize]) || !is_all(rest) {
        // Only a comment stays, and for Mermaid that begins the line.
        let comment = rest.find("%%").filter(|&at| is_all(&rest[..at]));
        return ByteRange::new(start, end + comment.unwrap_or(0) as u32);
    }
    let line_end = end as usize + len;
    let break_len = |text: &str| if text.starts_with("\r\n") { 2 } else { 1 };
    if line_end < code.len() {
        let end = line_end + break_len(&code[line_end..]);
        return ByteRange::new(line_start as u32, end as u32);
    }
    ByteRange::new(without_break(code, line_start as u32), line_end as u32)
}

/// Where the line break in front of byte `at` starts.
fn without_break(code: &str, at: u32) -> u32 {
    let before = &code[..at as usize];
    let line = before.strip_suffix("\r\n");
    line.or_else(|| before.strip_suffix(BREAKS))
        .unwrap_or(before)
        .len() as u32
}

/// What is between the parts of a statement: a new line, or a `;` if more is on its line.
fn between(code: &str, chart: &Chart, number: usize) -> String {
    let all: &[Statement] = &chart.statements;
    let own = all[number].range;
    let before = match number.checked_sub(1) {
        Some(before) => all[before].range.end,
        None => chart.header.keyword.end,
    };
    let is_shared = is_one_line(code, before, own.start)
        || all
            .get(number + 1)
            .is_some_and(|next| is_one_line(code, own.end, next.range.start));
    if is_shared {
        "; ".to_owned()
    } else {
        format!("\n{}", indent(code, own.start))
    }
}

fn cut(range: ByteRange) -> CodeChange {
    CodeChange {
        range,
        text: String::new(),
    }
}
