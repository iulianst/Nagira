//! The overlay: what the editor shows over the raw Markdown source. Hidden ranges, marks, block
//! styles, spans and line widgets are all derived from the source and never change its text.

use std::ops::Range;

use rune::{Block, Color, Mark, MarkRange, Span};
use rune_markdown::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// What the editor draws over the source. Applied to a `TextEdit`, it never changes the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub concealed: Vec<Range<usize>>,
    pub marks: Vec<MarkRange>,
    /// One block style per `\n`-separated line of the source.
    pub blocks: Vec<Block>,
    pub spans: Vec<Span>,
    pub widgets: Vec<Widget>,
}

/// A block drawn in the text flow, below the visual line that holds byte `at`.
#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    /// A GFM table; `rows[0]` is the header.
    Table {
        at: usize,
        rows: Vec<Vec<String>>,
    },
    Image {
        at: usize,
        alt: String,
    },
    Rule {
        at: usize,
    },
}

/// The grey of syntax markers shown while the caret is inside their construct.
const MARKER_GREY: (u8, u8, u8) = (138, 138, 138);

/// Derives the overlay for `source`. Syntax that touches `reveal` (the caret or selection) stays
/// visible, dimmed, so it can be edited.
#[must_use]
pub fn decorate(source: &str, reveal: Range<usize>) -> Overlay {
    let starts = line_starts(source);
    let blocks = vec![Block::Paragraph; starts.len()];
    let mut d = Decorator {
        source,
        starts: &starts,
        reveal,
        out: Overlay {
            blocks,
            ..Overlay::default()
        },
        lists: Vec::new(),
        table: None,
        image: None,
    };
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        d.event(event, range);
    }
    d.out
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

struct Decorator<'a> {
    source: &'a str,
    starts: &'a [usize],
    reveal: Range<usize>,
    out: Overlay,
    /// One entry per open list: whether it is ordered.
    lists: Vec<bool>,
    /// The table being read: its source range and its rows so far.
    table: Option<(Range<usize>, Vec<Vec<String>>)>,
    /// The image being read: its source range and its alt text so far.
    image: Option<(Range<usize>, String)>,
}

impl Decorator<'_> {
    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(end) => self.end(end),
            Event::Text(text) => self.text(&text),
            Event::Code(code) => self.inline_code(range, &code),
            Event::Rule => {
                self.hide(&range, range.clone());
                if !self.revealed(&range) {
                    self.out.widgets.push(Widget::Rule { at: range.start });
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Heading { level, .. } => {
                let marker = skip(self.source, range.start, |c| c == '#' || c == ' ');
                self.set_block(range.start, Block::Heading(level as u8));
                self.hide(&range, range.start..marker);
            }
            Tag::BlockQuote(_) => self.quote(range),
            Tag::CodeBlock(kind) => self.code_block(&kind, range),
            Tag::List(start) => self.lists.push(start.is_some()),
            Tag::Item => self.item(range),
            Tag::Emphasis => self.wrap(range, 1, Mark::Italic),
            Tag::Strong => self.wrap(range, 2, Mark::Bold),
            Tag::Strikethrough => {
                // GFM strikes with one tilde or two.
                let text = &self.source[range.clone()];
                let tildes = text.len() - text.trim_start_matches('~').len();
                self.wrap(range, tildes, Mark::Strike);
            }
            Tag::Link { dest_url, .. } => self.link(range, &dest_url),
            Tag::Image { .. } => {
                self.hide(&range, range.clone());
                self.image = Some((range, String::new()));
            }
            Tag::Table(_) => self.table = Some((range, Vec::new())),
            Tag::TableHead | Tag::TableRow => {
                if let Some((_, rows)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                if let Some((_, rows)) = &mut self.table
                    && let Some(row) = rows.last_mut()
                {
                    row.push(String::new());
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, end: TagEnd) {
        match end {
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Image => {
                if let Some((range, alt)) = self.image.take()
                    && !self.revealed(&range)
                {
                    self.out.widgets.push(Widget::Image {
                        at: range.start,
                        alt,
                    });
                }
            }
            TagEnd::Table => {
                if let Some((range, rows)) = self.table.take()
                    && !self.revealed(&range)
                {
                    let ends_with_break = range.end > range.start
                        && self.source.as_bytes().get(range.end - 1) == Some(&b'\n');
                    let end = match self.source.as_bytes().get(range.end) {
                        Some(b'\n') if !ends_with_break => range.end + 1,
                        _ => range.end,
                    };
                    self.hide(&range, range.start..end);
                    self.out.widgets.push(Widget::Table {
                        at: range.start,
                        rows,
                    });
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
        }
        self.push_table_text(text);
    }

    fn push_table_text(&mut self, text: &str) {
        if let Some((_, rows)) = &mut self.table
            && let Some(cell) = rows.last_mut().and_then(|row| row.last_mut())
        {
            cell.push_str(text);
        }
    }

    fn inline_code(&mut self, range: Range<usize>, code: &str) {
        self.push_table_text(code);
        let ticks = skip(self.source, range.start, |c| c == '`') - range.start;
        let inner = range.start + ticks..range.end.saturating_sub(ticks).max(range.start + ticks);
        self.hide(&range, range.start..range.start + ticks);
        self.hide(&range, inner.end..range.end);
        self.out.marks.push(MarkRange::new(inner, Mark::Code));
    }

    fn quote(&mut self, range: Range<usize>) {
        for line in self.lines_in(&range) {
            self.set_block(self.starts[line], Block::Quote);
            let from = self.starts[line];
            let mut at = skip(self.source, from, |c| c == ' ' || c == '\t');
            while self.source.as_bytes().get(at) == Some(&b'>') {
                let mut end = at + 1;
                if self.source.as_bytes().get(end) == Some(&b' ') {
                    end += 1;
                }
                self.hide(&range, at..end);
                at = skip(self.source, end, |c| c == ' ' || c == '\t');
            }
        }
    }

    fn code_block(&mut self, kind: &CodeBlockKind<'_>, range: Range<usize>) {
        let fenced = matches!(kind, CodeBlockKind::Fenced(_));
        let lines = self.lines_in(&range);
        let (first, last) = (*lines.start(), *lines.end());
        for line in lines {
            self.set_block(self.starts[line], Block::Code);
            let end = self
                .starts
                .get(line + 1)
                .copied()
                .unwrap_or(self.source.len());
            // An unclosed block ends in code, which stays in view.
            let closing = line == last && is_fence(&self.source[self.starts[line]..end]);
            if fenced && (line == first || closing) {
                self.hide(&range, self.starts[line]..end);
            }
        }
    }

    fn item(&mut self, range: Range<usize>) {
        let marker_start = skip(self.source, range.start, |c| matches!(c, ' ' | '\t' | '>'));
        let marker_end = marker_len(self.source, marker_start);
        let depth = self.lists.len().saturating_sub(1).min(3) as u8;
        let ordered = self.lists.last().copied().unwrap_or(false);
        let block = if ordered {
            Block::Numbered(depth)
        } else {
            Block::Bullet(depth)
        };
        self.set_block(range.start, block);
        self.hide(&range, marker_start..marker_end);
    }

    /// A span delimited on both sides by `delim` bytes, such as `*em*` or `**strong**`.
    fn wrap(&mut self, range: Range<usize>, delim: usize, mark: Mark) {
        if range.len() < 2 * delim {
            return;
        }
        let inner = range.start + delim..range.end - delim;
        self.hide(&range, range.start..inner.start);
        self.hide(&range, inner.end..range.end);
        self.out.marks.push(MarkRange::new(inner, mark));
    }

    fn link(&mut self, range: Range<usize>, dest: &str) {
        let text = self.source.get(range.clone()).unwrap_or("");
        let (inner, tail) = if text.starts_with('<') && text.ends_with('>') {
            (range.start + 1..range.end - 1, None)
        } else if let Some(at) = text.rfind("](").or_else(|| text.rfind("][")) {
            (
                range.start + 1..range.start + at,
                Some(range.start + at..range.end),
            )
        } else {
            (range.start + 1..range.end.saturating_sub(1), None)
        };
        if inner.start > inner.end {
            return;
        }
        self.hide(&range, range.start..inner.start);
        match tail {
            Some(tail) => self.hide(&range, tail),
            None => self.hide(&range, inner.end..range.end),
        }
        self.out
            .marks
            .push(MarkRange::new(inner, Mark::Link(dest.to_owned())));
    }

    fn hide(&mut self, construct: &Range<usize>, r: Range<usize>) {
        if r.is_empty() {
            return;
        }
        if self.revealed(construct) {
            let grey = Color::srgb_u8(MARKER_GREY.0, MARKER_GREY.1, MARKER_GREY.2);
            self.out.spans.push(Span {
                color: Some(grey),
                ..Span::new(r.start, r.end)
            });
        } else {
            self.out.concealed.push(r);
        }
    }

    fn revealed(&self, construct: &Range<usize>) -> bool {
        construct.start <= self.reveal.end && self.reveal.start <= construct.end
    }

    fn set_block(&mut self, at: usize, block: Block) {
        let line = line_of(self.starts, at);
        if let Some(slot) = self.out.blocks.get_mut(line) {
            *slot = block;
        }
    }

    fn lines_in(&self, range: &Range<usize>) -> std::ops::RangeInclusive<usize> {
        let first = line_of(self.starts, range.start);
        let last = line_of(self.starts, range.end.saturating_sub(1).max(range.start));
        first..=last.max(first)
    }
}

/// Byte offsets where each `\n`-separated line starts.
fn line_starts(source: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(source.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

fn line_of(starts: &[usize], at: usize) -> usize {
    starts.partition_point(|&s| s <= at).saturating_sub(1)
}

/// The first byte at or after `from` that `keep` rejects.
fn skip(source: &str, from: usize, keep: impl Fn(char) -> bool) -> usize {
    let rest = source.get(from..).unwrap_or("");
    from + rest
        .char_indices()
        .find(|&(_, c)| !keep(c))
        .map_or(rest.len(), |(i, _)| i)
}

/// The end of a list marker at `at` (`-`, `*`, `+`, or `1.` / `1)`) with the space after it.
fn marker_len(source: &str, at: usize) -> usize {
    let bytes = source.as_bytes();
    let mut end = match bytes.get(at) {
        Some(b'-' | b'*' | b'+') => at + 1,
        Some(b'0'..=b'9') => {
            let digits = skip(source, at, |c| c.is_ascii_digit());
            match bytes.get(digits) {
                Some(b'.' | b')') => digits + 1,
                _ => return at,
            }
        }
        _ => return at,
    };
    if matches!(bytes.get(end), Some(b' ' | b'\t')) {
        end += 1;
    }
    end
}

/// Whether `line` is a code fence, inside any quote or list indentation.
fn is_fence(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t', '>']);
    line.starts_with("```") || line.starts_with("~~~")
}
