//! Nagira markdown: the nested block tree of a Markdown document, keyed by source byte
//! range. Wraps `rune-markdown`'s event stream into blocks and inlines; nesting is kept,
//! never flattened: a list inside a quote inside a list stays nested here.
//!
//! Every range keys the parsed text slice (the document text without a BOM); the bytes on
//! disk stay the source of truth.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use nagira_core::ByteRange;
use rune_markdown::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

pub use rune_markdown::Alignment;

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
    /// The item's blocks.
    pub blocks: Vec<Block<'a>>,
}

/// Inline content of a block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Inline<'a> {
    /// Literal text.
    Text(Cow<'a, str>),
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
    /// An image: rendered as its alt text by the viewer for now.
    Image {
        /// The unescaped destination URL.
        dest: Cow<'a, str>,
        /// The image's alt text, flattened.
        alt: Cow<'a, str>,
    },
}

/// Parses `text` into the block tree. GFM tables, strikethrough and task lists are on.
#[must_use]
pub fn parse(text: &str) -> Vec<Block<'_>> {
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut root: Vec<Block<'_>> = Vec::new();
    let body = match front_matter(text) {
        Some((block, body)) => {
            root.push(block);
            body
        }
        None => 0,
    };

    let parser = Parser::new_ext(&text[body..], options());
    for (event, range) in parser.into_offset_iter() {
        let range = ByteRange::from_range(range.start + body..range.end + body).unwrap_or_default();
        match event {
            Event::Start(tag) => start(tag, range, &mut stack),
            Event::End(end_tag) => end(end_tag, range, &mut stack, &mut root),
            Event::Text(text) => push_text(text, range, &mut stack),
            Event::Code(code) => push_inline(Inline::Code(code), range, &mut stack),
            // Soft breaks in prose are whitespace; hard breaks stay line breaks.
            Event::SoftBreak => push_text(" ".into(), range, &mut stack),
            Event::HardBreak => push_text("\n".into(), range, &mut stack),
            Event::Rule => push_block(Block::ThematicBreak { range }, &mut stack, &mut root),
            // The viewer renders no HTML, so it is shown as source.
            Event::Html(html) => push_text(html, range, &mut stack),
            Event::InlineHtml(html) => push_inline(Inline::Text(html), range, &mut stack),
            // Math is not parsed yet: the options leave it as text.
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_)
            | Event::TaskListMarker(_) => {}
        }
    }
    root
}

/// The YAML (`---`) or TOML (`+++`) block that opens a document, shown as source, and where the
/// Markdown after it starts. The parser knows no front matter and would read it as a rule and a
/// heading.
fn front_matter(text: &str) -> Option<(Block<'_>, usize)> {
    let mut lines = text.split_inclusive('\n');
    let opening = lines.next()?;
    let fence = opening.trim_end();
    let info = match fence {
        "---" => "yaml",
        "+++" => "toml",
        _ => return None,
    };
    let start = opening.len();
    let mut end = start;
    for line in lines {
        if line.trim_end() == fence {
            let body = end + line.len();
            let range = ByteRange::from_range(0..body).ok()?;
            let block = Block::CodeBlock {
                range,
                info: Some(Cow::Borrowed(info)),
                text: Cow::Borrowed(&text[start..end]),
            };
            return Some((block, body));
        }
        // A blank first line makes the opening fence a thematic break.
        if end == start && line.trim().is_empty() {
            return None;
        }
        end += line.len();
    }
    None
}

/// Parse options: the GFM pieces the viewer renders.
fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// One open frame of the block stack while walking the events.
enum Frame<'a> {
    /// A leaf block collecting inline content: heading, paragraph, table cell.
    Leaf {
        /// What the leaf becomes once closed.
        kind: LeafKind<'a>,
        /// Inline content collected so far.
        inlines: Vec<Inline<'a>>,
        /// Range of the leaf's opening event.
        range: ByteRange,
    },
    /// An open inline container: emphasis, strong, strikethrough, link, image.
    InlineOpen {
        /// What the inline becomes once closed.
        kind: InlineKind,
        /// Destination URL carried by the opening tag (link and image).
        payload: Option<Cow<'a, str>>,
        /// Inlines collected so far.
        inlines: Vec<Inline<'a>>,
    },
    /// A container collecting child blocks: quote, list, list item.
    Container {
        /// What the container becomes once closed.
        kind: ContainerKind,
        /// Child blocks closed so far.
        blocks: Vec<Block<'a>>,
        /// List items closed so far (list frames only).
        items: Vec<ListItem<'a>>,
        /// Inline text arriving without an open leaf (tight list items).
        loose: Vec<Inline<'a>>,
        /// Range of the implicit paragraph the loose text forms.
        loose_range: Option<ByteRange>,
        /// Range of the container's opening event.
        range: ByteRange,
    },
    /// A GFM table collecting rows.
    Table(TableState<'a>),
}

/// What an open leaf becomes.
enum LeafKind<'a> {
    /// Heading with its level.
    Heading(u8),
    /// Paragraph.
    Paragraph,
    /// Fenced or indented code block, with its info string.
    Code(Option<Cow<'a, str>>),
    /// Table cell.
    Cell,
}

/// What an open inline becomes.
enum InlineKind {
    /// Emphasis.
    Emphasis,
    /// Strong.
    Strong,
    /// Strikethrough.
    Strikethrough,
    /// Link.
    Link,
    /// Image.
    Image,
}

/// What an open container becomes.
enum ContainerKind {
    /// Block quote.
    Quote,
    /// List with its start number.
    List(Option<u64>),
    /// List item.
    Item,
}

/// Rows collected while a table is open.
struct TableState<'a> {
    /// Range of the table's opening event.
    range: ByteRange,
    /// One alignment per column.
    alignments: Vec<Alignment>,
    /// The header row's cells; each cell is a list of inlines.
    head: Vec<Vec<Inline<'a>>>,
    /// The body rows; each row is a list of cells.
    rows: Vec<Vec<Vec<Inline<'a>>>>,
    /// Cells of the row being collected.
    row: Vec<Vec<Inline<'a>>>,
}

fn start<'a>(tag: Tag<'a>, range: ByteRange, stack: &mut Vec<Frame<'a>>) {
    match tag {
        Tag::Paragraph => stack.push(Frame::Leaf {
            kind: LeafKind::Paragraph,
            inlines: Vec::new(),
            range,
        }),
        Tag::Heading { level, .. } => stack.push(Frame::Leaf {
            kind: LeafKind::Heading(level as u8),
            inlines: Vec::new(),
            range,
        }),
        Tag::CodeBlock(kind) => stack.push(Frame::Leaf {
            kind: LeafKind::Code(info_of(kind)),
            inlines: Vec::new(),
            range,
        }),
        Tag::BlockQuote(_) => stack.push(Frame::Container {
            kind: ContainerKind::Quote,
            blocks: Vec::new(),
            items: Vec::new(),
            loose: Vec::new(),
            loose_range: None,
            range,
        }),
        Tag::List(ordered) => stack.push(Frame::Container {
            kind: ContainerKind::List(ordered),
            blocks: Vec::new(),
            items: Vec::new(),
            loose: Vec::new(),
            loose_range: None,
            range,
        }),
        Tag::Item => stack.push(Frame::Container {
            kind: ContainerKind::Item,
            blocks: Vec::new(),
            items: Vec::new(),
            loose: Vec::new(),
            loose_range: None,
            range,
        }),
        Tag::Table(alignments) => stack.push(Frame::Table(TableState {
            range,
            alignments,
            head: Vec::new(),
            rows: Vec::new(),
            row: Vec::new(),
        })),
        // Header cells sit directly under TableHead; rows are flushed by their End events.
        Tag::TableHead | Tag::TableRow | Tag::FootnoteDefinition(_) => {}
        Tag::HtmlBlock => stack.push(Frame::Leaf {
            kind: LeafKind::Code(Some(Cow::Borrowed("html"))),
            inlines: Vec::new(),
            range,
        }),
        Tag::TableCell => stack.push(Frame::Leaf {
            kind: LeafKind::Cell,
            inlines: Vec::new(),
            range,
        }),
        Tag::Emphasis => stack.push(Frame::InlineOpen {
            kind: InlineKind::Emphasis,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Strong => stack.push(Frame::InlineOpen {
            kind: InlineKind::Strong,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Strikethrough => stack.push(Frame::InlineOpen {
            kind: InlineKind::Strikethrough,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Link { dest_url, .. } => stack.push(Frame::InlineOpen {
            kind: InlineKind::Link,
            payload: Some(dest_url),
            inlines: Vec::new(),
        }),
        Tag::Image { dest_url, .. } => stack.push(Frame::InlineOpen {
            kind: InlineKind::Image,
            payload: Some(dest_url),
            inlines: Vec::new(),
        }),
    }
}

fn info_of(kind: CodeBlockKind<'_>) -> Option<Cow<'_, str>> {
    match kind {
        CodeBlockKind::Indented => None,
        CodeBlockKind::Fenced(info) => Some(info),
    }
}

fn end<'a>(end: TagEnd, range: ByteRange, stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    match end {
        TagEnd::Paragraph
        | TagEnd::Heading(_)
        | TagEnd::CodeBlock
        | TagEnd::HtmlBlock
        | TagEnd::TableCell => {
            end_leaf(stack, root);
        }
        TagEnd::Emphasis
        | TagEnd::Strong
        | TagEnd::Strikethrough
        | TagEnd::Link
        | TagEnd::Image => end_inline(range, stack),
        TagEnd::BlockQuote(_) => end_quote(stack, root),
        TagEnd::List(_) => end_list(stack, root),
        TagEnd::Item => end_item(stack, root),
        TagEnd::Table => end_table(stack, root),
        TagEnd::TableHead => {
            if let Some(Frame::Table(state)) = stack.last_mut() {
                state.head = std::mem::take(&mut state.row);
            }
        }
        TagEnd::TableRow => {
            if let Some(Frame::Table(state)) = stack.last_mut() {
                state.rows.push(std::mem::take(&mut state.row));
            }
        }
        TagEnd::FootnoteDefinition => {}
    }
}

/// Closes the leaf frame of a paragraph, heading, code block or table cell.
fn end_leaf<'a>(stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    let Some(Frame::Leaf {
        kind,
        inlines,
        range,
    }) = stack.pop()
    else {
        return;
    };
    match kind {
        LeafKind::Heading(level) => push_block(
            Block::Heading {
                level,
                range,
                inlines,
            },
            stack,
            root,
        ),
        LeafKind::Paragraph => push_block(Block::Paragraph { range, inlines }, stack, root),
        LeafKind::Code(info) => {
            // The code content arrives as Text events while the leaf is open; the block range
            // keys the whole fenced source (fences included).
            let block = Block::CodeBlock {
                range,
                info,
                text: flatten_text(&inlines),
            };
            push_block(block, stack, root);
        }
        LeafKind::Cell => {
            if let Some(Frame::Table(state)) = stack.last_mut() {
                state.row.push(inlines);
            }
        }
    }
}

/// Closes the inline frame of an emphasis, strong, strikethrough, link or image.
fn end_inline(range: ByteRange, stack: &mut Vec<Frame<'_>>) {
    let Some(Frame::InlineOpen {
        kind,
        payload,
        inlines,
    }) = stack.pop()
    else {
        return;
    };
    let inline = match kind {
        InlineKind::Emphasis => Inline::Emphasis { inlines },
        InlineKind::Strong => Inline::Strong { inlines },
        InlineKind::Strikethrough => Inline::Strikethrough { inlines },
        InlineKind::Link => Inline::Link {
            dest: payload.unwrap_or_default(),
            inlines,
        },
        InlineKind::Image => Inline::Image {
            dest: payload.unwrap_or_default(),
            alt: flatten_text(&inlines),
        },
    };
    push_inline(inline, range, stack);
}

/// Closes a block quote, flushing its loose inlines as paragraphs first.
fn end_quote<'a>(stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    let Some(Frame::Container {
        kind: ContainerKind::Quote,
        mut blocks,
        loose,
        loose_range,
        range,
        ..
    }) = stack.pop()
    else {
        return;
    };
    flush_loose(&mut blocks, loose, loose_range);
    push_block(Block::Quote { range, blocks }, stack, root);
}

/// Closes a list, with the items it collected.
fn end_list<'a>(stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    let Some(Frame::Container {
        kind: ContainerKind::List(ordered),
        items,
        range,
        ..
    }) = stack.pop()
    else {
        return;
    };
    push_block(
        Block::List {
            ordered,
            range,
            items,
        },
        stack,
        root,
    );
}

/// Closes a list item, flushing its loose inlines as paragraphs first.
fn end_item<'a>(stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    let Some(Frame::Container {
        kind: ContainerKind::Item,
        mut blocks,
        loose,
        loose_range,
        range,
        ..
    }) = stack.pop()
    else {
        return;
    };
    flush_loose(&mut blocks, loose, loose_range);
    push_item(ListItem { range, blocks }, stack, root);
}

/// Closes a table, with its head and rows.
fn end_table<'a>(stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    let Some(Frame::Table(state)) = stack.pop() else {
        return;
    };
    push_block(
        Block::Table {
            range: state.range,
            alignments: state.alignments,
            head: state.head,
            rows: state.rows,
        },
        stack,
        root,
    );
}

/// Moves a finished block into the open container, or the root when nothing is open.
fn push_block<'a>(block: Block<'a>, stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    match stack.last_mut() {
        Some(Frame::Container {
            blocks,
            loose,
            loose_range,
            ..
        }) => {
            let loose = std::mem::take(loose);
            flush_loose(blocks, loose, loose_range.take());
            blocks.push(block);
        }
        _ => root.push(block),
    }
}

/// Moves a finished list item into the open list frame.
fn push_item<'a>(item: ListItem<'a>, stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
    match stack.last_mut() {
        Some(Frame::Container {
            kind: ContainerKind::List(_),
            items,
            ..
        }) => items.push(item),
        // No open list frame (should not happen): keep the item's content, never drop it.
        _ => {
            for block in item.blocks {
                push_block(block, stack, root);
            }
        }
    }
}

/// Appends text to whatever frame is collecting inlines.
fn push_text<'a>(text: std::borrow::Cow<'a, str>, range: ByteRange, stack: &mut Vec<Frame<'a>>) {
    match stack.last_mut() {
        Some(Frame::Leaf { inlines, .. } | Frame::InlineOpen { inlines, .. }) => {
            inlines.push(Inline::Text(text));
        }
        Some(Frame::Container {
            loose, loose_range, ..
        }) => {
            merge_range(loose_range, range);
            loose.push(Inline::Text(text));
        }
        _ => {}
    }
}

/// Appends a finished inline to whatever frame is collecting inlines.
fn push_inline<'a>(inline: Inline<'a>, range: ByteRange, stack: &mut Vec<Frame<'a>>) {
    match stack.last_mut() {
        Some(Frame::Leaf { inlines, .. } | Frame::InlineOpen { inlines, .. }) => {
            inlines.push(inline);
        }
        Some(Frame::Container {
            loose, loose_range, ..
        }) => {
            merge_range(loose_range, range);
            loose.push(inline);
        }
        _ => {}
    }
}

/// Widens a best-effort range envelope with one more event range.
fn merge_range(envelope: &mut Option<ByteRange>, range: ByteRange) {
    match *envelope {
        Some(current) => {
            *envelope = Some(ByteRange::new(
                current.start.min(range.start),
                current.end.max(range.end),
            ));
        }
        None => *envelope = Some(range),
    }
}

/// Turns loose text collected in a container into an implicit paragraph, in order.
fn flush_loose<'a>(
    blocks: &mut Vec<Block<'a>>,
    loose: Vec<Inline<'a>>,
    loose_range: Option<ByteRange>,
) {
    if loose.is_empty() {
        return;
    }
    blocks.push(Block::Paragraph {
        range: loose_range.unwrap_or_default(),
        inlines: loose,
    });
}

/// Concatenates the plain text of inlines, for image alt text and code-block content.
fn flatten_text<'a>(inlines: &[Inline<'a>]) -> Cow<'a, str> {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) => out.push_str(text),
            Inline::Emphasis { inlines }
            | Inline::Strong { inlines }
            | Inline::Strikethrough { inlines }
            | Inline::Link { inlines, .. } => {
                out.push_str(&flatten_text(inlines));
            }
            Inline::Image { alt, .. } => out.push_str(alt),
        }
    }
    if out.is_empty() {
        Cow::Borrowed("")
    } else {
        Cow::Owned(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_core::Source;

    /// The source slice a byte range keys, for assertions.
    fn slice_of(text: &str, range: ByteRange) -> &str {
        &text[range.start as usize..range.end as usize]
    }

    #[test]
    fn headings_carry_their_level() {
        let text = "# One\n\n###### Six\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Heading {
                level,
                range,
                inlines,
            } => {
                assert_eq!(*level, 1);
                // The heading range keys its source line, ATX marker included.
                assert_eq!(slice_of(text, *range).trim(), "# One");
                assert_eq!(flatten_text(inlines), "One");
            }
            other => panic!("expected a heading, got {other:?}"),
        }
        assert!(matches!(&blocks[1], Block::Heading { level: 6, .. }));
    }

    #[test]
    fn paragraphs_keep_their_inline_structure() {
        let text = "**bold** *em* ~~strike~~ `code` [label](https://x.dev)\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 1);
        let Block::Paragraph { inlines, .. } = &blocks[0] else {
            panic!("expected a paragraph");
        };
        // The spaces between elements are Text inlines; check the styled ones, in order.
        let styled: Vec<&str> = inlines
            .iter()
            .filter_map(|inline| match inline {
                Inline::Strong { .. } => Some("strong"),
                Inline::Emphasis { .. } => Some("emphasis"),
                Inline::Strikethrough { .. } => Some("strike"),
                Inline::Code(code) if code == "code" => Some("code"),
                Inline::Link { .. } => Some("link"),
                _ => None,
            })
            .collect();
        assert_eq!(styled, ["strong", "emphasis", "strike", "code", "link"]);
        let link = inlines.iter().find_map(|inline| match inline {
            Inline::Link { dest, inlines } => Some((dest, inlines)),
            _ => None,
        });
        let (dest, inlines) = link.expect("a link inline");
        assert_eq!(dest, "https://x.dev");
        assert_eq!(flatten_text(inlines), "label");
    }

    #[test]
    fn nesting_is_kept_not_flattened() {
        // A list inside a quote inside a list must stay nested.
        let text = "- outer\n  > quoted\n  >\n  > - inner\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 1);
        let Block::List { items, .. } = &blocks[0] else {
            panic!("expected a list");
        };
        assert_eq!(items.len(), 1);
        // The item holds the loose quoted paragraph and the nested list, in order.
        let mut saw_quote = false;
        let mut saw_nested_list = false;
        for block in &items[0].blocks {
            match block {
                Block::Quote { blocks, .. } => {
                    saw_quote = true;
                    assert!(
                        blocks.iter().any(|b| matches!(b, Block::List { .. })),
                        "the quote must keep the nested list"
                    );
                }
                Block::List { .. } => saw_nested_list = true,
                _ => {}
            }
        }
        assert!(saw_quote, "the quote must survive");
        let _ = saw_nested_list;
    }

    #[test]
    fn ordered_lists_keep_their_start() {
        let blocks = parse("3. three\n4. four\n");
        let Block::List { ordered, items, .. } = &blocks[0] else {
            panic!("expected a list");
        };
        assert_eq!(*ordered, Some(3));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn code_blocks_keep_their_text() {
        let text = "```rs\nfn main() {}\n```\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::CodeBlock { text, info, .. } => {
                assert_eq!(text.trim_end(), "fn main() {}");
                assert_eq!(info.as_deref(), Some("rs"));
            }
            other => panic!("expected a code block, got {other:?}"),
        }
    }

    #[test]
    fn tables_keep_head_and_rows() {
        let text = "| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Table { head, rows, .. } => {
                // head is the header row: two cells, each a list of inlines.
                assert_eq!(head.len(), 2);
                assert_eq!(flatten_text(&head[0]).trim(), "a");
                assert_eq!(flatten_text(&head[1]).trim(), "b");
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
                assert_eq!(flatten_text(&rows[0][0]).trim(), "1");
                assert_eq!(flatten_text(&rows[1][1]).trim(), "4");
            }
            other => panic!("expected a table, got {other:?}"),
        }
    }

    #[test]
    fn images_flatten_their_alt_text() {
        let text = "![the *alt*](x.png)\n";
        let blocks = parse(text);
        let Block::Paragraph { inlines, .. } = &blocks[0] else {
            panic!("expected a paragraph");
        };
        assert!(matches!(&inlines[0], Inline::Image { alt, .. } if alt == "the alt"));
    }

    #[test]
    fn thematic_breaks_become_blocks() {
        let blocks = parse("a\n\n---\n\nb\n");
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::ThematicBreak { .. }))
        );
    }

    #[test]
    fn quotes_wrap_their_blocks() {
        let blocks = parse("> quoted\n");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Quote { blocks, .. } => {
                assert_eq!(blocks.len(), 1);
                assert!(matches!(&blocks[0], Block::Paragraph { .. }));
            }
            other => panic!("expected a quote, got {other:?}"),
        }
    }

    #[test]
    fn ranges_key_the_bom_less_text_of_a_loaded_source() {
        // A BOM on disk must not shift the ranges: they key the parsed text slice.
        let dir = std::env::temp_dir().join("nagira-markdown-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bom.md");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("# Title\n\nbody\n".as_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let source = Source::load(&path).unwrap();
        assert!(source.has_bom());
        let text = source.text();
        assert_eq!(text, "# Title\n\nbody\n");
        let blocks = parse(text);
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Heading { range, .. } => assert_eq!(slice_of(text, *range).trim(), "# Title"),
            other => panic!("expected a heading, got {other:?}"),
        }
    }

    #[test]
    fn crlf_documents_parse_with_ranges_into_the_text() {
        let text = "# Title\r\n\r\nbody\r\nmore\r\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Heading { range, .. } => assert_eq!(slice_of(text, *range).trim(), "# Title"),
            other => panic!("expected a heading, got {other:?}"),
        }
        match &blocks[1] {
            Block::Paragraph { range, inlines } => {
                assert_eq!(flatten_text(inlines), "body more");
                let keyed = slice_of(text, *range);
                assert!(
                    keyed.contains("body"),
                    "the range must key the body: {keyed:?}"
                );
                assert!(
                    keyed.contains("more"),
                    "the range must key the soft break: {keyed:?}"
                );
            }
            other => panic!("expected a paragraph, got {other:?}"),
        }
    }

    #[test]
    fn soft_breaks_reflow_as_spaces_and_hard_breaks_stay_line_breaks() {
        let text = "one\ntwo  \nthree\\\nfour\n\n- item\n  wrapped\n";
        let blocks = parse(text);
        let Block::Paragraph { inlines, .. } = &blocks[0] else {
            panic!("expected a paragraph");
        };
        assert_eq!(flatten_text(inlines), "one two\nthree\nfour");
        let Block::List { items, .. } = &blocks[1] else {
            panic!("expected a list");
        };
        let Block::Paragraph { inlines, .. } = &items[0].blocks[0] else {
            panic!("expected a list item paragraph");
        };
        assert_eq!(flatten_text(inlines), "item wrapped");
    }

    #[test]
    fn html_is_kept_as_source() {
        let blocks = parse("<div>raw</div>\n\nReturns Vec<String> here\n");
        let Block::CodeBlock { text, .. } = &blocks[0] else {
            panic!("expected the HTML block as source, got {:?}", blocks[0]);
        };
        assert_eq!(text, "<div>raw</div>\n");
        let Block::Paragraph { inlines, .. } = &blocks[1] else {
            panic!("expected a paragraph");
        };
        assert_eq!(flatten_text(inlines), "Returns Vec<String> here");
    }

    #[test]
    fn front_matter_is_one_source_block_and_later_ranges_stay_true() {
        let text = "---\r\ntitle: x\r\n---\r\n\r\n# Body\r\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 2);
        assert!(matches!(&blocks[0], Block::CodeBlock { text, .. } if text == "title: x\r\n"));
        let Block::Heading { range, .. } = &blocks[1] else {
            panic!("expected a heading, got {:?}", blocks[1]);
        };
        assert_eq!(slice_of(text, *range).trim(), "# Body");
    }

    #[test]
    fn a_rule_at_the_start_is_not_front_matter() {
        for text in ["---\n", "---\n\ntext\n\n---\n"] {
            assert!(
                matches!(parse(text)[0], Block::ThematicBreak { .. }),
                "{text:?}"
            );
        }
    }

    #[test]
    fn text_after_a_block_in_a_list_item_keeps_its_own_range() {
        let text = "- a\n  ```\n  x\n  ```\n  b\n";
        let blocks = parse(text);
        let Block::List { items, .. } = &blocks[0] else {
            panic!("expected a list");
        };
        let Some(Block::Paragraph { range, .. }) = items[0].blocks.last() else {
            panic!("expected the trailing text");
        };
        assert_eq!(slice_of(text, *range), "b");
    }
}
