//! Reads a paragraph, heading or table cell again, with a name in place of each formula.

use std::borrow::Cow;
use std::ops::Range;

use rune_markdown::{Event, LinkDef, LinkType, Parser, ReferenceDefinitions, Tag, TagEnd};

use super::containers::text_start;
use super::{Formula, Leaf, Placed, is_escaped, overlaps, place};
use crate::{Part, Signs, options};

/// Starts the name of each link, and is in the one of each formula. A leaf that has it itself is not read again.
pub(super) const MARK: char = '\u{1}';

/// Stands for a formula in the copy. The signs around it keep what is beside it as it was, such as a `*`.
const FORMULA: &str = "$\u{1}$";

/// The parts of `leaf`, whose source is `source`, with its formulas. `None` when not every formula comes back, or
/// something would show the name of a link.
pub(super) fn read_again<'a>(
    source: &Source<'_>,
    leaf: &Leaf<'a>,
    formulas: &[Formula],
) -> Option<Vec<Placed<'a>>> {
    let links = named_links(source.text, leaf, formulas);
    let copy = Copied::new(source, formulas, &links);
    let names: Vec<String> = (0..links.len()).map(name).collect();
    let mut definitions = ReferenceDefinitions::new();
    for name in &names {
        let definition = LinkDef {
            dest: Cow::Borrowed(name.as_str()),
            title: None,
            span: 0..0,
        };
        definitions.insert(name, definition);
    }

    let mut left = formulas.iter();
    let mut parts = Vec::new();
    let events = Parser::new_inline_with_refs(&copy.text, options(), &definitions);
    for (event, range) in events.into_offset_iter() {
        let Event::Text(text) = event else {
            parts.push((Part::Event(owned(event, &links)?), copy.place(&range)));
            continue;
        };
        // The text can be longer than it is written: a null character is shown as another one.
        let written = copy.text[range.clone()].split(FORMULA);
        let mut at = range.start;
        for (index, (text, written)) in text.split(FORMULA).zip(written).enumerate() {
            if index > 0 {
                let formula = left.next()?;
                parts.push((source.formula(formula), formula.range.clone()));
                at += FORMULA.len();
            }
            if text.contains(MARK) {
                return None;
            }
            let end = at + written.len();
            if !text.is_empty() {
                let text = Event::Text(Cow::Owned(text.to_owned()));
                parts.push((Part::Event(text), copy.place(&(at..end))));
            }
            at = end;
        }
    }
    left.next().is_none().then_some(parts)
}

/// The name that link `number` has in the copy.
fn name(number: usize) -> String {
    format!("{MARK}{number}")
}

/// A link or image that gets its address from a definition.
struct Named<'a> {
    /// What its name takes the place of: nothing, `[]` or the label.
    label: Range<usize>,
    /// A clone, which borrows from the document: many links can have one long address.
    dest: Cow<'a, str>,
}

/// The links and images of `leaf` that get their address from a definition and are not in a formula.
fn named_links<'a>(text: &str, leaf: &Leaf<'a>, formulas: &[Formula]) -> Vec<Named<'a>> {
    let formulas: Vec<Range<usize>> = formulas.iter().map(|one| one.range.clone()).collect();
    let mut links = Vec::new();
    for (event, range) in &leaf.events {
        let Event::Start(
            Tag::Link {
                link_type,
                dest_url,
                ..
            }
            | Tag::Image {
                link_type,
                dest_url,
                ..
            },
        ) = event
        else {
            continue;
        };
        let start = match link_type {
            LinkType::Shortcut => range.end,
            LinkType::Collapsed => range.end - "[]".len(),
            LinkType::Reference => label_start(text, range),
            _ => continue,
        };
        // A link can hold formulas, but a formula that has its start has all of it.
        if !overlaps(&formulas, &(range.start..range.start + 1)) {
            links.push(Named {
                label: start..range.end,
                dest: dest_url.clone(),
            });
        }
    }
    links
}

/// Where the label at the end of the link in `range` starts, such as `[b]` in `[a][b]`.
fn label_start(text: &str, range: &Range<usize>) -> usize {
    text[range.clone()]
        .rmatch_indices('[')
        .map(|(at, _)| range.start + at)
        .find(|&at| !is_escaped(text, at))
        .unwrap_or(range.end)
}

/// The source with a name for each formula and each link.
struct Copied {
    text: String,
    /// What it is made of, in order: where each stretch is here, and what it stands for in the source.
    stretches: Vec<(Range<usize>, Range<usize>)>,
}

impl Copied {
    fn new(source: &Source<'_>, formulas: &[Formula], links: &[Named<'_>]) -> Self {
        let formulas = formulas
            .iter()
            .map(|formula| (formula.range.clone(), Cow::Borrowed(FORMULA)));
        let links = links.iter().enumerate().map(|(number, link)| {
            let label = format!("[{}]", name(number));
            (link.label.clone(), Cow::Owned(label))
        });
        let mut changes: Vec<(Range<usize>, Cow<'_, str>)> = formulas.chain(links).collect();
        changes.sort_by_key(|(range, _)| (range.start, range.end));

        let mut copy = Self {
            text: String::with_capacity(source.range.len()),
            stretches: Vec::new(),
        };
        let mut at = source.range.start;
        for (range, new) in changes {
            source.each(at..range.start, |text, range| copy.push(text, range));
            at = range.end;
            copy.push(&new, range);
        }
        source.each(at..source.range.end, |text, range| copy.push(text, range));
        copy
    }

    fn push(&mut self, text: &str, source: Range<usize>) {
        if !text.is_empty() {
            let start = self.text.len();
            self.text.push_str(text);
            self.stretches.push((start..self.text.len(), source));
        }
    }

    /// Where `range` of the copy is in the source. At a line break it leaves out what is before the next line.
    fn place(&self, range: &Range<usize>) -> Range<usize> {
        let of = |index: usize, at: usize| {
            let (here, source) = self.stretches.get(index).or(self.stretches.last())?;
            // Where a stretch ends is not as far from its start in both, when it is a name or a line break.
            Some(if at >= here.end {
                source.end
            } else {
                source.end.min(source.start + (at - here.start))
            })
        };
        let first = self
            .stretches
            .partition_point(|(here, _)| here.end <= range.start);
        let last = self
            .stretches
            .partition_point(|(here, _)| here.end < range.end);
        let start = of(first, range.start).unwrap_or_default();
        start..of(last, range.end).map_or(start, |end| end.max(start))
    }
}

/// An inline event of the copy that borrows nothing from it. `None` for any other event, and for one with the name of a
/// link in it, which happens when the brackets of the copy go together in another way.
fn owned<'a>(event: Event<'_>, links: &[Named<'a>]) -> Option<Event<'a>> {
    let own = |text: Cow<'_, str>| Cow::Owned(text.into_owned());
    Some(match event {
        Event::Code(text) => Event::Code(nameless(text)?),
        Event::InlineHtml(text) => Event::InlineHtml(nameless(text)?),
        Event::SoftBreak => Event::SoftBreak,
        Event::HardBreak => Event::HardBreak,
        Event::Start(Tag::Emphasis) => Event::Start(Tag::Emphasis),
        Event::Start(Tag::Strong) => Event::Start(Tag::Strong),
        Event::Start(Tag::Strikethrough) => Event::Start(Tag::Strikethrough),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: address(link_type, dest_url, links)?,
            title: nameless(title)?,
            id: own(id),
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: address(link_type, dest_url, links)?,
            title: nameless(title)?,
            id: own(id),
        }),
        Event::End(
            end @ (TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image),
        ) => Event::End(end),
        _ => return None,
    })
}

/// `text` as one that borrows nothing. `None` if the name of a link or formula is in it.
fn nameless<'a>(text: Cow<'_, str>) -> Option<Cow<'a, str>> {
    (!text.contains(MARK)).then(|| Cow::Owned(text.into_owned()))
}

/// The address of a link of the copy. Only the named ones are of the type `Reference` there.
fn address<'a>(
    link_type: LinkType,
    dest: Cow<'_, str>,
    links: &[Named<'a>],
) -> Option<Cow<'a, str>> {
    let named = (link_type == LinkType::Reference)
        .then_some(&dest)
        .and_then(|dest| dest.strip_prefix(MARK)?.parse::<usize>().ok())
        .and_then(|number| links.get(number));
    match named {
        Some(link) => Some(link.dest.clone()),
        None => nameless(dest),
    }
}

/// The source of a leaf without what the containers around it put before its lines.
pub(super) struct Source<'t> {
    pub(super) text: &'t str,
    is_cell: bool,
    range: Range<usize>,
    /// For each line break, where it is and where the next line starts.
    breaks: Vec<(Range<usize>, usize)>,
}

impl<'t> Source<'t> {
    /// The source of `leaf`, which is `range` of `text`.
    pub(super) fn new(text: &'t str, leaf: &Leaf<'_>, range: Range<usize>) -> Self {
        // Where a line starts whose break is an event, by where that event starts. A break within code, HTML, an
        // address or a label is none.
        let mut known = leaf
            .events
            .windows(2)
            .filter(|two| matches!(two[0].0, Event::SoftBreak | Event::HardBreak))
            .map(|two| (two[0].1.start, place(text, &two[1].1)))
            .peekable();
        let mut breaks = Vec::new();
        let mut at = range.start;
        while let Some(found) = text
            .get(at..range.end)
            .and_then(|rest| rest.find(['\n', '\r']))
        {
            let start = at + found;
            let is_crlf = text[start..].starts_with("\r\n");
            let end = start + if is_crlf { 2 } else { 1 };
            let mut line = None;
            while let Some((_, to)) = known.next_if(|&(from, _)| from <= start) {
                line = Some(to);
            }
            // No event says where the line starts when its break is within inline code, HTML, an address or a label. Nor
            // does an `End`: it has the range of all that it ends, so it starts before the break.
            let line = line
                .filter(|&to| to >= end)
                .unwrap_or_else(|| text_start(text, end, &leaf.containers));
            breaks.push((start..end, line));
            at = line;
        }
        Self {
            text,
            is_cell: leaf.is_cell,
            range,
            breaks,
        }
    }

    /// Gives `add` what is in `range` bit by bit, each with where it is: `\n` for a line break, and nothing for what is
    /// before the lines.
    fn each(&self, range: Range<usize>, mut add: impl FnMut(&str, Range<usize>)) {
        let first = self
            .breaks
            .partition_point(|(found, _)| found.start < range.start);
        let mut at = range.start;
        for (found, line) in &self.breaks[first..] {
            if found.start >= range.end {
                break;
            }
            self.each_in_line(at..found.start, &mut add);
            add("\n", found.clone());
            at = *line;
        }
        self.each_in_line(at..range.end, &mut add);
    }

    /// As [`Source::each`], for a `range` without a line break. It is empty when its end is before the text of its line.
    fn each_in_line(&self, range: Range<usize>, add: &mut impl FnMut(&str, Range<usize>)) {
        let line = self.text.get(range.clone()).unwrap_or_default();
        let mut at = range.start;
        let pipes = line.match_indices("\\|").filter(|_| self.is_cell);
        for (pipe, written) in pipes {
            let pipe = range.start + pipe;
            add(&self.text[at..pipe], at..pipe);
            at = pipe + written.len();
            add("|", pipe..at);
        }
        add(
            self.text.get(at..range.end).unwrap_or_default(),
            at..range.end,
        );
    }

    /// What is in `range` as a formula has it.
    pub(super) fn shown(&self, range: Range<usize>) -> String {
        let mut shown = String::new();
        self.each(range, |text, _| shown.push_str(text));
        // As the parser does for all other text.
        if shown.contains('\0') {
            shown = shown.replace('\0', "\u{fffd}");
        }
        shown
    }

    fn formula<'a>(&self, formula: &Formula) -> Part<'a> {
        let source = self.shown(formula.range.clone());
        let sign = match formula.signs {
            Signs::Dollars => "$$",
            Signs::Dollar | Signs::Ticks(_) => "$",
        };
        let tex = source
            .strip_prefix(sign)
            .and_then(|rest| rest.strip_suffix(sign))
            .unwrap_or(&source);
        let tex = match formula.signs {
            Signs::Dollar | Signs::Dollars => tex,
            Signs::Ticks(_) => in_backticks(tex),
        };
        Part::Formula {
            tex: tex.to_owned(),
            signs: formula.signs,
            source,
        }
    }
}

/// What the inline code `code` holds, as the parser reads it: without one space at each end, if both are there. It is
/// not only spaces, or it would be no formula.
fn in_backticks(code: &str) -> &str {
    // The code itself cannot start or end with a backtick, since that one would belong to its signs.
    let code = code.trim_matches('`');
    let stripped = code.strip_prefix(' ');
    stripped
        .and_then(|code| code.strip_suffix(' '))
        .unwrap_or(code)
}
