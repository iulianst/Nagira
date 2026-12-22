//! M1 spike 2 follow-up: one editable field per top-level block, inside one scroll viewport. The
//! document is the blocks' texts joined. Each block owns its text and its overlay (from the
//! live-preview spike). Only the blocks near the viewport are mounted as fields; the others are
//! spacers, because a text input stays expensive to scroll even when it is off screen. The
//! measurements are in `measure`; this module is the document, its window, its find and its view.

#![forbid(unsafe_code)]

use std::ops::Range;

use live_preview_spike::{State, add_widgets};
use rune::tok::{self, Theme};
use rune::{
    Cx, El, ScrollPos, ScrollSpec, SelectionChange, TextStyle, Tx, col, edit_access_opt, el,
    text_input,
};
use rune_markdown::{Event, Options, Parser};

/// Padding around the blocks, in points.
const PAGE_PAD: f32 = 24.0;
/// The height of one line of body text, in points. A block's height is estimated from its line
/// count until layout reports real heights (M3).
const LINE_HEIGHT: f32 = 24.0;
/// Blocks mounted beyond each edge of the viewport, in viewport heights, so a scroll finds them ready.
const OVERSCAN: f32 = 1.0;
/// The viewport height before the first scroll reports the real one.
const INITIAL_VIEWPORT_H: f32 = 700.0;

/// The document as one field per top-level block, in source order, and where it is scrolled.
#[derive(Clone)]
pub struct Doc {
    pub blocks: Vec<State>,
    scroll_y: f32,
    viewport_h: f32,
}

impl Doc {
    /// Splits `source` at the start of each top-level block. The blocks cover the whole source, so
    /// their texts joined are the source again.
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut bounds = vec![0];
        bounds.extend(
            block_starts(source)
                .into_iter()
                .filter(|&at| at > 0 && at < source.len() && source.is_char_boundary(at)),
        );
        bounds.push(source.len());
        let blocks = bounds
            .windows(2)
            .map(|pair| State::new(&source[pair[0]..pair[1]]))
            .collect();
        Self {
            blocks,
            scroll_y: 0.0,
            viewport_h: INITIAL_VIEWPORT_H,
        }
    }

    /// The document's text: every block's text, in order.
    #[must_use]
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(|block| block.edit.text.as_str())
            .collect()
    }

    /// The estimated height of each block, in points.
    pub fn heights(&self) -> impl Iterator<Item = f32> + '_ {
        self.blocks
            .iter()
            .map(|block| estimated_height(&block.edit.text))
    }

    /// The top of the block at `index`, in points, from the top of the document.
    #[must_use]
    pub fn top_of(&self, index: usize) -> f32 {
        self.heights().take(index).sum()
    }

    /// The index of the block that contains the document's point `y`, in points.
    #[must_use]
    pub fn block_at(&self, y: f32) -> usize {
        let mut top = 0.0;
        for (index, height) in self.heights().enumerate() {
            if top + height > y {
                return index;
            }
            top += height;
        }
        self.blocks.len().saturating_sub(1)
    }

    /// The blocks to mount: those within the viewport, plus the overscan on each side.
    fn window(&self) -> Range<usize> {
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

/// A block's height before layout has measured it: its line count times [`LINE_HEIGHT`].
#[must_use]
pub fn estimated_height(text: &str) -> f32 {
    let lines = text.matches('\n').count().max(1);
    lines as f32 * LINE_HEIGHT
}

/// Byte offsets where the top-level blocks start. Rules and blank lines have no start of their own;
/// they belong to the block before them.
fn block_starts(source: &str) -> Vec<usize> {
    let mut depth = 0usize;
    let mut starts = Vec::new();
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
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

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Byte ranges of `needle` in the whole document. The search runs on the joined text, so a match
/// can span two blocks.
#[must_use]
pub fn find(doc: &Doc, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    doc.text()
        .match_indices(needle)
        .map(|(at, hit)| at..at + hit.len())
        .collect()
}

/// The document: the blocks in the window as fields, with spacers for the rest, in a scroll
/// viewport keyed `doc`.
pub fn view(doc: &Doc, _: &mut Cx<Doc>) -> El {
    let t = tok::theme(false);
    let window = doc.window();
    let total: f32 = doc.heights().sum();
    let above = doc.top_of(window.start);
    let below = total - doc.top_of(window.end);
    let mut children = vec![spacer(above)];
    children.extend(
        window
            .map(|index| block_field(&doc.blocks[index], index, &t))
            .collect::<Vec<El>>(),
    );
    children.push(spacer(below));
    col()
        .key("doc")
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

/// Records the scroll position. The view reads only the window, so a scroll rebuilds the view only
/// when the window changes.
fn track_scroll(doc: &mut Doc, pos: ScrollPos, tx: &mut Tx) {
    let before = doc.window();
    doc.scroll_y = pos.offset[1];
    doc.viewport_h = pos.viewport[1];
    if doc.window() == before {
        tx.live_only();
    }
}

/// One block's field. Its height is its text's, so it needs no `auto_grow` viewport (which would
/// add a scroll viewport per block, keyed the same).
fn block_field(block: &State, index: usize, t: &Theme) -> El {
    let field = text_input(&block.edit, TextStyle::new(16.0, 400.0))
        .key(format!("block-{index}"))
        .label("Markdown block")
        .w_full()
        .color(t.text)
        .decorations(block.overlay.spans.clone())
        .on_edit_opt(edit_access_opt(move |doc: &mut Doc| {
            let block = doc.blocks.get_mut(index)?;
            block.refresh();
            Some(&mut block.edit)
        }))
        .on_selection_change(move |doc: &mut Doc, _: &SelectionChange, _: &mut Tx| {
            if let Some(block) = doc.blocks.get_mut(index) {
                block.refresh();
            }
        });
    add_widgets(field, &block.overlay, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    fn env() -> Env {
        Env {
            system_dark: false,
            scale: 2.0,
        }
    }

    #[test]
    fn blocks_cover_the_source_in_order() {
        let source = "# A\n\nB\n\n- x\n- y\n\n---\n\nC\n";
        let doc = Doc::new(source);
        assert_eq!(doc.text(), source);
        let texts: Vec<&str> = doc.blocks.iter().map(|b| b.edit.text.as_str()).collect();
        assert_eq!(texts, ["# A\n\n", "B\n\n", "- x\n- y\n\n---\n\n", "C\n"]);
    }

    #[test]
    fn an_empty_document_is_one_empty_block() {
        let doc = Doc::new("");
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.text(), "");
    }

    #[test]
    fn an_edit_changes_its_block_and_the_joined_text() {
        let mut doc = Doc::new("one\n\ntwo\n");
        doc.blocks[1].edit.set_caret(0);
        doc.blocks[1].edit.insert("big ");
        assert_eq!(doc.blocks[0].edit.text, "one\n\n");
        assert_eq!(doc.text(), "one\n\nbig two\n");
    }

    #[test]
    fn find_matches_across_a_block_boundary() {
        let doc = Doc::new("one\n\ntwo\n");
        assert_eq!(find(&doc, "e\n\nt"), vec![2..6]);
    }

    #[test]
    fn find_reports_every_match_in_document_order() {
        let doc = Doc::new("ab\n\nab\n");
        assert_eq!(find(&doc, "ab"), vec![0..2, 4..6]);
        assert_eq!(find(&doc, ""), [] as [std::ops::Range<usize>; 0]);
    }

    #[test]
    fn typing_in_a_mounted_block_changes_only_that_block() {
        let mut rt = Runtime::new(Doc::new("one\n\ntwo\n"), view, (480.0, 320.0), env());
        rt.frame(0.0);
        rt.click("block-1");
        rt.update(|doc, _| doc.blocks[1].edit.set_caret(0));
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Text("X".into()),
            mods: Mods::default(),
        });
        rt.frame(0.0);
        assert_eq!(rt.state.blocks[0].edit.text, "one\n\n");
        assert_eq!(rt.state.text(), "one\n\nXtwo\n");
    }

    #[test]
    fn the_window_follows_the_scroll_position() {
        let source = "a\n\n".repeat(200);
        let mut doc = Doc::new(&source);
        doc.viewport_h = 100.0;
        assert_eq!(doc.blocks.len(), 200);
        let top = doc.window();
        assert_eq!(top.start, 0);
        assert!(top.len() < doc.blocks.len());
        doc.scroll_y = doc.top_of(120);
        let middle = doc.window();
        assert!(middle.contains(&120), "{middle:?}");
        assert!(middle.start > 0);
    }
}
