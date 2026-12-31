//! The inline content of a piece as source ranges: what an editor needs to hide the syntax and to
//! style the rest. A piece is parsed alone, with the document's link definitions.

use std::ops::Range;

use nagira_core::ByteRange;
use rune_markdown::{Event, Tag, TagEnd};

use crate::pieces::{Definitions, Piece, PieceKind, line_end};
use crate::{Part, math};

/// An inline construct and its source, delimiters included.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InlineRange {
    /// Where it is in the document.
    pub range: ByteRange,
    /// What it is.
    pub kind: InlineKind,
}

/// What an inline construct is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InlineKind {
    /// Text that shows as written.
    Text,
    /// An escape or entity, and the text it stands for.
    Character(String),
    /// A line break that shows as a space, with the prefix of the next line.
    SoftBreak,
    /// A line break that shows as one, with the two spaces or the backslash that make it and the prefix of
    /// the next line.
    HardBreak,
    /// Raw HTML.
    Html,
    /// Inline code.
    Code {
        /// The code without its ticks, and without the space that can be beside them.
        content: ByteRange,
    },
    /// Emphasis.
    Emphasis,
    /// Strong emphasis.
    Strong,
    /// Struck text.
    Strikethrough,
    /// A link.
    Link {
        /// Where it goes.
        dest: String,
    },
    /// An image. What is inside it is not listed.
    Image {
        /// Its text, for when it is not shown.
        alt: String,
    },
    /// A formula. The parser knows none: [`inlines`] finds them.
    Math {
        /// Its LaTeX, without the signs around it and the prefixes of its lines.
        tex: String,
        /// The signs around it.
        signs: Signs,
    },
}

/// The signs around a formula.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signs {
    /// `$…$`
    Dollar,
    /// `$$…$$`
    Dollars,
    /// `` $`…`$ ``, with this many backticks on each side.
    Ticks(u32),
}

/// The inline constructs of `piece`, a paragraph, heading or cell of `text`, each before the ones inside
/// it. Other pieces have none. The breaks in code and HTML come after it. What is inside a formula is not listed.
#[must_use]
pub fn inlines(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<InlineRange> {
    if !piece.kind.has_words() {
        return Vec::new();
    }
    let joined = Joined::new(text, piece);
    list(&joined, math::find(&joined.text, definitions).into_iter())
}

/// The constructs that `parts` of `joined` are.
fn list<'a>(
    joined: &Joined,
    parts: impl Iterator<Item = (Part<'a>, Range<usize>)>,
) -> Vec<InlineRange> {
    let mut found = Found {
        joined,
        out: Vec::new(),
        covered: 0,
    };
    let mut alt: Option<(usize, String)> = None;
    let mut images = 0;
    for (part, range) in parts {
        let event = match part {
            Part::Event(event) => event,
            Part::Formula { tex, source, signs } => {
                match &mut alt {
                    Some((_, words)) => words.push_str(&source.replace('\n', " ")),
                    None => found.push(range, InlineKind::Math { tex, signs }),
                }
                continue;
            }
        };
        if let Some((start, words)) = &mut alt {
            match event {
                Event::Start(Tag::Image { .. }) => images += 1,
                Event::End(TagEnd::Image) if images > 0 => images -= 1,
                Event::End(TagEnd::Image) => {
                    let kind = InlineKind::Image {
                        alt: std::mem::take(words),
                    };
                    let whole = *start..range.end;
                    found.push(whole, kind);
                    alt = None;
                }
                Event::Text(text) | Event::Code(text) | Event::InlineHtml(text) => {
                    words.push_str(&text);
                }
                Event::SoftBreak => words.push(' '),
                Event::HardBreak => words.push('\n'),
                _ => {}
            }
        } else if let Event::Start(Tag::Image { .. }) = event {
            alt = Some((range.start, String::new()));
        } else {
            found.event(event, range);
        }
    }
    found.out
}

/// Where the formulas, with their signs, and the plain web addresses are in `piece`, a paragraph, heading or cell of `text`.
pub(crate) fn literals(text: &str, piece: &Piece, definitions: &Definitions) -> Vec<Range<usize>> {
    let joined = Joined::new(text, piece);
    let ranges = math::literals(&joined.text, definitions);
    ranges.iter().map(|range| joined.range(range)).collect()
}

/// The content of `piece` with the prefix of every line removed.
pub(crate) fn unprefixed(text: &str, piece: &Piece) -> String {
    Joined::new(text, piece).text
}

/// The content of a piece with the prefix of every line removed, as the parser reads it.
struct Joined {
    text: String,
    /// Where each line starts, in `text` and in the document.
    lines: Vec<(usize, usize)>,
}

impl Joined {
    fn new(source: &str, piece: &Piece) -> Self {
        let (start, end) = (piece.content.start as usize, piece.content.end as usize);
        let mut joined = Self {
            text: String::with_capacity(end - start),
            lines: Vec::new(),
        };
        let mut at = start;
        while at < end || joined.lines.is_empty() {
            let next = line_end(source, at).min(end);
            let line = &source[at..next];
            // The rest of a tab after the marker of a quote or item is no text of a table.
            let prefix = if at == start && piece.kind != PieceKind::Table {
                0
            } else {
                let rest = &line[piece.line_prefix(source, at)..];
                line.len() - rest.trim_start_matches([' ', '\t']).len()
            };
            joined.lines.push((joined.text.len(), at + prefix));
            joined.text.push_str(&line[prefix..]);
            at = next;
        }
        joined
    }

    /// The place in the document of `at`. At the start of a line, it is after the prefix.
    fn start(&self, at: usize) -> usize {
        self.place(self.lines.partition_point(|line| line.0 <= at), at)
    }

    /// As [`Joined::start`], but at the start of a line it is the end of the line before.
    fn end(&self, at: usize) -> usize {
        self.place(self.lines.partition_point(|line| line.0 < at), at)
    }

    fn place(&self, lines: usize, at: usize) -> usize {
        let (joined, source) = self.lines[lines.saturating_sub(1)];
        source + (at - joined)
    }

    /// The document range of `range`.
    fn range(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.start(range.start);
        start..self.end(range.end).max(start)
    }

    /// The document ranges of the line breaks inside `range`, each with the next line's prefix.
    fn breaks(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let first = self.lines.partition_point(|line| line.0 <= range.start);
        let last = self.lines.partition_point(|line| line.0 <= range.end);
        self.lines[first..last.max(first)]
            .iter()
            .map(|&(joined, source)| {
                let line = &self.text[..joined];
                let length = if line.ends_with("\r\n") { 2 } else { 1 };
                self.end(joined - length)..source
            })
            .collect()
    }
}

struct Found<'a> {
    joined: &'a Joined,
    out: Vec<InlineRange>,
    /// The end of the last leaf.
    covered: usize,
}

impl Found<'_> {
    fn push(&mut self, range: Range<usize>, kind: InlineKind) {
        self.covered = range.end;
        self.open(&range, kind);
    }

    /// Adds a construct with others inside.
    fn open(&mut self, range: &Range<usize>, kind: InlineKind) {
        let range = self.joined.range(range);
        self.add(&range, kind);
    }

    fn add(&mut self, range: &Range<usize>, kind: InlineKind) {
        self.out.push(InlineRange {
            range: byte_range(range),
            kind,
        });
    }

    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Text(shown) => self.text(&shown, range),
            Event::Code(_) => self.code(range),
            Event::InlineHtml(_) => {
                self.push(range.clone(), InlineKind::Html);
                self.add_breaks(&range, &InlineKind::HardBreak);
            }
            Event::SoftBreak => self.line_break(&range, InlineKind::SoftBreak),
            Event::HardBreak => self.line_break(&range, InlineKind::HardBreak),
            Event::Start(Tag::Emphasis) => self.open(&range, InlineKind::Emphasis),
            Event::Start(Tag::Strong) => self.open(&range, InlineKind::Strong),
            Event::Start(Tag::Strikethrough) => self.open(&range, InlineKind::Strikethrough),
            Event::Start(Tag::Link { dest_url, .. }) => {
                let dest = dest_url.into_owned();
                self.open(&range, InlineKind::Link { dest });
            }
            _ => {}
        }
    }

    fn line_break(&mut self, range: &Range<usize>, kind: InlineKind) {
        self.covered = range.end;
        let own = &self.joined.text[range.clone()];
        let spaces = own.len() - own.trim_start_matches(' ').len();
        // Two spaces make a hard break. More of them are no part of it, as one before a soft break.
        let range = range.start + spaces.saturating_sub(2)..range.end;
        let place = self.joined.start(range.start)..self.joined.start(range.end);
        self.add(&place, kind);
    }

    fn text(&mut self, shown: &str, mut range: Range<usize>) {
        let text = &self.joined.text;
        // The event of an escaped character leaves out its backslash.
        if range.start > self.covered && text[..range.start].ends_with('\\') {
            let character = range.start..range.start + 1;
            let kind = InlineKind::Character(text[character.clone()].to_owned());
            self.push(character.start - 1..character.end, kind);
            range.start = character.end;
            if !range.is_empty() {
                self.push(range, InlineKind::Text);
            }
            return;
        }
        let source = &text[range.clone()];
        // A NUL shows as another character, but is written as it is.
        let kind = if source == shown || source.contains('\0') {
            InlineKind::Text
        } else {
            InlineKind::Character(shown.to_owned())
        };
        self.push(range, kind);
    }

    fn code(&mut self, range: Range<usize>) {
        let whole = &self.joined.text[range.clone()];
        let ticks = whole.len() - whole.trim_start_matches('`').len();
        let mut content = range.start + ticks..range.end - ticks;
        let code = &self.joined.text[content.clone()];
        let space = [' ', '\r', '\n'];
        // One space on each side is not part of the code, unless there is nothing else.
        if code.starts_with(space) && code.ends_with(space) && !code.trim_matches(space).is_empty()
        {
            content.start += if code.starts_with("\r\n") { 2 } else { 1 };
            content.end -= if code.ends_with("\r\n") { 2 } else { 1 };
        }
        let place = byte_range(&self.joined.range(&content));
        self.push(range, InlineKind::Code { content: place });
        self.add_breaks(&content, &InlineKind::SoftBreak);
    }

    fn add_breaks(&mut self, range: &Range<usize>, kind: &InlineKind) {
        for place in self.joined.breaks(range) {
            self.add(&place, kind.clone());
        }
    }
}

fn byte_range(range: &Range<usize>) -> ByteRange {
    ByteRange::new(range.start as u32, range.end as u32)
}

#[cfg(test)]
mod tests;
