//! Changes in the code of a flowchart: an action becomes a few changed bytes.
//!
//! They are made on a copy, which is read again and has to say what is wanted and nothing else. So a way to write a text
//! that is not as safe as it looks is not taken.

mod cut;
mod delete;
mod faults;
mod find;
mod insert;
mod numbers;
mod text;
mod wanted;

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, normalize};

use super::label::Site;
use super::lines::Span;
use super::open::{COLOR_WORDS, loses_its_end};
use super::statement::{Kind, Link, Mention, styled_links};
use super::{Chart, ChartPart, Head, Limits, Shape, Unread, read};
use crate::edit::CodeChange;
use faults::Faults;
use text::{Old, is_blank, written};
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
    /// The chart after them.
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
        Action::Text(part, text) => {
            let old = before.text(*part).filter(|_| chart.takes_text(*part));
            let old = old.ok_or(Refused::Unwritable)?;
            let text = tidied(text, old);
            if old == text {
                return Ok(Changed {
                    changes: Vec::new(),
                    chart: chart.clone(),
                    part: Some(*part),
                });
            }
            Plan {
                ways: ways(code, chart, *part, &text),
                wanted: before.with_text(*part, text),
                made: Made::Part(*part),
            }
        }
        Action::Delete(part) => delete::plan(code, chart, *part, before)?,
        new => insert::plan(code, chart, new, before, &name)?,
    };
    carry_out(code, chart, plan, limits)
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
    let lines: Vec<&str> = text.trim_end().lines().map(str::trim).collect();
    let empty =
        |text: &mut dyn Iterator<Item = &str>| text.take_while(|own| own.is_empty()).count();
    let added = empty(&mut lines.iter().copied()).saturating_sub(empty(&mut old.lines()));
    lines[added..].join("\n")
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
fn ways(code: &str, chart: &Chart, part: ChartPart, text: &str) -> Vec<Vec<CodeChange>> {
    let ways = match part {
        ChartPart::Box(number) => in_box(code, chart, number, text),
        ChartPart::Arrow(number) => at_arrow(code, chart, number, text),
    };
    ways.unwrap_or_default()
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
        let texts = written(text, Old::default(), Site::Settings, line_break("", code));
        return Some(
            texts
                .into_iter()
                .map(|text| vec![put(end, format!("{before}label: {text}"))])
                .collect(),
        );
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

/// The ways to write the text of an arrow, with those that share its link.
fn at_arrow(code: &str, chart: &Chart, number: u32, text: &str) -> Option<Vec<Vec<CodeChange>>> {
    let own = chart.arrows.get(number as usize)?;
    let link = chart.link(own.link)?;
    if text.is_empty() {
        return Some(vec![without_text(code, link)]);
    }
    let has_text = own.text.is_some();
    let range = if has_text {
        Some(own.place)
    } else {
        link.bars.map(|bars| bars.text)
    };
    let is_inner = has_text && link.inner.is_some_and(|inner| inner.text == own.place);
    let site = if is_inner { Site::Link } else { Site::Marks };
    let mut old = range.map(|range| old_at(code, range)).unwrap_or_default();
    // Mermaid reads the dashes with the blank before them. A letter that would be a head gets one from `apart`.
    old.is_apart |= is_inner
        && (code[..link.marks.start as usize].ends_with(is_blank)
            || text.starts_with(HEADS) && !old.source.starts_with('`'));
    let texts = written(text, old, site, line_break(old.source, code));
    let way = |text: String| match range {
        Some(range) if is_inner => CodeChange {
            range,
            text: apart(code, range, &text),
        },
        Some(range) => between_marks(code, range, text),
        None => CodeChange {
            range: spare_blanks(code, link.marks.end),
            text: format!("|{text}|"),
        },
    };
    Some(texts.into_iter().map(|text| vec![way(text)]).collect())
}

/// The blanks from `start` on without the last one. Mermaid 11 refuses more than one behind the text of an arrow.
fn spare_blanks(code: &str, start: u32) -> ByteRange {
    let behind = &code[start as usize..];
    let is_spare = |sign: char| is_blank(sign) && !matches!(sign, '\n' | '\r');
    let blanks = &behind[..behind.len() - behind.trim_start_matches(is_spare).len()];
    let last = blanks.char_indices().next_back().map_or(0, |(at, _)| at);
    ByteRange::new(start, start + last as u32)
}

/// The letters that are a head of an arrow beside its dashes.
const HEADS: [char; 2] = ['o', 'x'];

/// `text`, which comes in place of `range` within an arrow, with a blank where it begins or ends with a letter that would
/// be a head of the arrow for Mermaid.
fn apart(code: &str, range: ByteRange, text: &str) -> String {
    let is_blank = char::is_whitespace;
    let is_before = text.starts_with(HEADS) && !code[..range.start as usize].ends_with(is_blank);
    let is_behind = text.ends_with(HEADS) && !code[range.end as usize..].starts_with(is_blank);
    let blank = |is_there| if is_there { " " } else { "" };
    [blank(is_before), text, blank(is_behind)].concat()
}

/// Takes the texts of an arrow away with their marks.
fn without_text(code: &str, link: &Link) -> Vec<CodeChange> {
    let mut changes = Vec::new();
    if let Some(inner) = link.inner {
        // `-- text -->` keeps its end, and `-. text .->` its first dash too.
        let is_dotted = slice(code, inner.marks) == "-.";
        let end = inner.text.end as usize;
        let blanks = code[end..].len() - code[end..].trim_start().len();
        let start = inner.marks.start + u32::from(is_dotted);
        changes.push(CodeChange {
            range: ByteRange::new(start, (end + blanks) as u32),
            text: String::new(),
        });
    }
    if let Some(bars) = link.bars {
        // The next name must not touch a head that is a letter, nor give the arrow one.
        let behind = &code[bars.marks.end as usize..];
        let is_close = match link.kind.end {
            Head::Arrow => false,
            Head::Round | Head::Cross => !behind.starts_with(char::is_whitespace),
            Head::None => behind.starts_with(['o', 'x']),
        };
        changes.push(CodeChange {
            range: ByteRange::new(link.marks.end, bars.marks.end),
            text: if is_close { " " } else { "" }.to_owned(),
        });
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
