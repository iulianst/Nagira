//! Finds the formulas of a document. A paragraph, heading or table cell that has one is read again, so that nothing in
//! a formula is Markdown.

mod again;
mod containers;
#[cfg(test)]
mod tests;

use std::ops::Range;

use rune_markdown::{Event, LinkType, Parser, Tag, TagEnd};

use crate::{Definitions, Part, Signs, options};
use again::Source;
use containers::Container;

/// A part of a text, and where it is.
type Placed<'a> = (Part<'a>, Range<usize>);

/// The inline events of one paragraph, heading or table cell.
struct Leaf<'a> {
    events: Vec<(Event<'a>, Range<usize>)>,
    /// The block quotes and list items that are open around it, the outermost first.
    containers: Vec<Container>,
    is_cell: bool,
}

struct Formula {
    /// With its signs.
    range: Range<usize>,
    signs: Signs,
}

/// The parts of `text`, which is without its front matter, with those of each paragraph, heading and cell that has a
/// formula read again.
pub(crate) fn parts(text: &str) -> Vec<Placed<'_>> {
    let mut parts = Vec::new();
    let mut leaf = Leaf {
        events: Vec::new(),
        containers: Vec::new(),
        is_cell: false,
    };
    let mut is_raw = false;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        if !is_raw && is_inline(&event) {
            leaf.events.push((event, range));
            continue;
        }
        finish(text, &mut leaf, &mut parts);
        match &event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => is_raw = true,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => is_raw = false,
            Event::Start(Tag::BlockQuote(_)) => leaf.containers.push(Container::Quote),
            Event::Start(Tag::Item) => {
                let item = Container::item(text, &leaf.containers, range.start);
                leaf.containers.push(item);
            }
            Event::End(TagEnd::BlockQuote(_) | TagEnd::Item) => {
                leaf.containers.pop();
            }
            Event::Start(Tag::TableCell) => leaf.is_cell = true,
            Event::End(TagEnd::TableCell) => leaf.is_cell = false,
            _ => {}
        }
        parts.push((Part::Event(event), range));
    }
    finish(text, &mut leaf, &mut parts);
    parts
}

/// The parts of `text`, one paragraph, heading or cell without prefixes, with its formulas.
pub(crate) fn find<'a>(text: &'a str, definitions: &Definitions) -> Vec<Placed<'a>> {
    let events = Parser::new_inline_with_refs(text, options(), &definitions.0);
    let mut leaf = Leaf {
        events: events.into_offset_iter().collect(),
        containers: Vec::new(),
        is_cell: false,
    };
    let mut parts = Vec::new();
    finish(text, &mut leaf, &mut parts);
    parts
}

/// Whether `event` belongs to a leaf when it is not in a code or HTML block.
fn is_inline(event: &Event<'_>) -> bool {
    match event {
        Event::Start(tag) => matches!(
            tag,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ),
        Event::End(tag) => matches!(
            tag,
            TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image
        ),
        Event::Rule | Event::Html(_) | Event::TaskListMarker(_) => false,
        _ => true,
    }
}

/// Moves the parts of the leaf that has ended to `parts`.
fn finish<'a>(text: &str, leaf: &mut Leaf<'a>, parts: &mut Vec<Placed<'a>>) {
    if let Some(again) = with_formulas(text, leaf) {
        leaf.events.clear();
        parts.extend(again);
    } else {
        let events = leaf.events.drain(..);
        parts.extend(events.map(|(event, range)| (Part::Event(event), range)));
    }
}

/// The parts of `leaf` with its formulas. `None` when it stays as it was read.
fn with_formulas<'a>(text: &str, leaf: &Leaf<'a>) -> Option<Vec<Placed<'a>>> {
    let range = leaf.range(text)?;
    let written = &text[range.clone()];
    // Most leaves end here. One `$` in a document must not cost work for all of it.
    if !written.contains('$') || written.contains(again::MARK) {
        return None;
    }
    let source = Source::new(text, leaf, range);
    let formulas = formulas(&source, leaf);
    if formulas.is_empty() {
        return None;
    }
    again::read_again(&source, leaf, &formulas)
}

impl Leaf<'_> {
    /// From its first event to the furthest end of one. `None` when it has no events.
    fn range(&self, text: &str) -> Option<Range<usize>> {
        let (_, first) = self.events.first()?;
        let end = self.events.iter().map(|(_, range)| range.end).max()?;
        Some(place(text, first)..end)
    }
}

/// Where an event is written. The range of an escaped sign is without its `\`.
fn place(text: &str, range: &Range<usize>) -> usize {
    let is_sign = text
        .as_bytes()
        .get(range.start)
        .is_some_and(u8::is_ascii_punctuation);
    range.start - usize::from(is_sign && is_escaped(text, range.start))
}

/// Whether the character at `at` has an odd number of `\` before it.
pub(crate) fn is_escaped(text: &str, at: usize) -> bool {
    let before = text.as_bytes()[..at].iter().rev();
    before.take_while(|&&byte| byte == b'\\').count() % 2 == 1
}

/// Some `$` in a row.
struct Run {
    range: Range<usize>,
    /// The innermost link or image it is in, by its number.
    link: Option<usize>,
}

/// The formulas of `leaf`, in order.
fn formulas(source: &Source<'_>, leaf: &Leaf<'_>) -> Vec<Formula> {
    let runs = runs(source.text, leaf);
    let (mut codes, mut with_tex) = (Vec::new(), Vec::new());
    for (event, range) in &leaf.events {
        if let Event::Code(code) = event {
            codes.push(range.clone());
            // A formula of only spaces would show nothing.
            if !code.trim().is_empty() {
                with_tex.push(range.clone());
            }
        }
    }
    let in_code = code_formulas(&runs, &with_tex);
    let mut found = pairs(source, &runs, &codes, &in_code);
    found.extend(in_code.into_iter().map(|range| {
        let code = source.text[range.clone()].trim_start_matches('$');
        let ticks = code.len() - code.trim_start_matches('`').len();
        let signs = Signs::Ticks(ticks as u32);
        Formula { range, signs }
    }));
    found.sort_by_key(|formula| formula.range.start);
    found
}

/// The runs of `$` that can be signs of a formula.
fn runs(text: &str, leaf: &Leaf<'_>) -> Vec<Run> {
    let mut runs = Vec::new();
    // The links that are open, by number, and whether each is an address in `<>`.
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut count = 0;
    for (event, range) in &leaf.events {
        match event {
            Event::Start(Tag::Link { link_type, .. } | Tag::Image { link_type, .. }) => {
                let is_address = matches!(link_type, LinkType::Autolink | LinkType::Email);
                open.push((count, is_address));
                count += 1;
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                open.pop();
            }
            // A text that is not as it is written has no signs: it comes from an entity.
            Event::Text(found) if is_written(found, &text[range.clone()]) => match open.last() {
                Some((_, true)) => {}
                link => add_runs(text, range, link.map(|&(number, _)| number), &mut runs),
            },
            _ => {}
        }
    }
    runs
}

/// Whether `shown` is the text of `source`, in which only a null character shows as another one.
fn is_written(shown: &str, source: &str) -> bool {
    shown == source || source.contains('\0') && shown == source.replace('\0', "\u{fffd}")
}

/// Adds the `$` in `range`, which is in `link`, to `runs`. The first can go on with the last run there.
fn add_runs(text: &str, range: &Range<usize>, link: Option<usize>, runs: &mut Vec<Run>) {
    for (offset, _) in text[range.clone()].match_indices('$') {
        let at = range.start + offset;
        if is_escaped(text, at) {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.range.end == at && run.link == link => run.range.end += 1,
            _ => runs.push(Run {
                range: at..at + 1,
                link,
            }),
        }
    }
}

/// The ranges of the formulas in inline code, with their signs.
fn code_formulas(runs: &[Run], codes: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for code in codes {
        let next = runs.partition_point(|run| run.range.end < code.start);
        let [before, after, ..] = &runs[next..] else {
            break;
        };
        let has_signs = before.range.end == code.start && after.range.start == code.end;
        let is_used = found.last().is_some_and(|last| last.end >= code.start);
        if has_signs && !is_used {
            found.push(code.start - 1..code.end + 1);
        }
    }
    found
}

/// The formulas between two runs of the same length. The runs that have a sign of one in `in_code` are left out.
fn pairs(
    source: &Source<'_>,
    runs: &[Run],
    codes: &[Range<usize>],
    in_code: &[Range<usize>],
) -> Vec<Formula> {
    let free: Vec<&Run> = runs
        .iter()
        .filter(|run| !overlaps(in_code, &run.range))
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = free.get(at) {
        let between = |close: usize| between(open, free.get(close)?, in_code);
        let pair = match open.range.len() {
            1 => between(at + 1)
                .filter(|range| free[at + 1].range.len() == 1 && !overlaps(codes, range))
                .filter(|range| !is_money(source, range))
                .map(|_| (at + 1, Signs::Dollar)),
            // The next search starts at the run found here at the earliest, so none is gone past twice.
            2 => (at + 1..free.len())
                .find(|&next| free[next].range.len() == 2)
                .filter(|&close| {
                    between(close)
                        .is_some_and(|range| !is_blank(source, &range) && !is_one(codes, &range))
                })
                .map(|close| (close, Signs::Dollars)),
            // Three or more are no sign.
            _ => None,
        };
        let Some((close, signs)) = pair else {
            at += 1;
            continue;
        };
        found.push(Formula {
            range: open.range.start..free[close].range.end,
            signs,
        });
        at = close + 1;
    }
    found
}

/// What is between two runs, if they are in the same link and no formula in inline code is between them.
fn between(open: &Run, close: &Run, in_code: &[Range<usize>]) -> Option<Range<usize>> {
    let between = open.range.end..close.range.start;
    (open.link == close.link && !overlaps(in_code, &between)).then_some(between)
}

/// Whether one of `ranges`, which are in order and apart, has a part of `range`.
fn overlaps(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    let next = ranges.partition_point(|one| one.end <= range.start);
    ranges.get(next).is_some_and(|one| one.start < range.end)
}

/// Whether `range` is one of `ranges`, which are in order and apart. Inline code with signs right beside it is a formula
/// already, unless it has only spaces: then it is none with `$$` either.
fn is_one(ranges: &[Range<usize>], range: &Range<usize>) -> bool {
    let next = ranges.partition_point(|one| one.start < range.start);
    ranges.get(next) == Some(range)
}

fn is_blank(source: &Source<'_>, between: &Range<usize>) -> bool {
    source.shown(between.clone()).trim().is_empty()
}

/// Whether the single `$` around `between` are those of amounts and not of a formula.
fn is_money(source: &Source<'_>, between: &Range<usize>) -> bool {
    let before = source.text[..between.start - 1].chars().next_back();
    let after = source.text[between.end + 1..].chars().next();
    let is_letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    // Without the quote marks, so that a sign behind one comes after a line break.
    let tex = source.shown(between.clone());
    is_letter(before)
        || is_letter(after)
        || tex.starts_with(char::is_whitespace)
        || tex.ends_with(char::is_whitespace)
}
