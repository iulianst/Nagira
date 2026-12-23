//! The page: a windowed column of blocks in which only the block with the caret is writable.

use std::borrow::Cow;

use live_preview_spike::add_widgets;
use rune::tok::{self, Theme};
use rune::{Color, Key, KeyEvent, TextHighlight};
use rune::{Cx, El, GrowthSpec, ScrollSpec, TextStyle, Tx, col, edit_access_opt, el, text_input};
use rune_markdown::{Event, Options, Parser};

use crate::layer::{Mouse, Task};
use crate::wrapped::Wrapped;

/// The key of the scroll viewport.
pub const PAGE_KEY: &str = "page";
const PAGE_PAD: f32 = 24.0;
/// The space between blocks, in points.
const GAP: f32 = 12.0;
/// The height of a block not drawn yet, in points. Its measured height then replaces this.
const ESTIMATED_HEIGHT: f32 = 40.0;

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
    pub mouse: Mouse,
    /// The blocks whose task box is checked, as bits.
    pub checked: u64,
    /// The document's text as it was when [`Page::commit_by_blur`] was done, as a save would see it.
    pub committed: Option<String>,
    /// The block that gets focus back once its composition is written.
    returning: Option<u64>,
    next_id: u64,
}

impl Page {
    #[must_use]
    pub fn new(source: &str, others: Others) -> Self {
        let mut page = Self {
            blocks: Vec::new(),
            active: None,
            held: None,
            others,
            mouse: Mouse::default(),
            checked: 0,
            committed: None,
            returning: None,
            next_id: 0,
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

    /// Selects from one place to another, if they are in two blocks.
    pub fn hold(&mut self, from: Place, to: Place) {
        let order = |page: &Self, place: Place| (page.index_of(place.0), place.1);
        let ends = if order(self, from) <= order(self, to) {
            (from, to)
        } else {
            (to, from)
        };
        self.held = (from.0 != to.0).then_some(ends);
    }

    /// What is selected of a block, in bytes of its text.
    fn held_in(&self, index: usize) -> Option<std::ops::Range<usize>> {
        let ((from, start), (to, end)) = self.held?;
        let (first, last) = (self.index_of(from)?, self.index_of(to)?);
        let len = self.blocks[index].text.edit.text.len();
        (first..=last).contains(&index).then(|| {
            let start = if index == first { start } else { 0 };
            start..if index == last { end } else { len }
        })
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
            text.replace(start..text.source().len(), &tail);
        } else {
            text.replace(0..end, &head);
        }
        let mut index = 0;
        self.blocks.retain(|_| {
            let keep = index == kept || !(first..=last).contains(&index);
            index += 1;
            keep
        });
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

/// The page. Rune mounts the rows near the view and measures them. A field with the focus goes on
/// working when its row is out of view.
#[must_use]
pub fn view(page: &Page, _: &mut Cx<Page>) -> El {
    let t = tok::theme(false);
    let rows = col().w_full().growth(GrowthSpec::default()).virtual_rows(
        page.blocks.len(),
        ESTIMATED_HEIGHT,
        |page: &Page, i| Cow::Owned(row_key(page.blocks[i].id)),
        move |page: &Page, i| field(page, i, &t),
    );
    col()
        .key(PAGE_KEY)
        .w_full()
        .h_full()
        .padding(PAGE_PAD)
        .fill(t.bg)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows)
}

/// The color of a held selection.
fn held_color() -> Color {
    Color::srgb_u8(170, 205, 255)
}

/// A box under each block, as a list of tasks has.
fn task_box(id: u64) -> El {
    el().key(format!("box-{id}"))
        .size(14.0, 14.0)
        .fill(held_color())
        .data(Task(id))
}

/// The key of a block's row.
#[must_use]
pub fn row_key(id: u64) -> String {
    format!("row-{id}")
}

/// The key of a block's field.
#[must_use]
pub fn field_key(id: u64) -> String {
    format!("block-{id}")
}

fn field(page: &Page, index: usize, t: &Theme) -> El {
    let block = &page.blocks[index];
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
        .on_input_key(move |page: &mut Page, ev: &KeyEvent, _: &mut Tx| {
            // At the end of a quote or code block, Rune adds a line for these keys. The editor
            // will go to the next block instead; here nothing happens.
            matches!(ev.key, Key::Right | Key::Down)
                && !ev.mods.shift
                && page.block_mut(id).is_some_and(|b| {
                    let edit = &b.text.edit;
                    !edit.is_composing() && edit.range() == (edit.text.len(), edit.text.len())
                })
        })
        .on_input_change(move |page: &mut Page, _: &mut Tx| {
            if let Some(block) = page.block_mut(id) {
                block.text.sync();
            }
        })
        .on_focus_change(move |page: &mut Page, focused, tx: &mut Tx| {
            if focused {
                page.active = Some(id);
            } else if page.returning == Some(id) {
                page.returning = None;
                page.committed = Some(page.source());
                tx.focus(field_key(id), false);
            }
        });
    let shown = page.held_in(index).filter(|range| !range.is_empty());
    let field = field.text_highlights(shown.map(|range| TextHighlight::new(range, held_color())));
    let writable = page.active == Some(id) || page.others == Others::Writable;
    let field = field
        .read_only(!writable)
        .selectable(!writable && page.others == Others::Selectable);
    col()
        .key(row_key(id))
        .w_full()
        .child(add_widgets(field, &block.text.overlay, t))
        .child(task_box(id))
        .child(el().w_full().h(GAP))
}
