//! One statement of a chart: a chain of boxes and links, or words that say something about them.

mod marks;

use std::collections::HashSet;

use nagira_core::ByteRange;

use super::label::{Site, shown};
use super::lines::{Span, close, keyword};
use super::{ArrowKind, Direction, Head, Line, Shape};
use marks::marks;

/// A statement and what it says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Statement {
    pub(super) range: ByteRange,
    pub(super) kind: Kind,
    /// The innermost subgraph around it. A subgraph and its `end` are not within it.
    pub(super) subgraph: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    /// `A & B --> C`: each link is between two groups.
    Chain {
        groups: Vec<Vec<Mention>>,
        links: Vec<Link>,
    },
    /// `subgraph name [title]`
    Subgraph {
        name: Option<ByteRange>,
        title: ByteRange,
    },
    /// The `end` of a subgraph.
    End,
    /// `direction LR`: the word and what it stands for.
    Direction(ByteRange, Direction),
    /// `class A,B hot`, `style A …` or `click A,B …`: the names.
    Names(Vec<ByteRange>),
    /// `linkStyle 0,1 …`: the numbers.
    LinkStyle(Vec<(ByteRange, u32)>),
    /// `e1@{ … }`: the name of the arrow.
    LinkSettings(ByteRange),
    /// A title, a `classDef`, or a text for screen readers.
    Other,
    /// It is not understood.
    Unknown,
}

/// A box named in a chain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Mention {
    /// All of it, with its marks and its class.
    pub(super) range: ByteRange,
    pub(super) name: ByteRange,
    pub(super) marks: Option<Marks>,
    /// The name behind `:::`.
    pub(super) class: Option<ByteRange>,
}

/// The marks behind the name of a box.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Marks {
    /// All of it, with what is between them.
    pub(super) range: ByteRange,
    pub(super) shape: Shape,
    /// The text with its quotes, without the spaces around it. In `@{ }` it is the value of `label`.
    pub(super) text: Option<ByteRange>,
    /// In `@{ }`, the value of `shape`.
    pub(super) shape_name: Option<ByteRange>,
    /// Whether `@{ }` has an icon or a picture.
    pub(super) has_picture: bool,
}

/// A link between two groups of boxes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Link {
    /// All of it, with its name and texts.
    pub(super) range: ByteRange,
    /// `e1` in `e1@-->`.
    pub(super) name: Option<ByteRange>,
    /// From its first head to its last, with a text between them.
    pub(super) marks: ByteRange,
    /// The text in `-- text -->`, and the `--` before it.
    pub(super) inner: Option<LinkText>,
    /// The text in `-->|text|`, and all of `|text|`.
    pub(super) bars: Option<LinkText>,
    pub(super) kind: ArrowKind,
    /// How many ranks it is long.
    pub(super) length: u32,
}

/// A text of a link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LinkText {
    pub(super) marks: ByteRange,
    /// With its quotes, without the spaces around it.
    pub(super) text: ByteRange,
}

/// The statement leaves something open for the engine.
pub(super) struct Unclosed;

/// Why a chain does not read.
enum Broken {
    Unknown,
    Unclosed,
}

/// Reads the statement `own`. `link_names` has the names of the links before it.
pub(super) fn read(own: Span<'_>, link_names: &HashSet<&str>) -> Result<Kind, Unclosed> {
    let word = keyword(own.text);
    let rest = own.from(word.len()).trimmed();
    let kind = match word {
        "subgraph" => subgraph(rest),
        "end" if own.text == "end" => Kind::End,
        "direction" => Direction::named(rest.text).map_or(Kind::Unknown, |direction| {
            Kind::Direction(rest.range(), direction)
        }),
        "class" | "style" | "click" => Kind::Names(list(rest).map(Span::range).collect()),
        "linkStyle" => {
            let number = |own: Span<'_>| Some((own.range(), own.text.parse().ok()?));
            Kind::LinkStyle(styled_links(own).filter_map(number).collect())
        }
        "title" | "classDef" | "accTitle" | "accDescr" => Kind::Other,
        _ => return chain_or_settings(own, link_names),
    };
    Ok(kind)
}

fn chain_or_settings(own: Span<'_>, link_names: &HashSet<&str>) -> Result<Kind, Unclosed> {
    if let Some(end) = own.text.find("@{") {
        let name = own.part(0..end).trimmed();
        if link_names.contains(name.text) {
            let inner = &own.text[end + "@{".len()..];
            let closer = close(inner, Some("{"), "}", quote_len);
            // The engine skips what is behind the settings without a word.
            let is_all = closer.is_some_and(|at| at + 1 == inner.len());
            return Ok(if is_all {
                Kind::LinkSettings(name.range())
            } else {
                Kind::Unknown
            });
        }
    }
    match chain(&mut Cursor { own, at: 0 }) {
        Ok(kind) => Ok(kind),
        Err(Broken::Unknown) => Ok(Kind::Unknown),
        Err(Broken::Unclosed) => Err(Unclosed),
    }
}

fn subgraph(rest: Span<'_>) -> Kind {
    let text = rest.text;
    if let Some(open) = text.find('[').filter(|_| text.ends_with(']')) {
        let name = rest.part(0..open).trimmed();
        return Kind::Subgraph {
            name: (!name.text.is_empty()).then(|| name.range()),
            title: rest.part(open + 1..text.len() - 1).range(),
        };
    }
    let is_name = !text.is_empty() && !text.starts_with('"') && !text.contains(char::is_whitespace);
    Kind::Subgraph {
        name: is_name.then(|| rest.range()),
        title: rest.range(),
    }
}

fn first_word(span: Span<'_>) -> Span<'_> {
    let end = span.text.find(char::is_whitespace);
    span.part(0..end.unwrap_or(span.text.len()))
}

/// What is between the commas of the first word.
fn list(span: Span<'_>) -> impl Iterator<Item = Span<'_>> {
    let word = first_word(span);
    let mut start = 0;
    word.text.split(',').filter_map(move |item| {
        let own = word.part(start..start + item.len());
        start += item.len() + 1;
        (!item.is_empty()).then_some(own)
    })
}

/// The links that the `linkStyle` statement `own` names: the numbers, and what is none, such as `default`.
pub(super) fn styled_links(own: Span<'_>) -> impl Iterator<Item = Span<'_>> {
    list(own.from(keyword(own.text).len()).trimmed())
}

/// A place in a statement.
struct Cursor<'a> {
    own: Span<'a>,
    at: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.own.text[self.at..]
    }

    /// What is from byte `start` up to here.
    fn since(&self, start: usize) -> Span<'a> {
        self.own.part(start..self.at)
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_there = self.rest().starts_with(text);
        self.at += if is_there { text.len() } else { 0 };
        is_there
    }

    fn skip_spaces(&mut self) {
        self.at = self.own.text.len() - self.rest().trim_start().len();
    }

    /// The text up to `closer`, without the spaces around it. The cursor goes behind `closer`.
    fn text_until(&mut self, closer: &str) -> Result<Span<'a>, Broken> {
        let end = close(self.rest(), None, closer, quote_len).ok_or(Broken::Unclosed)?;
        let text = self.own.part(self.at..self.at + end).trimmed();
        self.at += end + closer.len();
        Ok(text)
    }
}

fn chain(cursor: &mut Cursor<'_>) -> Result<Kind, Broken> {
    let mut groups = vec![group(cursor)?];
    let mut links = Vec::new();
    loop {
        cursor.skip_spaces();
        if cursor.rest().is_empty() {
            return Ok(Kind::Chain { groups, links });
        }
        links.push(link(cursor)?);
        cursor.skip_spaces();
        groups.push(group(cursor)?);
    }
}

fn group(cursor: &mut Cursor<'_>) -> Result<Vec<Mention>, Broken> {
    let mut mentions = vec![mention(cursor)?];
    loop {
        cursor.skip_spaces();
        if !cursor.eat("&") {
            return Ok(mentions);
        }
        cursor.skip_spaces();
        mentions.push(mention(cursor)?);
    }
}

fn mention(cursor: &mut Cursor<'_>) -> Result<Mention, Broken> {
    let start = cursor.at;
    let name = name(cursor).ok_or(Broken::Unknown)?;
    let marks = marks(cursor)?;
    let class = if cursor.eat(":::") {
        Some(self::name(cursor).ok_or(Broken::Unknown)?.range())
    } else {
        None
    };
    Ok(Mention {
        range: cursor.since(start).range(),
        name: name.range(),
        marks,
        class,
    })
}

/// A name: letters, digits and `_`, with single `-` between them.
fn name<'a>(cursor: &mut Cursor<'a>) -> Option<Span<'a>> {
    let is_letter = |char: char| char.is_alphanumeric() || char == '_';
    let start = cursor.at;
    loop {
        let rest = cursor.rest();
        let dash = usize::from(cursor.at > start && rest.starts_with('-'));
        let Some(letter) = rest[dash..].chars().next().filter(|&char| is_letter(char)) else {
            break;
        };
        cursor.at += dash + letter.len_utf8();
    }
    (cursor.at > start).then(|| cursor.since(start))
}

fn link(cursor: &mut Cursor<'_>) -> Result<Link, Broken> {
    let start = cursor.at;
    let name = link_name(cursor);
    let marks_start = cursor.at;
    let start_head = start_head(cursor);
    let mut run = link_run(cursor);
    if run.text.len() < 2 {
        return Err(Broken::Unknown);
    }
    let mut end_head = end_head(cursor);
    let mut inner = None;
    if end_head == Head::None && matches!(run.text, "--" | "==" | "-.") {
        let closer = if run.text == "-." { ".-" } else { run.text };
        let text = cursor.text_until(closer)?;
        if shown(text.text, Site::Marks).is_empty() {
            return Err(Broken::Unknown);
        }
        inner = Some(LinkText {
            marks: run.range(),
            text: text.range(),
        });
        // The closer is a part of the arrow behind the text.
        cursor.at -= closer.len();
        run = link_run(cursor);
        end_head = self::end_head(cursor);
    }
    let marks = cursor.since(marks_start).range();
    let bars = bars(cursor)?;
    let line = line_of(run.text);
    Ok(Link {
        range: cursor.since(start).range(),
        name,
        marks,
        inner,
        bars,
        kind: ArrowKind {
            line,
            start: start_head,
            end: end_head,
        },
        length: length_of(run.text, line, end_head),
    })
}

/// `e1` in `e1@-->`.
fn link_name(cursor: &mut Cursor<'_>) -> Option<ByteRange> {
    let start = cursor.at;
    let own = name(cursor).filter(|_| {
        cursor.eat("@")
            && cursor
                .rest()
                .starts_with(['-', '=', '.', '~', '<', 'o', 'x'])
    });
    if own.is_none() {
        cursor.at = start;
    }
    own.map(Span::range)
}

fn start_head(cursor: &mut Cursor<'_>) -> Head {
    if cursor.eat("<") {
        return Head::Arrow;
    }
    let head = match cursor.rest().as_bytes() {
        [b'o', b'-' | b'=', ..] => Head::Round,
        [b'x', b'-' | b'=', ..] => Head::Cross,
        _ => return Head::None,
    };
    cursor.at += 1;
    head
}

fn end_head(cursor: &mut Cursor<'_>) -> Head {
    if cursor.eat(">") {
        return Head::Arrow;
    }
    let mut chars = cursor.rest().chars();
    let head = match chars.next() {
        Some('o') => Head::Round,
        Some('x') => Head::Cross,
        _ => return Head::None,
    };
    // Else it is the first letter of the text or the next box.
    let ends_there = (chars.next()).is_none_or(|char| char.is_whitespace() || char == '|');
    if !ends_there {
        return Head::None;
    }
    cursor.at += 1;
    head
}

fn link_run<'a>(cursor: &mut Cursor<'a>) -> Span<'a> {
    let start = cursor.at;
    let rest = cursor.rest().trim_start_matches(['-', '=', '.', '~']);
    cursor.at = cursor.own.text.len() - rest.len();
    cursor.since(start)
}

/// `|text|` behind the arrow.
fn bars(cursor: &mut Cursor<'_>) -> Result<Option<LinkText>, Broken> {
    let behind_arrow = cursor.at;
    cursor.skip_spaces();
    let start = cursor.at;
    if !cursor.eat("|") {
        cursor.at = behind_arrow;
        return Ok(None);
    }
    let text = cursor.text_until("|")?.range();
    Ok(Some(LinkText {
        marks: cursor.since(start).range(),
        text,
    }))
}

fn line_of(run: &str) -> Line {
    if run.contains('~') {
        Line::Unseen
    } else if run.contains('=') {
        Line::Thick
    } else if run.contains('.') {
        Line::Dotted
    } else {
        Line::Solid
    }
}

/// How many ranks the engine makes the link long.
fn length_of(run: &str, line: Line, end: Head) -> u32 {
    const LONGEST: usize = 8;
    run_length(run, line, end).clamp(1, LONGEST) as u32
}

/// How many ranks long the link with these signs between its heads is written.
pub(super) fn run_length(run: &str, line: Line, end: Head) -> usize {
    let dots = run.matches('.').count();
    match (line, end) {
        (Line::Dotted, _) => dots,
        (_, Head::None) => (run.len() - dots).saturating_sub(2),
        _ => (run.len() - dots).saturating_sub(1),
    }
}

/// How long the quoted text is for the engine, where a `\` takes the next sign along.
fn quote_len(text: &str) -> Option<usize> {
    let mut is_escaped = false;
    let end = text[1..].find(|char| {
        let is_end = char == '"' && !is_escaped;
        is_escaped = char == '\\' && !is_escaped;
        is_end
    });
    Some(1 + end? + 1)
}
