//! Nagira markdown: the nested block tree of a Markdown document, keyed by source byte
//! range. Wraps `rune-markdown`'s event stream into blocks and inlines; nesting is kept,
//! never flattened: a list inside a quote inside a list stays nested here.
//!
//! Every range keys the parsed text slice (the document text without a BOM); the bytes on
//! disk stay the source of truth.

#![forbid(unsafe_code)]

mod build;
pub mod edit;
mod fenced_text;
pub mod flowchart;
mod indent;
mod inline;
mod mail;
mod math;
mod pieces;
mod table;
pub mod tex;
mod web;

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::ByteRange;
use rune_markdown::{Event, Options, Parser};

use build::{Frame, end, mark_task, push_block, push_inline, push_text, start};

pub use fenced_text::{code_of, language_name};
pub use inline::{InlineKind, InlineRange, Signs, inlines};
pub use pieces::{
    Definitions, Fence, Item, Level, PIECE_BYTES, PIECE_LINES, Piece, PieceKind, Place, Resplit,
    Split, is_diagram, is_math, split,
};
pub use rune_markdown::Alignment;
pub use table::{Cell, CellText, Grid};

/// A block of the document tree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Block<'a> {
    /// An ATX or Setext heading.
    Heading {
        /// Heading level, 1 to 6.
        level: u8,
        /// Range of the heading content in the parsed text.
        range: ByteRange,
        /// Inline content of the heading.
        inlines: Vec<Inline<'a>>,
    },
    /// A paragraph.
    Paragraph {
        /// Range of the paragraph content in the parsed text.
        range: ByteRange,
        /// Inline content of the paragraph.
        inlines: Vec<Inline<'a>>,
    },
    /// A fenced or indented code block.
    CodeBlock {
        /// Range of the code content in the parsed text.
        range: ByteRange,
        /// The fence's info string, when fenced.
        info: Option<Cow<'a, str>>,
        /// What follows the opening fence on its line, as it is written. `None` without a fence.
        written: Option<&'a str>,
        /// Whether a closing fence ends it. Indented code and HTML have none.
        closed: bool,
        /// The code text, borrowed from the parsed text.
        text: Cow<'a, str>,
    },
    /// A block quote.
    Quote {
        /// Range of the quote in the parsed text.
        range: ByteRange,
        /// The quoted blocks.
        blocks: Vec<Block<'a>>,
    },
    /// A bullet or ordered list.
    List {
        /// `Some(start)` for ordered lists, `None` for bullet lists.
        ordered: Option<u64>,
        /// Range of the list in the parsed text.
        range: ByteRange,
        /// The list items.
        items: Vec<ListItem<'a>>,
    },
    /// A thematic break (`---`, `***`, `___`).
    ThematicBreak {
        /// Range of the break in the parsed text.
        range: ByteRange,
    },
    /// A GFM pipe table.
    Table {
        /// Range of the table in the parsed text.
        range: ByteRange,
        /// One alignment per column.
        alignments: Vec<Alignment>,
        /// The header row's cells.
        head: Vec<Vec<Inline<'a>>>,
        /// The body rows, each a list of cells.
        rows: Vec<Vec<Vec<Inline<'a>>>>,
    },
}

/// One item of a list: blocks, not a single paragraph, so nested lists and quotes work.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListItem<'a> {
    /// Range of the item in the parsed text.
    pub range: ByteRange,
    /// The box of the item, if it is a task.
    pub task: Option<Task>,
    /// The item's blocks.
    pub blocks: Vec<Block<'a>>,
}

/// The box of a task: `[ ]` or `[x]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Task {
    /// Whether it is checked.
    pub checked: bool,
    /// Range of the box in the parsed text, with its brackets.
    pub range: ByteRange,
}

/// Inline content of a block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Inline<'a> {
    /// Literal text.
    Text(Cow<'a, str>),
    /// An HTML tag in a text, as it is written. The viewer renders none, so it is shown.
    Html(Cow<'a, str>),
    /// An inline backtick code span, delimiters stripped.
    Code(Cow<'a, str>),
    /// `*em*` or `_em_`.
    Emphasis {
        /// The emphasized inlines.
        inlines: Vec<Inline<'a>>,
    },
    /// `**strong**` or `__strong__`.
    Strong {
        /// The strong inlines.
        inlines: Vec<Inline<'a>>,
    },
    /// GFM `~~strike~~`.
    Strikethrough {
        /// The struck inlines.
        inlines: Vec<Inline<'a>>,
    },
    /// A hyperlink.
    Link {
        /// The unescaped destination URL.
        dest: Cow<'a, str>,
        /// The link's inline label.
        inlines: Vec<Inline<'a>>,
    },
    /// An image.
    Image {
        /// The unescaped destination URL.
        dest: Cow<'a, str>,
        /// The image's alt text, flattened.
        alt: Cow<'a, str>,
    },
    /// A formula. Only [`parse_for_reading`] finds them; [`parse`] leaves them as text.
    Math {
        /// Its LaTeX, without the signs around it.
        tex: String,
        /// The same with the signs around it. Its lines are those of the document.
        source: String,
        /// Whether it has a line of its own (`$$`).
        is_display: bool,
    },
}

/// What the block tree is built from: an event of the parser, or a formula.
#[derive(Clone)]
enum Part<'a> {
    Event(Event<'a>),
    Formula {
        tex: String,
        source: String,
        signs: Signs,
    },
}

/// Parses `text` into the block tree. GFM tables, strikethrough and task lists are on.
#[must_use]
pub fn parse(text: &str) -> Vec<Block<'_>> {
    let (root, body) = opening(text);
    let events = Parser::new_ext(&text[body..], options()).into_offset_iter();
    build(
        text,
        root,
        body,
        events.map(|(event, range)| (Part::Event(event), range)),
    )
}

/// Parses `text` for Read mode: with its formulas, and with links for the web and mail addresses in its texts.
#[must_use]
pub fn parse_for_reading(text: &str) -> Vec<Block<'_>> {
    let mut blocks = if text.contains('$') || web::may_have_address(text) {
        let (root, body) = opening(text);
        build(text, root, body, math::parts(&text[body..]).into_iter())
    } else {
        parse(text)
    };
    // The `@` can be written as an entity.
    if text.contains(['@', '&']) {
        mail::link_mails(&mut blocks);
    }
    blocks
}

/// The front matter as a block, if there is one, and where the Markdown after it starts.
fn opening(text: &str) -> (Vec<Block<'_>>, usize) {
    front_matter(text).map_or((Vec::new(), 0), |(block, body)| (vec![block], body))
}

/// Builds the block tree of `text`. It adds the blocks to `root`, and `body` to each range.
fn build<'a>(
    text: &'a str,
    mut root: Vec<Block<'a>>,
    body: usize,
    parts: impl Iterator<Item = (Part<'a>, Range<usize>)>,
) -> Vec<Block<'a>> {
    let mut stack: Vec<Frame<'a>> = Vec::new();
    for (part, range) in parts {
        let range = ByteRange::from_range(range.start + body..range.end + body).unwrap_or_default();
        let event = match part {
            Part::Event(event) => event,
            Part::Formula { tex, source, signs } => {
                push_inline(
                    Inline::Math {
                        tex,
                        source,
                        is_display: signs == Signs::Dollars,
                    },
                    range,
                    &mut stack,
                );
                continue;
            }
        };
        match event {
            Event::Start(tag) => start(tag, range, &mut stack),
            Event::End(end_tag) => end(end_tag, range, text, &mut stack, &mut root),
            Event::Text(text) => push_text(text, range, &mut stack),
            Event::Code(code) => push_inline(Inline::Code(code), range, &mut stack),
            // Soft breaks in prose are whitespace; hard breaks stay line breaks.
            Event::SoftBreak => push_text(" ".into(), range, &mut stack),
            Event::HardBreak => push_text("\n".into(), range, &mut stack),
            Event::Rule => push_block(Block::ThematicBreak { range }, &mut stack, &mut root),
            // The viewer renders no HTML, so it is shown as source.
            Event::Html(html) => push_text(html, range, &mut stack),
            Event::InlineHtml(html) => push_inline(Inline::Html(html), range, &mut stack),
            // Formulas are parts of their own: the options leave them as text.
            Event::InlineMath(_) | Event::DisplayMath(_) | Event::FootnoteReference(_) => {}
            Event::TaskListMarker(checked) => mark_task(Task { checked, range }, &mut stack),
        }
    }
    root
}

/// The YAML (`---`) or TOML (`+++`) block that opens a document, shown as source, and where the
/// Markdown after it starts. The parser knows no front matter and would read it as a rule and a
/// heading. Its first line must set a key, so a document that opens with a rule stays Markdown.
fn front_matter(text: &str) -> Option<(Block<'_>, usize)> {
    let mut lines = lines(text);
    let opening = lines.next()?;
    let fence = opening.trim_end();
    let info = match fence {
        "---" => "yaml",
        "+++" => "toml",
        _ => return None,
    };
    let start = opening.len();
    let mut end = start;
    let mut keyed = false;
    for line in lines {
        if line.trim_end() == fence {
            let body = end + line.len();
            let range = ByteRange::from_range(0..body).ok()?;
            let mut code = Cow::Borrowed(&text[start..end]);
            // As the parser reads it in other code.
            if code.contains('\0') {
                code = Cow::Owned(code.replace('\0', "\u{fffd}"));
            }
            let block = Block::CodeBlock {
                range,
                info: Some(Cow::Borrowed(info)),
                written: None,
                closed: true,
                text: code,
            };
            return keyed.then_some((block, body));
        }
        // A blank first line makes the opening fence a thematic break.
        if end == start && line.trim().is_empty() {
            return None;
        }
        if !keyed && !line.trim().is_empty() && !line.starts_with('#') {
            if !sets_a_key(line, info) {
                return None;
            }
            keyed = true;
        }
        end += line.len();
    }
    None
}

/// Whether `line` opens a YAML mapping (`key:`) or a TOML one (`key =` or `[table]`).
fn sets_a_key(line: &str, language: &str) -> bool {
    let line = line.trim_end();
    if language == "toml" {
        return line.starts_with('[') || line.contains('=');
    }
    line.split_once(':').is_some_and(|(key, value)| {
        !key.is_empty() && !key.contains(' ') && (value.is_empty() || value.starts_with(' '))
    })
}

/// The lines of `text` with their endings, whether CRLF, LF or a lone CR.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = match rest.find(['\r', '\n']) {
            Some(at) if rest[at..].starts_with("\r\n") => at + 2,
            Some(at) => at + 1,
            None => rest.len(),
        };
        let (line, tail) = rest.split_at(end);
        rest = tail;
        Some(line)
    })
}

/// Parse options: the GFM pieces the viewer renders.
fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Concatenates the plain text of inlines, for image alt text and code-block content.
fn flatten_text<'a>(inlines: &[Inline<'a>]) -> Cow<'a, str> {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Html(text) | Inline::Code(text) => out.push_str(text),
            Inline::Emphasis { inlines }
            | Inline::Strong { inlines }
            | Inline::Strikethrough { inlines }
            | Inline::Link { inlines, .. } => {
                out.push_str(&flatten_text(inlines));
            }
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::Math { source, .. } => out.push_str(&source.replace('\n', " ")),
        }
    }
    if out.is_empty() {
        Cow::Borrowed("")
    } else {
        Cow::Owned(out)
    }
}

/// Whether the fenced block `source` ends with a closing fence. Its code ends at byte `code_end`, if it has any.
fn is_closed(source: &str, code_end: Option<usize>) -> bool {
    let trimmed = source.trim_end_matches([' ', '\t', '\r', '\n']);
    let last = trimmed.rfind(['\r', '\n']).map(|at| at + 1);
    // Code can end with fence characters too, but the line of a closing fence is never code.
    last.is_some_and(|last| code_end.is_none_or(|end| end <= last)) && trimmed.ends_with(['`', '~'])
}

#[cfg(test)]
mod tests;
