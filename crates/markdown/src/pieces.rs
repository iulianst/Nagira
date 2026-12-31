//! Cuts a document into pieces, each small enough for a field of its own. A piece holds one leaf
//! block, or a part of a long one, and knows the quotes and list items around it, so that it can be
//! formatted without the rest of the document.

mod again;
mod splitter;

use std::ops::Range;
use std::sync::Arc;

use nagira_core::ByteRange;
use rune_markdown::{CodeBlockKind, Event, LinkDef, Parser, ReferenceDefinitions, Tag};

use crate::fenced_text::after_fence;
use crate::indent::{CODE_INDENT, TAB, Walk};
use crate::{front_matter, options};
use splitter::Splitter;

/// The most lines of code, HTML or source in one piece.
pub const PIECE_LINES: usize = 64;

/// The most bytes of code, HTML or source in one piece, unless one line is longer. A paragraph with
/// more is shown as source, and a formula with more as code.
pub const PIECE_BYTES: usize = 16 * 1024;

/// A document cut into pieces.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Split {
    /// The pieces in document order. Their ranges cover the text, unless it has only blank lines:
    /// then there are none.
    pub pieces: Vec<Piece>,
    /// The document's link definitions.
    pub definitions: Definitions,
    /// Where splitting can start again after an edit, in order.
    restarts: Vec<u32>,
    front: Front,
}

/// What an edit changed in a [`Split`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resplit {
    /// The pieces before the edit that are gone. The ones around them only moved.
    pub removed: Range<usize>,
    /// How many pieces came in their place.
    pub added: usize,
    /// Whether the link definitions are others than before, so that any link can be.
    pub definitions_changed: bool,
}

/// The front matter of a text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Front {
    /// The text does not start like front matter.
    None,
    /// It starts like front matter, but is not or not yet.
    Open,
    /// It has front matter up to this byte.
    Closed(u32),
}

impl Front {
    fn of(text: &str) -> Self {
        match front_matter(text) {
            Some((_, end)) => Self::Closed(end as u32),
            None if text.starts_with("---") || text.starts_with("+++") => Self::Open,
            None => Self::None,
        }
    }
}

/// How long an address can be to be written out by [`Definitions::to_markdown`], in bytes.
const LONGEST_ADDRESS: usize = 4096;

/// The link definitions of a document. They do not borrow its text, so they outlive an edit of it. A copy shares
/// them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Definitions(pub(crate) Arc<ReferenceDefinitions<'static>>);

/// A part of the document that is edited in one field.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Piece {
    /// Whole lines, with the blank lines after them.
    pub range: ByteRange,
    /// What the field holds, without the line break that ends it. It starts after the markers and
    /// indents of `levels` on its first line. For a paragraph or heading it is the text, with the
    /// spaces after it; for fenced code, the lines between the fences.
    pub content: ByteRange,
    /// What the piece is.
    pub kind: PieceKind,
    /// The quotes and list items around it, outermost first.
    pub levels: Vec<Level>,
    /// Where it is in the block it was cut from.
    pub place: Place,
}

impl Piece {
    /// The piece that `text`, the text of a cell, is by itself.
    pub(crate) fn of_cell(text: &str) -> Self {
        let whole = ByteRange::new(0, text.len() as u32);
        Self {
            range: whole,
            content: whole,
            kind: PieceKind::Cell,
            levels: Vec::new(),
            place: Place::Only,
        }
    }

    /// How many bytes of the line of `content` that starts at `at` belong to the quotes and items
    /// around the piece, or are the indent that code loses. A tab that is only partly indent does
    /// not count.
    #[must_use]
    pub fn line_prefix(&self, text: &str, at: usize) -> usize {
        let line = line_start(text, at);
        // On the line of a marker, the content starts after it.
        let after_marker = line < at;
        let mut walk = Walk::new(&text[line..line_end(text, at)]);
        walk.levels(self.levels.iter().copied(), after_marker);
        if after_marker && line + walk.bytes() != at {
            return 0;
        }
        walk.indent(self.code_indent());
        line + walk.bytes() - at
    }

    /// What follows the opening fence of code on its line, such as `rust`. `None` for a piece without
    /// that line, and for front matter. Of a `text` that is cut after the fence, it is what is left of it.
    #[must_use]
    pub fn language(&self, text: &str) -> Option<ByteRange> {
        let is_first = matches!(self.place, Place::Only | Place::First);
        if !is_first || !matches!(self.kind, PieceKind::Code(Some(_))) {
            return None;
        }
        let end = text.len().min(self.content.start as usize);
        after_fence(text, self.range.start as usize, end)
    }

    /// Whether the piece is a whole `math` block with a closing fence, which has a formula and no text to edit.
    #[must_use]
    pub fn is_math(&self, text: &str) -> bool {
        self.content.len() as usize <= PIECE_BYTES && self.is_closed_code(text, is_math)
    }

    /// Whether the piece is a whole diagram with a closing fence, however long it is.
    #[must_use]
    pub fn is_diagram(&self, text: &str) -> bool {
        self.is_closed_code(text, is_diagram)
    }

    /// Whether Edit mode shows the block as a picture in place of its code.
    #[must_use]
    pub fn is_drawn(&self, text: &str) -> bool {
        self.is_math(text) || self.is_diagram(text)
    }

    /// Whether the piece is a whole block of code with a closing fence, and in a language that `is_language` names.
    fn is_closed_code(&self, text: &str, is_language: fn(&str) -> bool) -> bool {
        matches!(self.kind, PieceKind::Code(Some(fence)) if fence.closed)
            && self.place == Place::Only
            && self.language(text).is_some_and(|info| {
                is_source_of(&text[info.start as usize..info.end as usize], is_language)
            })
    }

    /// The content of the piece without what the quotes and items around it add to its lines.
    #[must_use]
    pub fn unprefixed(&self, text: &str) -> String {
        crate::inline::unprefixed(text, self)
    }

    /// What a new line of the piece starts with: the quote markers around it as they are written, the
    /// indent of its items, and the indent of its code.
    #[must_use]
    pub fn prefix(&self, text: &str) -> String {
        self.level_prefix(text, self.levels.len()) + &" ".repeat(self.code_indent())
    }

    /// The columns that the lines of code lose.
    pub(crate) fn code_indent(&self) -> usize {
        match self.kind {
            PieceKind::Code(None) => CODE_INDENT,
            PieceKind::Code(Some(fence)) => fence.indent.into(),
            _ => 0,
        }
    }

    /// What a new line starts with in the first `count` levels of the piece.
    pub(crate) fn level_prefix(&self, text: &str, count: usize) -> String {
        let content = self.content.start as usize;
        let mut line = line_start(text, content);
        let mut prefix = String::new();
        // The first line of open code can be a line without the markers of its quote.
        while !self.has_levels(text, line) && line > self.range.start as usize {
            line = line_start(text, trim_break(text, line));
        }
        let source = &text[line..line_end(text, line)];
        let mut walk = Walk::new(source);
        for (at, level) in self.levels[..count].iter().enumerate() {
            let before = walk;
            let is_there = walk.levels([*level], self.has_marker());
            match level {
                Level::Item(item) => prefix.push_str(&" ".repeat(item.width)),
                Level::Quote if !is_there => prefix.push_str("> "),
                Level::Quote => {
                    let mut taken = before.taken_to(walk, source);
                    let mut place = Walk::new(&prefix);
                    place.go_to(prefix.len());
                    // A tab before the `>` is as wide as its place says, and an outer `>` can be wider here.
                    if place.column() % TAB != before.column() % TAB {
                        let width = walk.column() - before.column();
                        taken = format!("{:>width$}", taken.trim_start());
                    }
                    let marker = taken.trim_end_matches(['\r', '\n']);
                    let alone = source[walk.bytes()..].trim().is_empty();
                    prefix.push_str(marker.strip_suffix('\t').unwrap_or(marker));
                    // A space after a bare `>` belongs to it, so an indent needs one more.
                    let has_indent =
                        matches!(self.levels[..count].get(at + 1), Some(Level::Item(_)));
                    let is_bare = !marker.ends_with([' ', '\t']);
                    if marker.ends_with('\t') || (is_bare && (alone || has_indent)) {
                        prefix.push(' ');
                    }
                }
            }
        }
        prefix
    }

    /// Whether the line at `line` has the markers and indents of all levels.
    fn has_levels(&self, text: &str, line: usize) -> bool {
        let mut walk = Walk::new(&text[line..line_end(text, line)]);
        walk.levels(self.levels.iter().copied(), self.has_marker())
    }

    /// How deep in quotes the piece is.
    #[must_use]
    pub fn quotes(&self) -> usize {
        let is_quote = |level: &&Level| matches!(level, Level::Quote);
        self.levels.iter().filter(is_quote).count()
    }

    /// Whether an item starts in the piece, so that its first line has a marker. A first line without
    /// one can also lack the indent of its items, as any later line of a paragraph.
    pub(crate) fn has_marker(&self) -> bool {
        starts_item(&self.levels)
    }
}

/// Whether one of `levels` is an item that starts.
pub(crate) fn starts_item(levels: &[Level]) -> bool {
    let is_start = |level: &Level| matches!(level, Level::Item(item) if item.starts);
    levels.iter().any(is_start)
}

/// What a piece is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PieceKind {
    /// A paragraph.
    Paragraph,
    /// A heading, with its level from 1 to 6.
    Heading(u8),
    /// Code, fenced or indented. Front matter counts as fenced.
    Code(Option<Fence>),
    /// A block of raw HTML.
    Html,
    /// A table.
    Table,
    /// A thematic break.
    Rule,
    /// Text without a formatted form: link definitions, or a paragraph that is too long.
    Source,
    /// A list item or quote without anything in it.
    Empty,
    /// The text of one cell of a table, read by itself. A document has none: its tables are whole pieces.
    Cell,
}

impl PieceKind {
    /// Whether it is running text, which can have formats.
    pub(crate) const fn has_words(self) -> bool {
        matches!(self, Self::Paragraph | Self::Heading(_) | Self::Cell)
    }
}

/// How a code block is fenced.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fence {
    /// The columns before the opening fence. The lines of the code lose as many.
    pub indent: u8,
    /// Whether there is a closing fence.
    pub closed: bool,
}

/// A container around a piece.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    /// A block quote.
    Quote,
    /// A list item.
    Item(Item),
}

/// A list item around a piece.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Item {
    /// The number shown, in a numbered list.
    pub number: Option<u64>,
    /// Whether the item is a task, and if so whether it is checked.
    pub task: Option<bool>,
    /// The columns from where the text around the item starts to where the item's own text starts.
    pub width: usize,
    /// Whether the item starts in this piece, so the piece shows its marker.
    pub starts: bool,
}

/// Where a piece is in its block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    /// It is the whole block.
    Only,
    /// It is the first piece of a block that was cut.
    First,
    /// It has pieces of its block on both sides.
    Middle,
    /// It is the last piece of a block that was cut.
    Last,
}

impl Split {
    /// A text that is one piece by itself.
    pub(crate) fn alone(piece: Piece, definitions: Definitions) -> Self {
        Self {
            pieces: vec![piece],
            definitions,
            restarts: Vec::new(),
            front: Front::None,
        }
    }
}

/// Cuts `text` into pieces.
#[must_use]
pub fn split(text: &str) -> Split {
    split_from(text, Front::of(text))
}

/// Cuts `text`, which starts with `front`.
fn split_from(text: &str, front: Front) -> Split {
    let mut splitter = Splitter::new(text);
    let mut body = 0;
    if let Front::Closed(end) = front {
        body = end as usize;
        splitter.front_matter(body);
    }
    let parser = Parser::new_ext(&text[body..], options());
    let definitions = Definitions::of(parser.reference_definitions());
    for (event, range) in parser.into_offset_iter() {
        splitter.event(&event, range.start + body, range.end + body);
    }
    let (pieces, restarts) = splitter.finish();
    Split {
        pieces,
        definitions,
        restarts,
        front,
    }
}

impl Definitions {
    /// The definitions as Markdown, with where they lead. One with an address too long for a file or a page, such as
    /// an image in the address itself, leads nowhere: this is parsed again for each part of the page.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        for (label, link) in self.0.iter() {
            out.push_str("\n[");
            out.push_str(label);
            out.push_str("]: <");
            let dest: &str = &link.dest;
            for c in dest.chars().filter(|_| dest.len() <= LONGEST_ADDRESS) {
                match c {
                    '\n' => out.push_str("&#10;"),
                    '\r' => out.push_str("&#13;"),
                    '<' | '>' | '&' | '\\' => out.extend(['\\', c]),
                    _ => out.push(c),
                }
            }
            out.push('>');
        }
        out
    }

    /// These, and for each pair of `labels` the second one with the address of the first. One that has none is left out.
    pub(crate) fn with_labels(&self, labels: &[(String, String)]) -> Self {
        let mut out = self.clone();
        for (old, new) in labels {
            if let Some(link) = self.0.get(old) {
                Arc::make_mut(&mut out.0).insert(new, link.clone());
            }
        }
        out
    }

    fn of(found: &ReferenceDefinitions<'_>) -> Self {
        let mut owned = ReferenceDefinitions::new();
        for (label, link) in found.iter() {
            owned.insert(
                label,
                LinkDef {
                    dest: link.dest.clone().into_owned().into(),
                    title: link.title.clone().map(|title| title.into_owned().into()),
                    // Where it is would be wrong after an edit above it.
                    span: 0..0,
                },
            );
        }
        Self(Arc::new(owned))
    }
}

impl Split {
    /// Whether the document starts like front matter without an end, so that a line far below can end it.
    pub(crate) fn has_open_front(&self) -> bool {
        self.front == Front::Open
    }

    /// Whether the piece is of raw HTML that nothing ends but the end of what is around it.
    #[must_use]
    pub fn is_open_html(&self, text: &str, piece: usize) -> bool {
        if self.pieces[piece].kind != PieceKind::Html {
            return false;
        }
        // Long HTML is cut in several pieces, and only the first has the tag that starts it.
        let is_first = |at: &usize| matches!(self.pieces[*at].place, Place::Only | Place::First);
        let first = (0..=piece).rev().find(is_first).unwrap_or(piece);
        let is_last = |at: &usize| matches!(self.pieces[*at].place, Place::Only | Place::Last);
        let last = (piece..self.pieces.len()).find(is_last).unwrap_or(piece);
        let start = self.pieces[first].content.start as usize;
        is_open_html(&text[start..self.pieces[last].content.end as usize])
    }
}

/// Whether raw HTML has no end: a comment without `-->` or a `<pre>` without its closing tag goes on over
/// blank lines.
fn is_open_html(html: &str) -> bool {
    let html = html.trim_start().to_ascii_lowercase();
    let is_tag = |name: &&str| {
        let rest = html
            .strip_prefix('<')
            .and_then(|tag| tag.strip_prefix(*name));
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n', '>']))
    };
    let tags = ["pre", "script", "style", "textarea"];
    let is_declaration = html
        .strip_prefix("<!")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    let ends: &[&str] = if html.starts_with("<!--") {
        &["-->"]
    } else if html.starts_with("<?") {
        &["?>"]
    } else if html.starts_with("<![cdata[") {
        &["]]>"]
    } else if is_declaration {
        &[">"]
    } else if tags.iter().any(is_tag) {
        &["</pre>", "</script>", "</style>", "</textarea>"]
    } else {
        return false;
    };
    !ends.iter().any(|end| html.contains(end))
}

/// Whether code with this info string is a formula, as the parser reads it. Read mode and Edit mode ask the same.
#[must_use]
pub fn is_math(info: &str) -> bool {
    info.split_whitespace().next() == Some("math")
}

/// Whether code with this info string is a diagram: its first word is `mermaid`, in any case.
#[must_use]
pub fn is_diagram(info: &str) -> bool {
    let language = info.split_whitespace().next();
    language.is_some_and(|language| language.eq_ignore_ascii_case("mermaid"))
}

/// What `is_language` says of an info string as the document has it, which can have character references.
fn is_source_of(info: &str, is_language: fn(&str) -> bool) -> bool {
    if !info.contains('&') {
        return is_language(info);
    }
    let fence = format!("~~~ {info}\n");
    let start = Parser::new(&fence).next();
    matches!(start, Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))) if is_language(&info))
}

/// The run of fence characters `line` starts with.
fn fence_marks(line: &str) -> &str {
    let rest = match line.chars().next() {
        Some(mark @ ('`' | '~')) => line.trim_start_matches(mark),
        _ => line,
    };
    &line[..line.len() - rest.len()]
}

/// The fence characters of `line`, which has the quotes and items around a block up to `walk`. `None` if something else is
/// on it.
pub(crate) fn closing_marks<'a>(line: &'a str, mut walk: Walk<'_>) -> Option<&'a str> {
    walk.indent(CODE_INDENT - 1);
    let rest = &line[walk.bytes()..];
    let marks = fence_marks(rest);
    let after = rest[marks.len()..].trim_matches([' ', '\t', '\r', '\n']);
    after.is_empty().then_some(marks)
}

/// Where the line that byte `at` is in starts.
pub(crate) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind(['\r', '\n']).map_or(0, |found| found + 1)
}

/// `end` without the line break before it.
pub(crate) fn trim_break(text: &str, end: usize) -> usize {
    let line = &text[..end];
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix(['\r', '\n']))
        .unwrap_or(line)
        .len()
}

/// Where the line that byte `at` is in ends, with its line break.
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    match text[at..].find(['\r', '\n']) {
        Some(found) if text[at + found..].starts_with("\r\n") => at + found + 2,
        Some(found) => at + found + 1,
        None => text.len(),
    }
}

#[cfg(test)]
mod tests;
