//! Reads a paragraph, heading or table cell again, with a name in place of each formula and web address.

use std::borrow::Cow;
use std::iter;
use std::ops::Range;

use rune_markdown::{Event, LinkDef, LinkType, Parser, ReferenceDefinitions, Tag, TagEnd};

use super::containers::text_start;
use super::{Formula, Leaf, Placed, is_escaped, overlaps, place};
use crate::web::{WebAddress, may_have_address, web_addresses};
use crate::{Part, Signs, options};

/// Starts the name of each link, and is in the one of each formula and address. A leaf that has it itself is not read
/// again.
pub(super) const MARK: char = '\u{1}';

/// Stands for a formula in the copy. The signs around it keep what is beside it as it was, such as a `*`.
pub(crate) const FORMULA: &str = "$\u{1}$";

/// Stands for the web address `written` in the copy, and how the parser gives that back. All is as it is written, or it
/// could end a link, tag or code that it does not end in the source, or change what a `*` beside it means. Only what is
/// no Markdown in an address has another sign.
fn address_name(written: &str) -> (String, String) {
    let mut name = String::with_capacity(written.len() + MARK.len_utf8());
    let mut read = String::with_capacity(name.capacity());
    let mut chars = written.chars().peekable();
    while let Some(c) = chars.next() {
        let is_last = chars.peek().is_none();
        let c = match c {
            '*' | '_' | '~' | '&' if is_last => '/',
            '*' | '_' | '~' | '&' => 'w',
            _ => c,
        };
        name.push(c);
        // What the parser does to a text.
        read.push(match c {
            '\\' => chars.next_if(char::is_ascii_punctuation).map_or(c, |sign| {
                name.push(sign);
                sign
            }),
            '\0' => '\u{fffd}',
            _ => c,
        });
    }
    // An address starts with a letter.
    name.insert(1, MARK);
    read.insert(1, MARK);
    (name, read)
}

/// The parts of `leaf`, whose source is `source`, with its `formulas` and web addresses. `None` when it has none.
///
/// The formulas are read first, and the addresses are looked for in what comes out: with a `]` in a formula, what looked
/// like text can be a link. `addresses` are those to take if the formulas do not all come back.
pub(super) fn read_again<'a>(
    source: &Source<'_>,
    leaf: &Leaf<'a>,
    formulas: &[Formula],
    addresses: &[WebAddress],
) -> Option<Vec<Placed<'a>>> {
    // The first event can start after the `\` before it, which the source has.
    let (_, first) = leaf.events.first()?;
    let whole = first.start..source.range.end;
    let somewhere = |parts: Vec<Part<'a>>| {
        let parts = parts.into_iter().map(|part| (part, whole.clone()));
        parts.collect()
    };
    let Some((copy, parts)) = with_formulas(source, leaf, formulas) else {
        return with_addresses(source, leaf, addresses, &[]).map(somewhere);
    };
    if !may_have_address(&copy.text) {
        return Some(parts);
    }
    let shown: Vec<Part<'_>> = formulas.iter().map(|one| source.formula(one)).collect();
    let own = Source::new(&copy.text, &copy.leaf, 0..copy.text.len());
    let addresses = web_addresses(&own, &copy.leaf);
    let again = with_addresses(&own, &copy.leaf, &addresses, &shown);
    again.map(somewhere).or(Some(parts))
}

/// Where a part of a copy is, and what it stands for in the source.
type Stretch = (Range<usize>, Range<usize>);

/// A leaf that was read again, and its source, which has names in place of what was found and of the links.
pub(super) struct Copy<'a> {
    text: String,
    /// What the text is made of, in order.
    stretches: Vec<Stretch>,
    leaf: Leaf<'a>,
}

/// `leaf` with its `formulas`, and its parts. `None` if it has none or not all come back.
pub(super) fn with_formulas<'a>(
    source: &Source<'_>,
    leaf: &Leaf<'a>,
    formulas: &[Formula],
) -> Option<(Copy<'a>, Vec<Placed<'a>>)> {
    if formulas.is_empty() {
        return None;
    }
    let names = formulas
        .iter()
        .map(|one| (one.range.clone(), FORMULA.into()));
    let copy = read(source, leaf, names.collect())?;
    let mut left = formulas.iter();
    let mut parts = Vec::new();
    for (event, range) in &copy.leaf.events {
        let Event::Text(text) = event else {
            parts.push((Part::Event(event.clone()), copy.place(range)));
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
    left.next().is_none().then_some((copy, parts))
}

/// The parts of `leaf` with `addresses` as links. `formulas` are those whose names it has. `None` if it has no address
/// or not all comes back.
fn with_addresses<'a>(
    source: &Source<'_>,
    leaf: &Leaf<'a>,
    addresses: &[WebAddress],
    formulas: &[Part<'a>],
) -> Option<Vec<Part<'a>>> {
    if addresses.is_empty() {
        return None;
    }
    let (mut names, mut links) = (Vec::new(), Vec::new());
    for address in addresses {
        let mut written = String::new();
        source.each(address.range.clone(), |text, _| written.push_str(text));
        let (name, read) = address_name(&written);
        names.push((address.range.clone(), name.into()));
        links.push((read, address));
    }
    parts(&read(source, leaf, names)?.leaf, formulas, &links)
}

/// Reads `leaf`, whose source is `source`, with `names` in place of what is in their ranges. `None` if something would
/// show the name of a link.
fn read<'a>(
    source: &Source<'_>,
    leaf: &Leaf<'a>,
    names: Vec<(Range<usize>, Cow<'_, str>)>,
) -> Option<Copy<'a>> {
    let links = named_links(source.text, leaf, &names);
    let (text, stretches) = copy(source, names, &links);
    let link_names: Vec<String> = (0..links.len()).map(name).collect();
    let mut definitions = ReferenceDefinitions::new();
    for name in &link_names {
        let definition = LinkDef {
            dest: Cow::Borrowed(name.as_str()),
            title: None,
            span: 0..0,
        };
        definitions.insert(name, definition);
    }
    let events = Parser::new_inline_with_refs(&text, options(), &definitions)
        .into_offset_iter()
        .map(|(event, range)| Some((owned(event, &links)?, range)))
        .collect::<Option<_>>()?;
    let leaf = Leaf {
        events,
        containers: Vec::new(),
        is_cell: false,
    };
    Some(Copy {
        text,
        stretches,
        leaf,
    })
}

/// The parts of `leaf`, which was read again, with `formulas` and `addresses` in place of their names. An address is
/// with its name as the parser gives that back. `None` if a name is left or has nothing to take its place.
fn parts<'a>(
    leaf: &Leaf<'a>,
    formulas: &[Part<'a>],
    addresses: &[(String, &WebAddress)],
) -> Option<Vec<Part<'a>>> {
    let (mut formulas, mut addresses) = (formulas.iter(), addresses.iter());
    let mut parts = Vec::new();
    // The name of an address can come in several events.
    let mut text = String::new();
    let events = leaf.events.iter().map(|(event, _)| Some(event));
    for event in events.chain([None]) {
        if let Some(Event::Text(piece)) = event {
            text.push_str(piece);
            continue;
        }
        let mut rest = &*text;
        while let Some(mark) = rest.find(MARK) {
            // One character of a name is before its mark.
            let (before, named) = rest.split_at_checked(mark.checked_sub(1)?)?;
            push_text(before, &mut parts);
            if let Some(after) = named.strip_prefix(FORMULA) {
                parts.push(formulas.next()?.clone());
                rest = after;
            } else {
                let (name, address) = addresses.next()?;
                push_link(address, &mut parts);
                rest = named.strip_prefix(&**name)?;
            }
        }
        push_text(rest, &mut parts);
        text.clear();
        parts.extend(event.map(|event| Part::Event(event.clone())));
    }
    let is_all = formulas.next().is_none() && addresses.next().is_none();
    is_all.then_some(parts)
}

fn push_text(text: &str, parts: &mut Vec<Part<'_>>) {
    if !text.is_empty() {
        parts.push(Part::Event(Event::Text(Cow::Owned(text.to_owned()))));
    }
}

/// Adds `address` as a link to `parts`.
fn push_link(address: &WebAddress, parts: &mut Vec<Part<'_>>) {
    let link = Tag::Link {
        link_type: LinkType::Autolink,
        dest_url: address.dest.clone().into(),
        title: Cow::Borrowed(""),
        id: Cow::Borrowed(""),
    };
    let text = Event::Text(address.shown.clone().into());
    let events = [Event::Start(link), text, Event::End(TagEnd::Link)];
    parts.extend(events.map(Part::Event));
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
fn named_links<'a>(
    text: &str,
    leaf: &Leaf<'a>,
    names: &[(Range<usize>, Cow<'_, str>)],
) -> Vec<Named<'a>> {
    let found: Vec<Range<usize>> = names.iter().map(|(range, _)| range.clone()).collect();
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
        if !overlaps(&found, &(range.start..range.start + 1)) {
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

/// The source with `names` in place of what is in their ranges, and a name for each link. Also what it is made of, as
/// [`Copy`] has it.
fn copy(
    source: &Source<'_>,
    names: Vec<(Range<usize>, Cow<'_, str>)>,
    links: &[Named<'_>],
) -> (String, Vec<Stretch>) {
    let mut changes = names;
    changes.extend(links.iter().enumerate().map(|(number, link)| {
        let label = format!("[{}]", name(number));
        (link.label.clone(), Cow::Owned(label))
    }));
    changes.sort_by_key(|(range, _)| (range.start, range.end));

    let mut copy = String::with_capacity(source.range.len());
    let mut stretches = Vec::new();
    let mut push = |text: &str, source: Range<usize>| {
        if !text.is_empty() {
            let start = copy.len();
            copy.push_str(text);
            stretches.push((start..copy.len(), source));
        }
    };
    let mut at = source.range.start;
    for (range, new) in changes {
        source.each(at..range.start, &mut push);
        at = range.end;
        push(&new, range);
    }
    source.each(at..source.range.end, &mut push);
    (copy, stretches)
}

impl Copy<'_> {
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
        Event::Text(text) => Event::Text(own(text)),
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

/// `text` as one that borrows nothing. `None` if a name is in it.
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
pub(crate) struct Source<'t> {
    pub(crate) text: &'t str,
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

    /// Where the text of each line is. It is empty when its end is before its start.
    pub(crate) fn lines(&self) -> impl Iterator<Item = Range<usize>> {
        let starts = self.breaks.iter().map(|&(_, line)| line);
        let ends = self.breaks.iter().map(|(found, _)| found.start);
        iter::once(self.range.start)
            .chain(starts)
            .zip(ends.chain([self.range.end]))
            .map(|(start, end)| start..end)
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

    /// What is in `range` as a formula or an address has it.
    pub(crate) fn shown(&self, range: Range<usize>) -> String {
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
