//! Finds the formulas of a document. A paragraph, heading or table cell that has one, or a plain web address, is read
//! again, so that nothing in these is Markdown.

pub(crate) mod again;
mod containers;
#[cfg(test)]
pub(crate) mod tests;

use std::ops::Range;

use rune_markdown::{Event, LinkType, Parser, Tag, TagEnd};

use crate::web::{WebAddress, may_have_address, web_addresses};
use crate::{Definitions, Part, Signs, options};
use again::Source;
use containers::Container;

/// A part of a text, and where it is.
type Placed<'a> = (Part<'a>, Range<usize>);

/// The inline events of one paragraph, heading or table cell.
pub(crate) struct Leaf<'a> {
    pub(crate) events: Vec<(Event<'a>, Range<usize>)>,
    /// The block quotes and list items that are open around it, the outermost first.
    containers: Vec<Container>,
    is_cell: bool,
}

struct Formula {
    /// With its signs.
    range: Range<usize>,
    signs: Signs,
}

/// What plain web addresses are.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Addresses {
    Links,
    Text,
}

/// The parts of `text`, which is without its front matter, with those of each paragraph, heading and cell that has a
/// formula or a web address read again.
pub(crate) fn parts(text: &str) -> Vec<Placed<'_>> {
    parts_with(text, Addresses::Links)
}

/// As [`parts`], with web addresses as text, as in a field. So each part has its own place.
#[cfg(test)]
pub(crate) fn parts_of_fields(text: &str) -> Vec<Placed<'_>> {
    parts_with(text, Addresses::Text)
}

fn parts_with(text: &str, addresses: Addresses) -> Vec<Placed<'_>> {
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
        finish(text, &mut leaf, addresses, &mut parts);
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
    finish(text, &mut leaf, addresses, &mut parts);
    parts
}

/// The parts of `text`, one paragraph, heading or cell without prefixes, with the formulas that [`parts`] finds. Its web
/// addresses stay text.
pub(crate) fn find<'a>(text: &'a str, definitions: &Definitions) -> Vec<Placed<'a>> {
    let events = Parser::new_inline_with_refs(text, options(), &definitions.0);
    let mut leaf = Leaf {
        events: events.into_offset_iter().collect(),
        containers: Vec::new(),
        is_cell: false,
    };
    let mut parts = Vec::new();
    finish(text, &mut leaf, Addresses::Text, &mut parts);
    parts
}

/// Where the formulas and web addresses are in `text`, the text of one paragraph, heading or cell without what is before
/// its lines. They have no Markdown.
pub(crate) fn literals(text: &str, definitions: &Definitions) -> Vec<Range<usize>> {
    if !text.contains('$') && !may_have_address(text) {
        return Vec::new();
    }
    let events = Parser::new_inline_with_refs(text, options(), &definitions.0).into_offset_iter();
    let leaf = Leaf {
        events: events.collect(),
        containers: Vec::new(),
        is_cell: false,
    };
    let Some((source, formulas, addresses)) = found(text, &leaf) else {
        return Vec::new();
    };
    let Some(parts) = again::read_again(&source, &leaf, &formulas, &addresses) else {
        return Vec::new();
    };
    let has = |is_it: &dyn Fn(&Part<'_>) -> bool| parts.iter().any(|(part, _)| is_it(part));
    let mut literals = Vec::new();
    if has(&|part| matches!(part, Part::Formula { .. })) {
        literals.extend(formulas.into_iter().map(|formula| formula.range));
    }
    let formulas = literals.len();
    for address in addresses {
        let is_link = |part: &Part<'_>| match part {
            Part::Event(Event::Start(Tag::Link { dest_url, .. })) => **dest_url == *address.dest,
            _ => false,
        };
        if has(&is_link) && !overlaps(&literals[..formulas], &address.range) {
            literals.push(address.range);
        }
    }
    literals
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
fn finish<'a>(text: &str, leaf: &mut Leaf<'a>, addresses: Addresses, parts: &mut Vec<Placed<'a>>) {
    let again = found(text, leaf).and_then(|(source, formulas, found)| match addresses {
        Addresses::Links => again::read_again(&source, leaf, &formulas, &found),
        Addresses::Text => {
            let read = again::with_formulas(&source, leaf, &formulas);
            read.map(|(_, parts)| parts)
        }
    });
    if let Some(again) = again {
        leaf.events.clear();
        parts.extend(again);
    } else {
        let events = leaf.events.drain(..);
        parts.extend(events.map(|(event, range)| (Part::Event(event), range)));
    }
}

/// The source of `leaf` with its formulas and web addresses. `None` when it has none.
fn found<'t>(
    text: &'t str,
    leaf: &Leaf<'_>,
) -> Option<(Source<'t>, Vec<Formula>, Vec<WebAddress>)> {
    let range = leaf.range(text)?;
    let written = &text[range.clone()];
    // Most leaves end here. One `$` in a document must not cost work for all of it.
    let (has_signs, may_have_address) = (written.contains('$'), may_have_address(written));
    if !(has_signs || may_have_address) || written.contains(again::MARK) {
        return None;
    }
    let source = Source::new(text, leaf, range.clone());
    let addresses = if may_have_address {
        web_addresses(&source, leaf)
    } else {
        Vec::new()
    };
    let formulas = if has_signs {
        formulas(&source, leaf, &addresses)
    } else {
        Vec::new()
    };
    Some((source, formulas, addresses))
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

/// The formulas of `leaf`, in order. Of a formula and one of `addresses` that overlap, the one that starts first wins.
/// No `$` in an address that wins is a sign, or it would take the partner of another one.
fn formulas(source: &Source<'_>, leaf: &Leaf<'_>, addresses: &[WebAddress]) -> Vec<Formula> {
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

    let mut addresses = addresses.iter().map(|one| &one.range).peekable();
    let mut found = Vec::new();
    // Where the last formula or address that won ends.
    let mut end = 0;
    let mut at = 0;
    while let Some(open) = runs.get(at) {
        while let Some(address) = addresses.next_if(|one| one.start < open.range.start) {
            if address.start >= end {
                end = address.end;
            }
        }
        // The run can end one formula in code and start the next.
        let from = open.range.start.max(end);
        if let Some(range) = code_formula(&runs, at, &with_tex).filter(|one| one.start >= from) {
            end = range.end;
            at += 1;
            let code = source.text[range.clone()].trim_start_matches('$');
            let ticks = code.len() - code.trim_start_matches('`').len();
            let signs = Signs::Ticks(ticks as u32);
            found.push(Formula { range, signs });
            continue;
        }
        let pair = (from == open.range.start).then(|| pair(source, &runs, at, &codes, &in_code));
        let Some((close, signs)) = pair.flatten() else {
            at += 1;
            continue;
        };
        end = runs[close].range.end;
        at = close + 1;
        found.push(Formula {
            range: open.range.start..end,
            signs,
        });
    }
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

/// The ranges of the formulas in inline code, with their signs, if there were no addresses.
fn code_formulas(runs: &[Run], codes: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut end = 0;
    (0..runs.len())
        .filter_map(|at| {
            let range = code_formula(runs, at, codes).filter(|one| one.start >= end)?;
            end = range.end;
            Some(range)
        })
        .collect()
}

/// The range of the formula in inline code between the run `at` and the next one, with its signs.
fn code_formula(runs: &[Run], at: usize, codes: &[Range<usize>]) -> Option<Range<usize>> {
    let (before, after) = (&runs[at].range, &runs.get(at + 1)?.range);
    let code = codes.get(codes.partition_point(|code| code.start < before.end))?;
    (code.start == before.end && code.end == after.start).then(|| code.start - 1..code.end + 1)
}

/// The run that makes a formula with the run `at`, and their signs. No formula in `in_code` has a part of it.
fn pair(
    source: &Source<'_>,
    runs: &[Run],
    at: usize,
    codes: &[Range<usize>],
    in_code: &[Range<usize>],
) -> Option<(usize, Signs)> {
    let open = &runs[at];
    let len = open.range.len();
    let close = match len {
        1 => at + 1,
        // The next search starts at the run found here at the earliest, so none is gone past twice.
        2 => (at + 1..runs.len()).find(|&next| runs[next].range.len() == len)?,
        // Three or more are no sign.
        _ => return None,
    };
    let end = runs.get(close)?;
    let range = between(open, end, in_code)?;
    if len == 1 {
        let is_formula =
            end.range.len() == len && !overlaps(codes, &range) && !is_money(source, &range);
        return is_formula.then_some((close, Signs::Dollar));
    }
    let is_formula = !is_blank(source, &range) && !is_one(codes, &range);
    is_formula.then_some((close, Signs::Dollars))
}

/// What is between two runs, if they are in the same link and no formula in `in_code` has a part of it or of `close`.
fn between(open: &Run, close: &Run, in_code: &[Range<usize>]) -> Option<Range<usize>> {
    let is_free = !overlaps(in_code, &(open.range.end..close.range.end));
    (open.link == close.link && is_free).then_some(open.range.end..close.range.start)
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
