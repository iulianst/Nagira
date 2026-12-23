//! Reads the parser's events and cuts the text they cover into pieces.

use std::ops::Range;

use nagira_core::ByteRange;
use rune_markdown::{CodeBlockKind, Event, Tag, TagEnd};

use super::{
    Fence, Item, Level, PIECE_BYTES, PIECE_LINES, Piece, PieceKind, Place, line_end, line_start,
    trim_break,
};
use crate::indent::{CODE_INDENT, Walk};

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

pub(super) struct Splitter<'a> {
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
    /// The parser's open blocks, inline constructs included.
    depth: usize,
    /// The lines on which top-level blocks start.
    tops: Vec<usize>,
}

impl<'a> Splitter<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            pieces: Vec::new(),
            open: Vec::new(),
            numbers: Vec::new(),
            leaf: None,
            done: 0,
            opened_at: None,
            marker_end: 0,
            depth: 0,
            tops: Vec::new(),
        }
    }

    pub(super) fn front_matter(&mut self, end: usize) {
        let first = line_end(self.text, 0);
        let last = line_start(self.text, trim_break(self.text, end));
        let fence = Fence {
            indent: 0,
            closed: true,
        };
        self.push_lines(PieceKind::Code(Some(fence)), 0..end, first..last);
    }

    pub(super) fn event(&mut self, event: &Event<'_>, start: usize, end: usize) {
        if self.depth == 0 && matches!(event, Event::Start(_) | Event::Rule) {
            self.tops.push(line_start(self.text, start));
        }
        match event {
            Event::Start(_) => self.depth += 1,
            Event::End(_) => self.depth -= 1,
            _ => {}
        }
        match event {
            Event::Start(tag) => self.start(tag, start, end),
            Event::End(tag) => self.end(*tag, start, end),
            Event::Rule => {
                self.open_leaf(PieceKind::Rule, start);
                self.close_leaf(end);
            }
            Event::TaskListMarker(checked) => {
                // The marker of the item can be on a line before the box.
                self.pass_lines(line_start(self.text, start));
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

    /// The pieces, and where splitting can start again.
    pub(super) fn finish(mut self) -> (Vec<Piece>, Vec<u32>) {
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
        let restarts = self.restarts();
        (self.pieces, restarts)
    }

    /// The start of the text, and of each top-level block after a blank line whose first line cannot be
    /// read as more of the block above. What comes before such a place does not change what is after it.
    fn restarts(&mut self) -> Vec<u32> {
        let mut tops = std::mem::take(&mut self.tops);
        tops.sort_unstable();
        tops.dedup();
        tops.retain(|&at| {
            let line = &self.text[at..line_end(self.text, at)];
            let above = &self.text[..trim_break(self.text, at)];
            let above = &above[line_start(above, above.len())..];
            let is_piece = self
                .pieces
                .binary_search_by_key(&(at as u32), |piece| piece.range.start)
                .is_ok();
            let blank = above.trim_matches([' ', '\t']).is_empty();
            at > 0 && is_piece && blank && Walk::new(line).indent(CODE_INDENT) < CODE_INDENT
        });
        std::iter::once(0)
            .chain(tops.into_iter().map(|at| at as u32))
            .collect()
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
        self.close_marker_line(line);
        self.opened_at.get_or_insert(line);
        self.marker_end = marker_end;
        self.open.push(Open {
            level,
            pieces_before: self.pieces.len(),
        });
    }

    /// Gives an item a piece of its own when its marker is alone on a line before `line`, where a list
    /// or quote in it starts. Without one, there would be no field to write its text in.
    fn close_marker_line(&mut self, line: usize) {
        let Some(open) = self.open.last() else {
            return;
        };
        let has_piece = open.pieces_before < self.pieces.len();
        if has_piece || open.level == Level::Quote || self.marker_end >= line {
            return;
        }
        self.push_empty(line_start(self.text, self.marker_end));
    }

    /// Pushes a piece without text for the line at `line`, where the last marker is.
    fn push_empty(&mut self, line: usize) {
        let content = self.after_marker(self.marker_end);
        let end = line_end(self.text, line);
        self.push(PieceKind::Empty, line..end, content..content, Place::Only);
    }

    fn close_container(&mut self, start: usize, end: usize) {
        self.close_implicit();
        self.pass_lines(end);
        if self.open.last().map(|open| open.pieces_before) == Some(self.pieces.len()) {
            self.push_empty(line_start(self.text, self.marker_end.max(start)));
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
            (kind, _) => {
                self.push_lines(kind, line..end, self.after_levels(line)..end);
                if kind == PieceKind::Html {
                    self.extend_open();
                }
            }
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
            marks.starts_with(fence)
                && rest[marks.len()..]
                    .trim_matches([' ', '\t', '\r', '\n'])
                    .is_empty()
        };
        let kind = PieceKind::Code(Some(Fence { indent, closed }));
        // Without a closing fence, the lines after the code can have only the markers of containers.
        let lines = if closed {
            first..last
        } else if code_end.is_none() && self.is_out_of_quote(first) {
            // The code has no line, so its content is on the line of the fence.
            let fence_end = trim_break(self.text, first);
            fence_end..fence_end
        } else {
            first..code_end.map_or(first, |at| self.end_of_lines(at))
        };
        self.push_lines(kind, line..end, lines);
        if !closed {
            self.extend_open();
        }
    }

    /// Whether the line at byte `line` is blank and ends a quote around the open block.
    fn is_out_of_quote(&self, line: usize) -> bool {
        let source = &self.text[line..line_end(self.text, line)];
        let is_quoted = self.open.iter().any(|open| open.level == Level::Quote);
        let is_inside = Walk::new(source).levels(self.open.iter().map(|open| open.level), false);
        is_quoted && !is_inside && !source.is_empty() && source.trim().is_empty()
    }

    /// Adds the last line of the text to the content of the last piece, a block that is still open,
    /// if that line is empty and text typed on it would be in the block.
    fn extend_open(&mut self) {
        let Some(piece) = self.pieces.last() else {
            return;
        };
        let mut last = piece.content.end as usize;
        if self.text[last..].starts_with(['\r', '\n']) {
            // Such a line ends the block too.
            if line_start(self.text, last) == last && self.is_out_of_quote(last) {
                return;
            }
            last = line_end(self.text, last);
        }
        if line_end(self.text, last) != self.text.len() {
            return;
        }
        let line = &self.text[last..];
        let mut walk = Walk::new(line);
        let inside = walk.levels(self.open.iter().map(|open| open.level), false);
        let has_break = self.text[..last].ends_with(['\r', '\n']);
        if inside && has_break && line[walk.bytes()..].trim_matches([' ', '\t']).is_empty() {
            let end = self.text.len() as u32;
            if let Some(piece) = self.pieces.last_mut() {
                piece.content.end = end;
            }
        }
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
            if self.open.is_empty() {
                self.tops.push(lines.start);
            }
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

    /// Where typing starts after a marker that ends at `at`: after the spaces, if nothing else is on the
    /// line. After more of them the text would be code, and after a line below that is in the item but
    /// not as far in, it would not be. Then it starts after one space or tab.
    fn after_marker(&self, at: usize) -> usize {
        let one = at + usize::from(self.text[at..].starts_with([' ', '\t']));
        let rest = &self.text[at..line_end(self.text, at)];
        let gap = rest.len() - rest.trim_start_matches(' ').len();
        if !(2..=CODE_INDENT).contains(&gap) || !rest[gap..].trim_matches(['\r', '\n']).is_empty() {
            return one;
        }
        let line = line_start(self.text, at);
        let column = Walk::new(&self.text[line..]);
        let column = |end: usize| {
            let mut walk = column;
            walk.go_to(end);
            walk.column()
        };
        let marker = column(at - line);
        let next = line_end(self.text, at);
        let next = &self.text[next..line_end(self.text, next)];
        let indent = next.len() - next.trim_start_matches([' ', '\t', '>']).len();
        let mut below = Walk::new(next);
        below.go_to(indent);
        let is_less = (marker + 1..marker + gap).contains(&below.column());
        if is_less && !is_blank(next) {
            one
        } else {
            at + gap
        }
    }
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
