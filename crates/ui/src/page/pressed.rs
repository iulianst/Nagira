//! Which block a button belongs to. A press of a screen reader or a finger first writes the text being composed, and then
//! comes to the buttons as they were drawn before that. Another block can have the id by then.

use nagira_core::{BlockId, ByteRange, Replacement};
use nagira_markdown::Piece;
use rune::Tx;

use super::Page;
use super::draw::Drawn;
use super::fence::line_of;
use crate::State;

/// Where an edit was made.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    /// The bytes that went.
    range: ByteRange,
    /// How many came.
    len: u32,
}

impl Place {
    pub(super) fn of(made: &Replacement) -> Self {
        Self {
            range: made.range,
            len: made.text.len() as u32,
        }
    }

    /// Where the line that started at `start` can start now. Text put in right there is above it, or in it.
    fn now(self, start: u32) -> [Option<u32>; 2] {
        let ByteRange { start: from, end } = self.range;
        let above = (start <= from).then_some(start);
        let below = start.checked_sub(end);
        [below.map(|past| from + self.len + past), above]
    }
}

/// A block, as it was when its button was drawn.
#[derive(Clone, Copy)]
struct Seen {
    id: BlockId,
    /// Where the line starts that its text starts on. Its range can start with the blank lines above it.
    start: u32,
    /// Whether the text of the next block starts there too, since this one is a fence without a line below it.
    is_empty_fence: bool,
    edits: u64,
}

/// Where the line starts that the text of `piece` starts on.
fn start_of(text: &str, piece: &Piece) -> u32 {
    line_of(text, piece.content.start).start
}

impl Page {
    /// The id that the block has now. `None` if it is gone, or after more than the one edit that a press makes.
    fn id_now(&self, text: &str, seen: Seen) -> Option<BlockId> {
        if self.edits == seen.edits {
            return Some(seen.id);
        }
        let edit = self.last_edit.filter(|_| self.edits == seen.edits + 1)?;
        let pieces = &self.split.pieces;
        let places = edit.now(seen.start).into_iter().flatten();
        let mut found = places.filter_map(|start| {
            let is_there = |piece: &Piece| start_of(text, piece) == start;
            if seen.is_empty_fence {
                pieces.iter().position(is_there)
            } else {
                pieces.iter().rposition(is_there)
            }
        });
        Some(self.ids[found.next()?])
    }
}

impl Drawn<'_> {
    /// Does `then` with the block, for a button of it. The mouse is with the layer over the page, so this is for a screen
    /// reader.
    pub(super) fn on_block(
        &self,
        then: impl Fn(&mut State, &mut Tx, BlockId) + Send + Sync + 'static,
    ) -> impl Fn(&mut State, &mut Tx) + Send + Sync + 'static {
        let start = start_of(self.text, self.piece);
        let next = self.page.split.pieces.get(self.index + 1);
        let seen = Seen {
            id: self.id,
            start,
            is_empty_fence: next.is_some_and(|next| start_of(self.text, next) == start),
            edits: self.page.edits,
        };
        move |s, tx| {
            let shown = s.page.as_ref().zip(s.doc.as_ref());
            if let Some(id) = shown.and_then(|(page, doc)| page.id_now(doc.text(), seen)) {
                then(s, tx, id);
            }
        }
    }
}
