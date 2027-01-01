//! Changes in the code of a flowchart: an action becomes a few changed bytes.
//!
//! They are made on a copy, which is read again and has to say what is wanted and nothing else. So a way to write a text
//! that is not as safe as it looks is not taken.

mod arrow;
mod cut;
mod delete;
mod faults;
mod find;
mod insert;
mod marks;
mod numbers;
mod text;
mod wanted;

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, normalize};

use super::label::{Site, joined};
use super::lines::Span;
use super::open::{COLOR_WORDS, loses_its_end};
use super::statement::{Kind, Link, Marks, Mention, styled_links};
use super::{ArrowKind, Chart, ChartPart, Direction, Limits, Shape, Unread, read};
use crate::edit::CodeChange;
use faults::Faults;
pub use marks::Offered;
use text::{Old, written};
use wanted::Meaning;

/// What is done to a chart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    /// The part gets this text, given as it shows, with `\n` for a line break. Spaces and line breaks at its ends are left
    /// out, but for a line break at the start that was there.
    Text(ChartPart, String),
    /// An arrow from one box to another or to itself, by their numbers.
    Connect {
        /// Where it starts.
        from: u32,
        /// Where it ends.
        to: u32,
    },
    /// A new box with the text "New", and an arrow to it from the box with this number.
    NewFrom(u32),
    /// A new box alone, with the text "New".
    NewAlone,
    /// The part goes, and what is said only of it: a box with its arrows. Other boxes and arrows stay as they are.
    Delete(ChartPart),
    /// The box with this number gets this shape.
    Shape(u32, Offered),
    /// The arrow with this number is drawn like this. Only this one, also if others share its link.
    Kind(u32, ArrowKind),
    /// The chart runs to this side.
    Direction(Direction),
}

/// Why an action is not done.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// No way of writing it gives the wanted chart.
    Unwritable,
    /// The chart would be over one of the [`Limits`].
    TooLarge,
    /// A `linkStyle` has the number of an arrow, and a line is not understood. Mermaid can take that for an arrow, so
    /// nobody knows which number the next one has.
    Counted,
}

/// What an action does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Changed {
    /// In order and apart. Empty if the code has it already.
    pub changes: Vec<CodeChange>,
    /// The code after them.
    pub code: String,
    /// The chart of that.
    pub chart: Chart,
    /// The part that was changed or made.
    pub part: Option<ChartPart>,
}

/// What an action is meant to do, and how it can be written.
struct Plan<'a> {
    /// The best first.
    ways: Vec<Vec<CodeChange>>,
    wanted: Meaning<'a>,
    made: Made<'a>,
}

/// The part that an action changes or makes.
enum Made<'a> {
    Part(ChartPart),
    /// The box with this name.
    Box(&'a str),
    Nothing,
}

impl Made<'_> {
    /// The name of a new box.
    fn name(&self) -> Option<&str> {
        match self {
            Self::Box(name) => Some(name),
            Self::Part(_) | Self::Nothing => None,
        }
    }
}

/// The most ways in which an action is tried. Each is read once, and the code before.
const MAX_WAYS: usize = 4;

/// What `action` changes in `code`, whose chart is `chart`. Made on a copy and read again.
///
/// # Errors
///
/// Fails if there is no safe way to write it, or if the chart would be too large.
pub fn change(
    code: &str,
    chart: &Chart,
    action: &Action,
    limits: &Limits,
) -> Result<Changed, Refused> {
    if let Action::Text(_, text) = action {
        check_text(text, limits)?;
    }
    // The places in the chart of another code can be anywhere in this one.
    if read(code, limits).as_ref() != Ok(chart) {
        return Err(Refused::Unwritable);
    }
    let before = Meaning::of(code, chart);
    let name = insert::free_name(code, chart);
    let plan = match action {
        Action::Text(part, text) => text_plan(code, chart, *part, text, before)?,
        Action::Delete(part) => Some(delete::plan(code, chart, *part, before)?),
        Action::Shape(number, to) => marks::plan(code, chart, *number, *to, before)?,
        Action::Kind(number, kind) => arrow::plan(code, chart, *number, *kind, before)?,
        Action::Direction(to) => direction_plan(code, chart, *to, before)?,
        Action::Connect { .. } | Action::NewFrom(_) | Action::NewAlone => {
            Some(insert::plan(code, chart, action, before, &name)?)
        }
    };
    let Some(plan) = plan else {
        return Ok(Changed {
            changes: Vec::new(),
            code: code.to_owned(),
            chart: chart.clone(),
            part: part_of(action),
        });
    };
    carry_out(code, chart, plan, limits)
}

/// Makes the first box in `code`, which has no header yet: that goes below the comments, and the box, with the text
/// "New", below it.
///
/// # Errors
///
/// Fails if the code is not [`Unread::Empty`], or if the chart would not have just that box.
pub fn first_box(code: &str, limits: &Limits) -> Result<Changed, Refused> {
    if read(code, limits) != Err(Unread::Empty) {
        return Err(Refused::Unwritable);
    }
    let last_line = code.rsplit(['\n', '\r']).next().unwrap_or_default();
    let before = if last_line.trim().is_empty() {
        ""
    } else {
        "\n"
    };
    let text = format!("{before}flowchart TD\n    A[{}]", insert::TEXT);
    let changes = vec![put(code.len() as u32, text)];
    let after = apply(code, &changes).ok_or(Refused::Unwritable)?;
    let chart = read(&after, limits).map_err(|unread| match unread {
        Unread::TooLarge => Refused::TooLarge,
        _ => Refused::Unwritable,
    })?;
    let is_wanted = chart.boxes.len() == 1 && chart.unknown_lines.is_empty();
    if !is_wanted {
        return Err(Refused::Unwritable);
    }
    Ok(Changed {
        changes,
        code: after,
        chart,
        part: Some(ChartPart::Box(0)),
    })
}

/// The part that `action` changes. `None` for a new one, or one that goes.
fn part_of(action: &Action) -> Option<ChartPart> {
    match *action {
        Action::Text(part, _) => Some(part),
        Action::Shape(number, _) => Some(ChartPart::Box(number)),
        Action::Kind(number, _) => Some(ChartPart::Arrow(number)),
        _ => None,
    }
}

/// How `part` gets `text`. `None` if it has it already.
fn text_plan<'a>(
    code: &str,
    chart: &'a Chart,
    part: ChartPart,
    text: &str,
    before: Meaning<'a>,
) -> Result<Option<Plan<'a>>, Refused> {
    let old = before.text(part).filter(|_| chart.takes_text(part));
    let old = old.ok_or(Refused::Unwritable)?;
    let text = tidied(text, old);
    if old == text {
        return Ok(None);
    }
    Ok(Some(Plan {
        ways: ways(code, chart, part, &text)?,
        wanted: before.with_text(part, text),
        made: Made::Part(part),
    }))
}

/// How the chart gets to run to another side. `None` if it does already. The engine goes by the last `direction` line
/// outside all subgraphs and before the first arrow, and Mermaid by the header. So all of them change.
fn direction_plan<'a>(
    code: &str,
    chart: &Chart,
    to: Direction,
    before: Meaning<'a>,
) -> Result<Option<Plan<'a>>, Refused> {
    // These stand for a direction in Mermaid. Any other word is a part of the chart.
    const SIGNS: [&str; 4] = [">", "<", "^", "v"];
    let mut changes = Vec::new();
    match chart.header.direction {
        None => changes.push(put(chart.header.keyword.end, format!(" {}", to.word()))),
        Some(range) => {
            let old = Direction::named(slice(code, range));
            if old.is_none() && !SIGNS.contains(&slice(code, range)) {
                return Err(Refused::Unwritable);
            }
            if old != Some(to) {
                let text = to.word().to_owned();
                changes.push(CodeChange { range, text });
            }
        }
    }
    for own in chart.statements.iter().filter(|own| own.subgraph.is_none()) {
        if let Kind::Direction(range, old) = own.kind
            && old != to
        {
            // Older Mermaid does not know `TD` there.
            let word = if to == Direction::Down {
                "TB"
            } else {
                to.word()
            };
            let text = word.to_owned();
            changes.push(CodeChange { range, text });
        }
    }
    Ok((!changes.is_empty()).then(|| Plan {
        ways: vec![changes],
        wanted: before.with_direction(to),
        made: Made::Nothing,
    }))
}

/// Whether `text` can be one of a chart at all.
fn check_text(text: &str, limits: &Limits) -> Result<(), Refused> {
    // A text is never longer than its source, which has to be on one line. What is blank at its ends is left out.
    if text.trim().len() > limits.line {
        return Err(Refused::TooLarge);
    }
    let is_odd = |sign: char| sign.is_control() && !matches!(sign, '\n' | '\r' | '\t');
    if text.contains(is_odd) {
        return Err(Refused::Unwritable);
    }
    Ok(())
}

/// The first way of `plan` that gives what is wanted, and nothing more that only Mermaid refuses. One that keeps the boxes
/// and arrows in their order goes first.
fn carry_out(
    code: &str,
    chart: &Chart,
    plan: Plan<'_>,
    limits: &Limits,
) -> Result<Changed, Refused> {
    debug_assert!(plan.ways.len() <= MAX_WAYS);
    let mut refused = Refused::Unwritable;
    let mut other = None;
    let faults = Faults::of(code, chart);
    for changes in plan.ways {
        let Some(after) = apply(code, &changes).filter(|after| !is_cut(code, after, &changes))
        else {
            continue;
        };
        match read(&after, limits) {
            Ok(chart) => {
                let meaning = Meaning::of(&after, &chart);
                let is_wanted = meaning.is_alike(&plan.wanted)
                    && Faults::of(&after, &chart).are_all_in(&faults)
                    && faults::keep_quotes(code, &after, &changes);
                if !is_wanted {
                    continue;
                }
                let is_in_order = meaning.is_in_order_of(&plan.wanted, plan.made.name());
                let part = match plan.made {
                    Made::Part(part) => Some(part),
                    Made::Box(name) => {
                        let number = chart.boxes.iter().position(|own| own.name == name);
                        number.map(|number| ChartPart::Box(number as u32))
                    }
                    Made::Nothing => None,
                };
                let changed = Changed {
                    changes,
                    code: after,
                    chart,
                    part,
                };
                if is_in_order {
                    return Ok(changed);
                }
                other.get_or_insert(changed);
            }
            Err(Unread::TooLarge) => refused = Refused::TooLarge,
            Err(_) => {}
        }
    }
    other.ok_or(refused)
}

/// `text` as a chart shows it: without the spaces around each line, what is blank at its end, and the line breaks at its
/// start that `old`, the text in its place, has not.
fn tidied(text: &str, old: &str) -> String {
    let text = normalize(text, LineEnding::Lf);
    let empty = |text: &str| text.lines().take_while(|own| own.is_empty()).count();
    let text = match empty(old) {
        0 => text.trim(),
        _ => text.trim_end(),
    };
    let text = joined(text.lines());
    let added = empty(&text).saturating_sub(empty(old));
    text.split_at(added).1.to_owned()
}

/// `code` after `changes`. `None` if they are not in order or not in the code.
fn apply(code: &str, changes: &[CodeChange]) -> Option<String> {
    let mut after = String::with_capacity(code.len());
    let mut from = 0;
    for CodeChange { range, text } in changes {
        after.push_str(code.get(from..range.start as usize)?);
        after.push_str(text);
        from = range.end as usize;
    }
    after.push_str(code.get(from..)?);
    Some(after)
}

/// Whether Mermaid takes the last `;` away from a line of `after` that `changes` wrote, where it ends a sign or a statement
/// with more behind it. One at the end of the line ends a statement, which the line does too. A line that `code` has too is
/// only beside a change.
fn is_cut(code: &str, after: &str, changes: &[CodeChange]) -> bool {
    const BREAKS: [char; 2] = ['\n', '\r'];
    let is_new = |line: &str| code.split(BREAKS).all(|old| old != line);
    // The bytes that the changes before have brought, and those that they took away.
    let (mut new, mut old) = (0, 0);
    // The end of the last line that is checked. Many changes can be on one, such as the numbers of a `linkStyle`.
    let mut checked = 0;
    changes.iter().any(|CodeChange { range, text }| {
        let start = range.start as usize + new - old;
        let end = start + text.len();
        new += text.len();
        old += (range.end - range.start) as usize;
        if start < checked && end <= checked {
            return false;
        }
        let from = if text.starts_with(BREAKS) {
            start + 1
        } else {
            after[..start].rfind(BREAKS).map_or(0, |at| at + 1)
        };
        let to = after[end..].find(BREAKS).map_or(after.len(), |at| end + at);
        checked = to;
        let mut lines = after[from..to].split(BREAKS);
        lines.any(|line| is_line_cut(line) && is_new(line))
    })
}

fn is_line_cut(line: &str) -> bool {
    let mut left = line;
    // It takes one for each of the words, in this order.
    COLOR_WORDS.iter().any(|word| {
        let Some((before, behind)) = left.rsplit_once(';') else {
            return false;
        };
        let is_taken = loses_its_end(before, word);
        if is_taken {
            left = before;
        }
        is_taken && !behind.trim().is_empty()
    })
}

/// The ways to give `part` the text, the best first.
fn ways(
    code: &str,
    chart: &Chart,
    part: ChartPart,
    text: &str,
) -> Result<Vec<Vec<CodeChange>>, Refused> {
    match part {
        ChartPart::Box(number) => Ok(in_box(code, chart, number, text).unwrap_or_default()),
        ChartPart::Arrow(number) => {
            let own = chart.arrows.get(number as usize);
            let own = own.ok_or(Refused::Unwritable)?;
            let ways = arrow::with_text(code, chart, own, text).unwrap_or_default();
            arrow::for_one(code, chart, own, ways)
        }
    }
}

/// The ways to write the text of a box. It takes the place of the last one, or goes behind the first name.
fn in_box(code: &str, chart: &Chart, number: u32, text: &str) -> Option<Vec<Vec<CodeChange>>> {
    let own = chart.boxes.get(number as usize)?;
    if let Some((at, range)) = own.text_at {
        let marks = chart.mention(at)?.marks.as_ref()?;
        let old = slice(code, range);
        // The brackets are written anew where they do not fit. A quote mark there is a sign of the text.
        let is_loose = marks.shape == Shape::Loose;
        let (range, quotes) = if is_loose {
            (
                marks.range,
                Old {
                    source: old,
                    ..Old::default()
                },
            )
        } else {
            (range, old_at(code, range))
        };
        let site = marks.shape.site();
        let texts = written(text, quotes, site, line_break(old, code));
        let way = |text| match site {
            _ if is_loose => CodeChange {
                range,
                text: format!("[{text}]"),
            },
            Site::Marks => between_marks(code, range, text),
            Site::Link | Site::Settings => CodeChange { range, text },
        };
        return Some(texts.into_iter().map(|text| vec![way(text)]).collect());
    }
    if let Some(at) = own.marks {
        let marks = chart.mention(at)?.marks.as_ref()?;
        let texts = written(text, Old::default(), Site::Settings, line_break("", code));
        let ways = texts.into_iter().map(|text| {
            let own = add_setting(code, marks, &format!("label: {text}"))?;
            Some(vec![own])
        });
        return ways.collect();
    }
    let mention = chart.mention(*own.mentions.first()?)?;
    let texts = written(text, Old::default(), Site::Marks, line_break("", code));
    Some(
        texts
            .into_iter()
            .map(|text| with_marks(code, mention, &format!("[{text}]")))
            .collect(),
    )
}

/// Adds `setting` at the end of `marks`, which are `@{ }`.
fn add_setting(code: &str, marks: &Marks, setting: &str) -> Option<CodeChange> {
    let inner = slice(code, marks.range)
        .strip_prefix("@{")?
        .strip_suffix('}')?
        .trim_end();
    let end = marks.range.start + ("@{".len() + inner.len()) as u32;
    let before = if inner.is_empty() || inner.ends_with(',') {
        " "
    } else {
        ", "
    };
    Some(put(end, format!("{before}{setting}")))
}

/// Puts `text` in place of `range` between brackets or bars. Mermaid refuses a blank before a quote mark there, so it goes.
fn between_marks(code: &str, mut range: ByteRange, text: String) -> CodeChange {
    if text.starts_with('"') {
        range.start = code[..range.start as usize].trim_end().len() as u32;
    }
    CodeChange { range, text }
}

/// Puts the new `marks` behind the name of a box. For Mermaid an `&` right beside a name is a part of it, and right beside
/// marks an error, so it gets a blank on both sides.
fn with_marks(code: &str, mention: &Mention, marks: &str) -> Vec<CodeChange> {
    let (start, end) = (mention.range.start as usize, mention.range.end as usize);
    let mut changes = Vec::new();
    if let Some(before) = code[..start].strip_suffix('&') {
        if !before.ends_with(char::is_whitespace) {
            changes.push(put(start as u32 - 1, " ".to_owned()));
        }
        changes.push(put(start as u32, " ".to_owned()));
    }
    let mut marks = put(mention.name.end, marks.to_owned());
    let Some(behind) = code[end..].strip_prefix('&') else {
        changes.push(marks);
        return changes;
    };
    if mention.name.end as usize == end {
        marks.text.push(' ');
        changes.push(marks);
    } else {
        changes.extend([marks, put(end as u32, " ".to_owned())]);
    }
    if !behind.starts_with(char::is_whitespace) {
        changes.push(put(end as u32 + 1, " ".to_owned()));
    }
    changes
}

/// How a line break is written: as the first one in the text `old`, else as the first one in `code`.
fn line_break<'a>(old: &'a str, code: &'a str) -> &'a str {
    let first = |text: &'a str| {
        text.match_indices('<').find_map(|(at, _)| {
            let behind = &text[at..];
            let kinds = ["<br>", "<br/>", "<br />"].into_iter();
            let mut own = kinds.filter_map(|kind| Some((kind, behind.get(..kind.len())?)));
            own.find(|(kind, own)| own.eq_ignore_ascii_case(kind))
                .map(|(_, own)| own)
        })
    };
    first(old).or_else(|| first(code)).unwrap_or("<br>")
}

/// The text at `range`, with its quotes.
fn old_at(code: &str, range: ByteRange) -> Old<'_> {
    Old::new([
        &code[..range.start as usize],
        slice(code, range),
        &code[range.end as usize..],
    ])
}

fn put(at: u32, text: String) -> CodeChange {
    CodeChange {
        range: ByteRange::new(at, at),
        text,
    }
}

fn slice(code: &str, range: ByteRange) -> &str {
    &code[range.start as usize..range.end as usize]
}

/// All that the `linkStyle` statement at `range` names, also what is no number.
fn link_items(code: &str, range: ByteRange) -> Vec<ByteRange> {
    let own = Span {
        text: slice(code, range),
        start: range.start as usize,
    };
    styled_links(own).map(Span::range).collect()
}

#[cfg(test)]
mod tests;
