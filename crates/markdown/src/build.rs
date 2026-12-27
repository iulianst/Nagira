//! Builds the block tree from the parser's events, one open frame at a time.

use std::borrow::Cow;

use nagira_core::ByteRange;
use rune_markdown::{Alignment, CodeBlockKind, LinkType, Tag, TagEnd};

use crate::fenced_text::after_fence;
use crate::{Block, Inline, ListItem, Task, flatten_text, is_closed};

/// One open frame of the block stack while walking the events.
pub(crate) enum Frame<'a> {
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
        kind: OpenInline,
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
        /// The box of a list item that is a task.
        task: Option<Task>,
    },
    /// A GFM table collecting rows.
    Table(TableState<'a>),
}

/// What an open leaf becomes.
pub(crate) enum LeafKind<'a> {
    /// Heading with its level.
    Heading(u8),
    /// Paragraph.
    Paragraph,
    /// Fenced or indented code block, or HTML.
    Code {
        /// The info string, when fenced, or `html`.
        info: Option<Cow<'a, str>>,
        /// Whether it is fenced.
        is_fenced: bool,
        /// Where its code ends so far, in the parsed text.
        code_end: Option<u32>,
    },
    /// Table cell.
    Cell,
}

/// What an open inline becomes.
pub(crate) enum OpenInline {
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
pub(crate) enum ContainerKind {
    /// Block quote.
    Quote,
    /// List with its start number.
    List(Option<u64>),
    /// List item.
    Item,
}

/// Rows collected while a table is open.
pub(crate) struct TableState<'a> {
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

pub(crate) fn start<'a>(tag: Tag<'a>, range: ByteRange, stack: &mut Vec<Frame<'a>>) {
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
            kind: LeafKind::Code {
                is_fenced: matches!(kind, CodeBlockKind::Fenced(_)),
                info: info_of(kind),
                code_end: None,
            },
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
            task: None,
        }),
        Tag::List(ordered) => stack.push(Frame::Container {
            kind: ContainerKind::List(ordered),
            blocks: Vec::new(),
            items: Vec::new(),
            loose: Vec::new(),
            loose_range: None,
            range,
            task: None,
        }),
        Tag::Item => stack.push(Frame::Container {
            kind: ContainerKind::Item,
            blocks: Vec::new(),
            items: Vec::new(),
            loose: Vec::new(),
            loose_range: None,
            range,
            task: None,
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
            kind: LeafKind::Code {
                info: Some(Cow::Borrowed("html")),
                is_fenced: false,
                code_end: None,
            },
            inlines: Vec::new(),
            range,
        }),
        Tag::TableCell => stack.push(Frame::Leaf {
            kind: LeafKind::Cell,
            inlines: Vec::new(),
            range,
        }),
        Tag::Emphasis => stack.push(Frame::InlineOpen {
            kind: OpenInline::Emphasis,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Strong => stack.push(Frame::InlineOpen {
            kind: OpenInline::Strong,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Strikethrough => stack.push(Frame::InlineOpen {
            kind: OpenInline::Strikethrough,
            payload: None,
            inlines: Vec::new(),
        }),
        Tag::Link {
            link_type,
            dest_url,
            ..
        } => stack.push(Frame::InlineOpen {
            kind: OpenInline::Link,
            payload: Some(link_address(link_type, dest_url)),
            inlines: Vec::new(),
        }),
        Tag::Image { dest_url, .. } => stack.push(Frame::InlineOpen {
            kind: OpenInline::Image,
            payload: Some(dest_url),
            inlines: Vec::new(),
        }),
    }
}

/// The address of a link. The parser gives that of `<a@b.c>` as it is written.
fn link_address(link_type: LinkType, dest: Cow<'_, str>) -> Cow<'_, str> {
    match link_type {
        LinkType::Email => format!("mailto:{dest}").into(),
        _ => dest,
    }
}

fn info_of(kind: CodeBlockKind<'_>) -> Option<Cow<'_, str>> {
    match kind {
        CodeBlockKind::Indented => None,
        CodeBlockKind::Fenced(info) => Some(info),
    }
}

/// Closes what `end` ends. `source` is the parsed text.
pub(crate) fn end<'a>(
    end: TagEnd,
    range: ByteRange,
    source: &'a str,
    stack: &mut Vec<Frame<'a>>,
    root: &mut Vec<Block<'a>>,
) {
    match end {
        TagEnd::Paragraph
        | TagEnd::Heading(_)
        | TagEnd::CodeBlock
        | TagEnd::HtmlBlock
        | TagEnd::TableCell => {
            end_leaf(source, stack, root);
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
fn end_leaf<'a>(source: &'a str, stack: &mut Vec<Frame<'a>>, root: &mut Vec<Block<'a>>) {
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
        LeafKind::Code {
            info,
            is_fenced,
            code_end,
        } => {
            let (start, end) = (range.start as usize, range.end as usize);
            let after = if is_fenced {
                after_fence(source, start, end)
            } else {
                None
            };
            let written =
                after.and_then(|after| source.get(after.start as usize..after.end as usize));
            let source = source.get(start..end);
            let code_end = code_end.map(|end| end.saturating_sub(range.start) as usize);
            // The code content arrives as Text events while the leaf is open; the block range
            // keys the whole fenced source (fences included).
            let block = Block::CodeBlock {
                range,
                info,
                written,
                closed: is_fenced && source.is_some_and(|source| is_closed(source, code_end)),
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
        OpenInline::Emphasis => Inline::Emphasis { inlines },
        OpenInline::Strong => Inline::Strong { inlines },
        OpenInline::Strikethrough => Inline::Strikethrough { inlines },
        OpenInline::Link => Inline::Link {
            dest: payload.unwrap_or_default(),
            inlines,
        },
        OpenInline::Image => Inline::Image {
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
        task,
        ..
    }) = stack.pop()
    else {
        return;
    };
    flush_loose(&mut blocks, loose, loose_range);
    push_item(
        ListItem {
            range,
            task,
            blocks,
        },
        stack,
        root,
    );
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

/// Records that the item being built is a task.
pub(crate) fn mark_task(found: Task, stack: &mut [Frame<'_>]) {
    // A loose item's marker comes inside its first paragraph.
    let item = stack.iter_mut().rev().find_map(|frame| match frame {
        Frame::Container {
            kind: ContainerKind::Item,
            task,
            ..
        } => Some(task),
        _ => None,
    });
    if let Some(task) = item {
        *task = Some(found);
    }
}

/// Moves a finished block into the open container, or the root when nothing is open.
pub(crate) fn push_block<'a>(
    block: Block<'a>,
    stack: &mut Vec<Frame<'a>>,
    root: &mut Vec<Block<'a>>,
) {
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
pub(crate) fn push_text<'a>(
    text: std::borrow::Cow<'a, str>,
    range: ByteRange,
    stack: &mut Vec<Frame<'a>>,
) {
    match stack.last_mut() {
        Some(Frame::Leaf { kind, inlines, .. }) => {
            if let LeafKind::Code { code_end, .. } = kind {
                *code_end = Some(range.end);
            }
            inlines.push(Inline::Text(text));
        }
        Some(Frame::InlineOpen { inlines, .. }) => inlines.push(Inline::Text(text)),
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
pub(crate) fn push_inline<'a>(inline: Inline<'a>, range: ByteRange, stack: &mut Vec<Frame<'a>>) {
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
