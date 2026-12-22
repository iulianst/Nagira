//! The page: a windowed column of blocks in which only the block with the caret is writable.

use std::ops::Range;

use live_preview_spike::add_widgets;
use rune::tok::{self, Theme};
use rune::{
    Cx, El, ScrollPos, ScrollSpec, SelectionChange, TextStyle, Tx, col, edit_access_opt, el,
    text_input,
};
use rune_markdown::{Event, Options, Parser};

use crate::wrapped::Wrapped;

/// The key of the scroll viewport.
pub const PAGE_KEY: &str = "page";
const PAGE_PAD: f32 = 24.0;
/// The space between blocks, in points.
const GAP: f32 = 12.0;
/// A block's estimated height is its line count times this, in points.
const LINE_HEIGHT: f32 = 24.0;
/// Blocks mounted beyond each edge of the viewport, in viewport heights.
const OVERSCAN: f32 = 1.0;
/// The viewport height before the first scroll reports the real one.
const INITIAL_VIEWPORT_H: f32 = 700.0;

/// How the blocks without the caret are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Others {
    Writable,
    ReadOnly,
    /// Read-only, and Rune can select across them.
    Selectable,
}

#[derive(Clone)]
pub struct Block {
    pub id: u64,
    pub text: Wrapped,
}

/// A place in the document: a block, and a byte in its source.
pub type Place = (u64, usize);

#[derive(Clone)]
pub struct Page {
    pub blocks: Vec<Block>,
    pub active: Option<u64>,
    /// A selection over several blocks, in document order. One end is in the active block.
    pub held: Option<(Place, Place)>,
    pub others: Others,
    /// The document's text as it was when [`Page::commit_by_blur`] was done, as a save would see it.
    pub committed: Option<String>,
    /// The block that gets focus back once its composition is written.
    returning: Option<u64>,
    next_id: u64,
    scroll_y: f32,
    viewport_h: f32,
}

impl Page {
    #[must_use]
    pub fn new(source: &str, others: Others) -> Self {
        let mut page = Self {
            blocks: Vec::new(),
            active: None,
            held: None,
            others,
            committed: None,
            returning: None,
            next_id: 0,
            scroll_y: 0.0,
            viewport_h: INITIAL_VIEWPORT_H,
        };
        let mut bounds = vec![0];
        bounds.extend(block_starts(source).into_iter().filter(|&at| at > 0));
        bounds.push(source.len());
        for pair in bounds.windows(2) {
            page.insert(page.blocks.len(), &source[pair[0]..pair[1]]);
        }
        page
    }

    #[must_use]
    pub fn source(&self) -> String {
        self.blocks.iter().map(|b| b.text.source()).collect()
    }

    #[must_use]
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.blocks.iter().position(|b| b.id == id)
    }

    pub fn block_mut(&mut self, id: u64) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|b| b.id == id)
    }

    /// Adds a block from code. The other blocks keep their ids, and so their fields.
    pub fn insert(&mut self, index: usize, source: &str) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let text = Wrapped::new(source);
        self.blocks.insert(index, Block { id, text });
        id
    }

    /// Ends an open composition from code by writing it into the active field's model.
    pub fn commit(&mut self) -> bool {
        let Some(block) = self.active.and_then(|id| self.block_mut(id)) else {
            return false;
        };
        let finished = block.text.edit.finish_composition();
        block.text.sync();
        finished
    }

    /// Ends an open composition from code by taking focus off the field, which writes the text and
    /// resets the platform's input method. [`Page::commit`] does not reset it. The field gets focus
    /// back when it reports that it lost it, and `committed` then holds the document's text.
    pub fn commit_by_blur(&mut self, tx: &mut Tx) {
        self.committed = None;
        self.returning = self.active;
        tx.blur();
    }

    /// Deletes the held selection. What is left of its two end blocks becomes the active block,
    /// which keeps its id and its field.
    pub fn delete_held(&mut self) {
        let Some(((from, start), (to, end))) = self.held.take() else {
            return;
        };
        let (Some(first), Some(last)) = (self.index_of(from), self.index_of(to)) else {
            return;
        };
        if first == last {
            return;
        }
        let head = self.blocks[first].text.source()[..start].to_owned();
        let tail = self.blocks[last].text.source()[end..].to_owned();
        let keeps_first = self.active == Some(from);
        let kept = if keeps_first { first } else { last };
        let text = &mut self.blocks[kept].text;
        if keeps_first {
            text.replace(start..text.source().len(), &tail, true);
        } else {
            text.replace(0..end, &head, true);
        }
        let mut index = 0;
        self.blocks.retain(|_| {
            let keep = index == kept || !(first..=last).contains(&index);
            index += 1;
            keep
        });
    }

    fn activate(&mut self, id: u64) {
        if self.active == Some(id) {
            return;
        }
        let before = self.active.replace(id);
        if let Some(block) = before.and_then(|id| self.block_mut(id)) {
            block.text.refresh(false);
        }
        if let Some(block) = self.block_mut(id) {
            block.text.refresh(true);
        }
    }

    fn heights(&self) -> impl Iterator<Item = f32> + '_ {
        self.blocks.iter().map(|b| {
            let lines = b.text.body().matches('\n').count() + 1;
            lines as f32 * LINE_HEIGHT + GAP
        })
    }

    #[must_use]
    pub fn height_of(&self, blocks: Range<usize>) -> f32 {
        self.heights().skip(blocks.start).take(blocks.len()).sum()
    }

    /// The blocks to mount for the scroll position. The active block is mounted besides.
    #[must_use]
    pub fn window(&self) -> Range<usize> {
        let top = self.scroll_y - OVERSCAN * self.viewport_h;
        let bottom = self.scroll_y + (1.0 + OVERSCAN) * self.viewport_h;
        let mut first = None;
        let mut end = self.blocks.len();
        let mut at = 0.0;
        for (index, height) in self.heights().enumerate() {
            if first.is_none() && at + height > top {
                first = Some(index);
            }
            if at >= bottom {
                end = index;
                break;
            }
            at += height;
        }
        let first = first.unwrap_or(self.blocks.len());
        first..end.max(first)
    }
}

fn block_starts(source: &str) -> Vec<usize> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut depth = 0usize;
    let mut starts = Vec::new();
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::Start(_) => {
                if depth == 0 {
                    starts.push(range.start);
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    starts
}

pub fn view(page: &Page, _: &mut Cx<Page>) -> El {
    let t = tok::theme(false);
    let window = page.window();
    let active = page
        .active
        .and_then(|id| page.index_of(id))
        .filter(|index| !window.contains(index));
    let mut mounted: Vec<usize> = window.collect();
    if let Some(active) = active {
        mounted.push(active);
        mounted.sort_unstable();
    }
    let mut children = Vec::with_capacity(mounted.len() * 2 + 1);
    let mut next = 0;
    for index in mounted {
        if index > next {
            children.push(spacer(page.height_of(next..index)));
        }
        children.push(field(page, &page.blocks[index], &t));
        next = index + 1;
    }
    children.push(spacer(page.height_of(next..page.blocks.len())));
    col()
        .key(PAGE_KEY)
        .w_full()
        .h_full()
        .padding(PAGE_PAD)
        .fill(t.bg)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset_state(track_scroll)
        .children(children)
}

fn spacer(height: f32) -> El {
    el().w_full().h(height)
}

fn track_scroll(page: &mut Page, pos: ScrollPos, tx: &mut Tx) {
    let before = page.window();
    page.scroll_y = pos.offset[1];
    page.viewport_h = pos.viewport[1];
    if page.window() == before {
        tx.live_only();
    }
}

/// The key of a block's field.
#[must_use]
pub fn field_key(id: u64) -> String {
    format!("block-{id}")
}

fn field(page: &Page, block: &Block, t: &Theme) -> El {
    let id = block.id;
    let field = text_input(&block.text.edit, TextStyle::new(16.0, 400.0))
        .key(field_key(id))
        .label("Markdown block")
        .w_full()
        .color(t.text)
        .decorations(block.text.overlay.spans.clone())
        .on_edit_opt(edit_access_opt(move |page: &mut Page| {
            // The first text of a composition replaces a held selection, as typing does.
            let composing = page
                .block_mut(id)
                .is_some_and(|b| b.text.edit.is_composing());
            if composing && page.held.is_some() {
                page.delete_held();
            }
            page.block_mut(id).map(|b| &mut b.text.edit)
        }))
        .on_input_change(move |page: &mut Page, _: &mut Tx| {
            if let Some(block) = page.block_mut(id) {
                block.text.sync();
            }
        })
        .on_selection_change(move |page: &mut Page, _: &SelectionChange, _: &mut Tx| {
            let active = page.active == Some(id);
            if let Some(block) = page.block_mut(id) {
                block.text.refresh(active);
            }
        })
        .on_focus_change(move |page: &mut Page, focused, tx: &mut Tx| {
            if focused {
                page.activate(id);
            } else if page.returning == Some(id) {
                page.returning = None;
                page.committed = Some(page.source());
                tx.focus(field_key(id), false);
            }
        });
    let writable = page.active == Some(id) || page.others == Others::Writable;
    let field = field
        .read_only(!writable)
        .selectable(!writable && page.others == Others::Selectable);
    col()
        .key(format!("row-{id}"))
        .w_full()
        .child(add_widgets(field, &block.text.overlay, t))
        .child(spacer(GAP))
}
