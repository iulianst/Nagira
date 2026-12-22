//! Cuts a document into pieces, each small enough for a field of its own. A piece holds one leaf
//! block, or a part of a long one, and knows the quotes and list items around it, so that it can be
//! formatted without the rest of the document.

use std::ops::Range;

use nagira_core::ByteRange;
use rune_markdown::{CodeBlockKind, Event, LinkDef, Parser, ReferenceDefinitions, Tag, TagEnd};

use crate::indent::{CODE_INDENT, Walk};
use crate::{front_matter, options};

/// The most lines of code, HTML or source in one piece.
pub const PIECE_LINES: usize = 64;

/// The most bytes of code, HTML or source in one piece, unless one line is longer. A paragraph with
/// more is shown as source.
pub const PIECE_BYTES: usize = 16 * 1024;

/// A document cut into pieces.
#[derive(Clone, Debug)]
pub struct Split {
    /// The pieces in document order. Their ranges cover the text, unless it has only blank lines:
    /// then there are none.
    pub pieces: Vec<Piece>,
    /// The document's link definitions.
    pub definitions: Definitions,
}

/// The link definitions of a document. They do not borrow its text, so they outlive an edit of it.
#[derive(Clone, Debug, Default)]
pub struct Definitions(pub(crate) ReferenceDefinitions<'static>);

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
        walk.indent(match self.kind {
            PieceKind::Code(None) => CODE_INDENT,
            PieceKind::Code(Some(fence)) => fence.indent.into(),
            _ => 0,
        });
        line + walk.bytes() - at
    }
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

/// Cuts `text` into pieces.
#[must_use]
pub fn split(text: &str) -> Split {
    let mut splitter = Splitter::new(text);
    let mut body = 0;
    if let Some((_, end)) = front_matter(text) {
        body = end;
        splitter.front_matter(end);
    }
    let parser = Parser::new_ext(&text[body..], options());
    let definitions = Definitions::of(parser.reference_definitions());
    for (event, range) in parser.into_offset_iter() {
        splitter.event(&event, range.start + body, range.end + body);
    }
    Split {
        pieces: splitter.finish(),
        definitions,
    }
}

impl Definitions {
    fn of(found: &ReferenceDefinitions<'_>) -> Self {
        let mut owned = ReferenceDefinitions::new();
        for (label, link) in found.iter() {
            owned.insert(
                label,
                LinkDef {
                    dest: link.dest.clone().into_owned().into(),
                    title: link.title.clone().map(|title| title.into_owned().into()),
                    span: link.span.clone(),
                },
            );
        }
        Self(owned)
    }
}

/// A quote or item that is open while the events are read.
struct Open {
    level: Level,
    /// How many pieces there were when it opened.
    pieces_before: usize,
}

/// A leaf block that is open while the events are read.
struct Leaf {
    kind: PieceKind,
    start: usize,
    /// What its inline events cover.
    inlines: Option<(usize, usize)>,
    /// Whether it is the text of a tight item, which has no events of its own.
    implicit: bool,
}

struct Splitter<'a> {
    text: &'a str,
    pieces: Vec<Piece>,
    open: Vec<Open>,
    /// The next number of each open list, if it is numbered.
    numbers: Vec<Option<u64>>,
    leaf: Option<Leaf>,
    /// The end of the last line that is in a piece or was found blank.
    done: usize,
    /// The first line of the containers that opened since the last piece.
    opened_at: Option<usize>,
    /// The end of the last marker or task box.
    marker_end: usize,
}

impl<'a> Splitter<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            pieces: Vec::new(),
            open: Vec::new(),
            numbers: Vec::new(),
            leaf: None,
            done: 0,
            opened_at: None,
            marker_end: 0,
        }
    }

    fn front_matter(&mut self, end: usize) {
        let first = line_end(self.text, 0);
        let last = line_start(self.text, trim_break(self.text, end));
        let fence = Fence {
            indent: 0,
            closed: true,
        };
        self.push_lines(PieceKind::Code(Some(fence)), 0..end, first..last);
    }

    fn event(&mut self, event: &Event<'_>, start: usize, end: usize) {
        match event {
            Event::Start(tag) => self.start(tag, start, end),
            Event::End(tag) => self.end(*tag, start, end),
            Event::Rule => {
                self.open_leaf(PieceKind::Rule, start);
                self.close_leaf(end);
            }
            Event::TaskListMarker(checked) => {
                self.marker_end = end;
                if let Some(Level::Item(item)) = self.open.last_mut().map(|open| &mut open.level) {
                    item.task = Some(*checked);
                }
            }
            Event::Html(_) => {}
            _ => self.inline(start, end),
        }
    }

    fn start(&mut self, tag: &Tag<'_>, start: usize, end: usize) {
        match tag {
            Tag::Paragraph => self.open_leaf(PieceKind::Paragraph, start),
            Tag::Heading { level, .. } => self.open_leaf(PieceKind::Heading(*level as u8), start),
            Tag::CodeBlock(CodeBlockKind::Indented) => {
                self.open_leaf(PieceKind::Code(None), start);
            }
            Tag::CodeBlock(CodeBlockKind::Fenced(_)) => {
                let fence = Fence {
                    indent: 0,
                    closed: false,
                };
                self.open_leaf(PieceKind::Code(Some(fence)), start);
            }
            Tag::HtmlBlock => self.open_leaf(PieceKind::Html, start),
            Tag::Table(_) => self.open_leaf(PieceKind::Table, start),
            Tag::List(first) => {
                self.close_implicit();
                self.numbers.push(*first);
            }
            Tag::BlockQuote(_) => self.open_container(start, start + 1, Level::Quote),
            Tag::Item => {
                self.close_implicit();
                let item = self.item(start);
                self.open_container(start, marker_end(self.text, start), Level::Item(item));
            }
            Tag::TableHead | Tag::TableRow | Tag::TableCell | Tag::FootnoteDefinition(_) => {}
            Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Link { .. }
            | Tag::Image { .. } => self.inline(start, end),
        }
    }

    fn end(&mut self, tag: TagEnd, start: usize, end: usize) {
        match tag {
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::CodeBlock
            | TagEnd::HtmlBlock
            | TagEnd::Table => self.close_leaf(end),
            TagEnd::BlockQuote(_) | TagEnd::Item => self.close_container(start, end),
            TagEnd::List(_) => {
                self.close_implicit();
                self.numbers.pop();
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Vec<Piece> {
        self.close_implicit();
        self.pass_lines(self.text.len());
        // Blank lines belong to the piece before them, or to the first one.
        let mut end = self.text.len() as u32;
        for piece in self.pieces.iter_mut().rev() {
            piece.range.end = end;
            end = piece.range.start;
        }
        if let Some(first) = self.pieces.first_mut() {
            first.range.start = 0;
        }
        self.pieces
    }

    /// The item whose marker is at `start`.
    fn item(&mut self, start: usize) -> Item {
        let line = line_start(self.text, start);
        let marker = marker_end(self.text, start) - line;
        let mut walk = self.walk(line);
        let around = walk.column();
        walk.go_to(marker);
        let marker_column = walk.column();
        let gap = walk.indent(CODE_INDENT + 1);
        let blank = self.text[line + walk.bytes()..]
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '\r' | '\n'));
        // A wider gap is one space, and the rest of it makes the text code.
        let gap = if blank || gap > CODE_INDENT { 1 } else { gap };
        let number = self.numbers.last_mut().and_then(|next| {
            let number = *next;
            *next = number.map(|number| number.saturating_add(1));
            number
        });
        Item {
            number,
            task: None,
            width: marker_column + gap - around,
            starts: true,
        }
    }

    fn open_container(&mut self, start: usize, marker_end: usize, level: Level) {
        self.close_implicit();
        let line = line_start(self.text, start);
        self.pass_lines(line);
        self.opened_at.get_or_insert(line);
        self.marker_end = marker_end;
        self.open.push(Open {
            level,
            pieces_before: self.pieces.len(),
        });
    }

    fn close_container(&mut self, start: usize, end: usize) {
        self.close_implicit();
        self.pass_lines(end);
        if self.open.last().map(|open| open.pieces_before) == Some(self.pieces.len()) {
            let line = line_start(self.text, self.marker_end.max(start));
            let content = self.after_marker(self.marker_end);
            let end = line_end(self.text, line);
            self.push(PieceKind::Empty, line..end, content..content, Place::Only);
        }
        self.open.pop();
    }

    fn open_leaf(&mut self, kind: PieceKind, start: usize) {
        self.close_implicit();
        self.pass_lines(line_start(self.text, start));
        self.leaf = Some(Leaf {
            kind,
            start,
            inlines: None,
            implicit: false,
        });
    }

    /// Notes an inline event. One outside a block is in the text of a tight item, and opens it.
    fn inline(&mut self, start: usize, end: usize) {
        let implicit = self.leaf.is_none();
        if implicit {
            self.open_leaf(PieceKind::Paragraph, start);
        }
        if let Some(leaf) = &mut self.leaf {
            leaf.implicit |= implicit;
            leaf.inlines = Some(match leaf.inlines {
                Some((first, last)) => (first.min(start), last.max(end)),
                None => (start, end),
            });
        }
    }

    /// Closes the text of a tight item, which ends where the next block starts.
    fn close_implicit(&mut self) {
        if let Some(Leaf {
            implicit: true,
            inlines: Some((_, end)),
            ..
        }) = self.leaf
        {
            self.close_leaf(end);
        }
    }

    fn close_leaf(&mut self, end: usize) {
        let Some(leaf) = self.leaf.take() else {
            return;
        };
        let line = line_start(self.text, leaf.start);
        let end = if end > leaf.start {
            self.end_of_lines(end)
        } else {
            line_end(self.text, end)
        };
        match (leaf.kind, leaf.inlines) {
            (PieceKind::Paragraph, None) => {
                let content = self.after_marker(self.marker_end);
                self.push(PieceKind::Empty, line..end, content..content, Place::Only);
            }
            (PieceKind::Heading(_), None) => {
                let marks = self.text[leaf.start..].trim_start_matches('#').len();
                let content = self.after_marker(self.text.len() - marks);
                self.push(leaf.kind, line..end, content..content, Place::Only);
            }
            (PieceKind::Paragraph | PieceKind::Heading(_), Some((first, last))) => {
                let content = self.words(first, last);
                if leaf.kind == PieceKind::Paragraph && content.len() > PIECE_BYTES {
                    self.push_lines(PieceKind::Source, line..end, content.start..end);
                } else {
                    self.push(leaf.kind, line..end, content, Place::Only);
                }
            }
            (PieceKind::Code(Some(_)), code) => {
                self.push_fenced(line, end, code.map(|(_, last)| last));
            }
            (PieceKind::Table | PieceKind::Rule, _) => {
                let content = self.after_levels(line)..trim_break(self.text, end);
                self.push(leaf.kind, line..end, content, Place::Only);
            }
            _ => self.push_lines(leaf.kind, line..end, self.after_levels(line)..end),
        }
    }

    /// The text of a paragraph or heading whose inline events cover `first..last`.
    fn words(&self, first: usize, last: usize) -> Range<usize> {
        // The backslash of an escape is in no event.
        let escaped = self.text[..first].ends_with('\\');
        let start = first - usize::from(escaped);
        let rest = &self.text[last..];
        let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        // The last space before the closing `#`s of a heading belongs to them.
        let closing = rest[spaces..].starts_with('#');
        start..last + spaces - usize::from(closing && spaces > 0)
    }

    /// Pushes a fenced block. `code_end` is where the parser found its code to end.
    fn push_fenced(&mut self, line: usize, end: usize, code_end: Option<usize>) {
        let mut walk = self.walk(line);
        let indent = walk.indent(CODE_INDENT - 1) as u8;
        let fence = fence_marks(&self.text[line + walk.bytes()..]);
        let first = line_end(self.text, line);
        let last = line_start(self.text, trim_break(self.text, end));
        let closed = last >= first && {
            let mut walk = self.walk(last);
            walk.indent(CODE_INDENT - 1);
            let rest = &self.text[last + walk.bytes()..end];
            let marks = fence_marks(rest);
            marks.starts_with(fence) && is_blank(&rest[marks.len()..])
        };
        let kind = PieceKind::Code(Some(Fence { indent, closed }));
        // Without a closing fence, the lines after the code can have only the markers of containers.
        let lines = if closed {
            first..last
        } else {
            first..code_end.map_or(first, |at| self.end_of_lines(at))
        };
        self.push_lines(kind, line..end, lines);
    }

    /// Pushes a block that is cut at line breaks. `lines` are the ones that count and show; the first
    /// one can start after markers. The rest of `range` goes to the first and last piece.
    fn push_lines(&mut self, kind: PieceKind, range: Range<usize>, lines: Range<usize>) {
        let cuts = self.cuts(&lines);
        let mut from = lines.start;
        for (index, &cut) in cuts.iter().enumerate() {
            let (first, last) = (index == 0, index + 1 == cuts.len());
            let place = match (first, last) {
                (true, true) => Place::Only,
                (true, false) => Place::First,
                (false, true) => Place::Last,
                (false, false) => Place::Middle,
            };
            let start = if first { range.start } else { from };
            let end = if last { range.end } else { cut };
            let content_end = trim_break(self.text, cut).max(from);
            self.push(kind, start..end, from..content_end, place);
            from = cut;
        }
    }

    /// Where whole lines that end at or after `at` end.
    fn end_of_lines(&self, at: usize) -> usize {
        if self.text[..at].ends_with(['\r', '\n']) {
            at
        } else {
            line_end(self.text, at)
        }
    }

    /// Where to cut `lines`: the end of each piece.
    fn cuts(&self, lines: &Range<usize>) -> Vec<usize> {
        let mut cuts = Vec::new();
        let (mut from, mut at, mut count) = (lines.start, lines.start, 0);
        while at < lines.end {
            let end = line_end(self.text, at).min(lines.end);
            if count == PIECE_LINES || (count > 0 && end - from > PIECE_BYTES) {
                cuts.push(at);
                (from, count) = (at, 0);
            }
            count += 1;
            at = end;
        }
        cuts.push(lines.end);
        cuts
    }

    /// Turns the lines up to `to` that no block covers into source, unless they are blank or hold
    /// only the markers of containers.
    fn pass_lines(&mut self, to: usize) {
        let mut source: Option<Range<usize>> = None;
        while self.done < to {
            let (line, end) = (self.done, line_end(self.text, self.done));
            if end > to {
                break;
            }
            let from = if (line..=end).contains(&self.marker_end) {
                self.marker_end
            } else {
                line
            };
            if is_blank(&self.text[from..end]) {
                self.push_source(source.take());
            } else {
                source = Some(source.map_or(line, |lines| lines.start)..end);
            }
            self.done = end;
        }
        self.push_source(source);
    }

    fn push_source(&mut self, lines: Option<Range<usize>>) {
        if let Some(lines) = lines {
            let content = self.after_levels(lines.start)..lines.end;
            self.push_lines(PieceKind::Source, lines, content);
        }
    }

    fn push(&mut self, kind: PieceKind, range: Range<usize>, content: Range<usize>, place: Place) {
        let start = self
            .opened_at
            .take()
            .map_or(range.start, |line| line.min(range.start));
        self.pieces.push(Piece {
            range: ByteRange::new(start as u32, range.end as u32),
            content: ByteRange::new(content.start as u32, content.end as u32),
            kind,
            levels: self.open.iter().map(|open| open.level).collect(),
            place,
        });
        for open in &mut self.open {
            if let Level::Item(item) = &mut open.level {
                item.starts = false;
            }
        }
        self.done = self.done.max(range.end);
    }

    /// Walks the markers and indents of the open containers on the line at `line`.
    fn walk(&self, line: usize) -> Walk<'a> {
        let end = line_end(self.text, line);
        let mut walk = Walk::new(&self.text[line..end]);
        let opening = line < self.marker_end && self.marker_end <= end;
        walk.levels(self.open.iter().map(|open| open.level), opening);
        walk
    }

    /// Where the text of the line at `line` starts, after the markers of the open containers.
    fn after_levels(&self, line: usize) -> usize {
        line + self.walk(line).bytes()
    }

    /// Where typing starts after a marker that ends at `at`: after one space, if there is one.
    fn after_marker(&self, at: usize) -> usize {
        at + usize::from(self.text[at..].starts_with([' ', '\t']))
    }
}

/// Where the line that byte `at` is in starts.
pub(crate) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind(['\r', '\n']).map_or(0, |found| found + 1)
}

/// Where the line that byte `at` is in ends, with its line break.
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    match text[at..].find(['\r', '\n']) {
        Some(found) if text[at + found..].starts_with("\r\n") => at + found + 2,
        Some(found) => at + found + 1,
        None => text.len(),
    }
}

/// `end` without the line break before it.
fn trim_break(text: &str, end: usize) -> usize {
    let line = &text[..end];
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix(['\r', '\n']))
        .unwrap_or(line)
        .len()
}

/// The end of the list marker at `start`: a bullet, or a number and its delimiter.
fn marker_end(text: &str, start: usize) -> usize {
    let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
    start + digits + 1
}

/// The run of fence characters `line` starts with.
fn fence_marks(line: &str) -> &str {
    let rest = match line.chars().next() {
        Some(mark @ ('`' | '~')) => line.trim_start_matches(mark),
        _ => line,
    };
    &line[..line.len() - rest.len()]
}

/// Whether `line` has only spaces and quote markers.
fn is_blank(line: &str) -> bool {
    line.chars()
        .all(|c| matches!(c, ' ' | '\t' | '>' | '\r' | '\n'))
}

#[cfg(test)]
mod tests;
