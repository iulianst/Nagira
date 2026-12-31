//! What is selected from one block to another. Inside one block the selection is the one of its field.

use nagira_core::{BlockId, ByteRange};
use nagira_markdown::{Piece, PieceKind, Place};

use super::keys::is_right_to_left;
use super::origin::Origin;
use super::{CellPlace, Page, Where};

/// A selection over several blocks, as places in the document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Selected {
    /// Where it was started. It stays there while the selection grows or shrinks.
    pub(crate) anchor: u32,
    pub(crate) caret: u32,
}

impl Selected {
    pub(crate) fn range(self) -> ByteRange {
        ByteRange::new(self.anchor.min(self.caret), self.anchor.max(self.caret))
    }
}

impl Page {
    /// Selects, and leaves the caret in the block that has it. So no row opens or closes, and nothing
    /// moves under the pointer. An open formula closes, or it would keep the keys.
    pub(super) fn select(&mut self, text: &str, selected: Selected) {
        self.drop_formula();
        // What comes in place of the selection is not for the part.
        self.leave_part(text);
        self.has_moved = true;
        self.started_in = self.start_block();
        let active = &mut self.active;
        let (origin, len) = (active.origin, active.field.text.len());
        let place = |at: u32| origin.byte(at, len);
        let caret = place(selected.caret);
        let own = place(selected.anchor).zip(caret);
        let stays = caret.unwrap_or(active.edit.focus);
        let (from, to) = own.unwrap_or((stays, stays));
        active.select(from, to);
        if own.is_some() {
            active.caret = selected.range().end;
        } else if caret.is_some() {
            active.caret = selected.caret;
        }
        let is_empty = selected.anchor == selected.caret;
        self.selected = (own.is_none() && !is_empty).then_some(selected);
        self.see_line(text, self.same_line());
        self.see_tag(text);
    }

    /// The table or drawn block that the selection started in, or that it would start in now.
    pub(super) fn start_block(&self) -> Option<BlockId> {
        match self.active.place {
            _ if self.selected.is_some() => self.started_in,
            Where::Cell(CellPlace { piece, .. }) | Where::On(piece) => Some(self.ids[piece]),
            _ => None,
        }
    }

    /// `selected`, with the block that the selection started in on its side: it starts at the far edge of that, seen from
    /// the caret.
    pub(super) fn with_start_block(&self, text: &str, selected: Selected) -> Selected {
        let start = self.started_in.filter(|_| self.selected.is_some());
        let piece = start.and_then(|start| self.ids.iter().position(|id| *id == start));
        let Some(block) = piece.and_then(|piece| self.bounds(text, piece)) else {
            return selected;
        };
        let Selected { anchor, caret } = selected;
        let is_at_edge = anchor == block.start || anchor == block.end;
        let anchor = if is_at_edge && caret < block.start {
            block.end
        } else if is_at_edge && caret > block.end {
            block.start
        } else {
            anchor
        };
        Selected { anchor, caret }
    }

    /// Gives the caret to the block where the selection ends, or to the nearest one in it that has text.
    pub(super) fn settle(&mut self, text: &str) {
        let started_in = self.start_block();
        self.give_caret(text);
        self.started_in = started_in;
    }

    fn give_caret(&mut self, text: &str) {
        let Some(selected) = self.selected else {
            return;
        };
        let range = selected.range();
        if let Some(cell) = self.cell_of_range(text, range) {
            self.go_to(text, Where::Cell(cell), selected.caret);
            self.select(text, selected);
            return;
        }
        let is_backward = selected.caret < selected.anchor;
        let pieces = &self.split.pieces;
        let first = pieces.partition_point(|piece| piece.range.end <= range.start);
        let after = pieces.partition_point(|piece| piece.range.start <= range.end);
        let mut inside = first..after;
        let has_field = |piece: &usize| self.has_line(text, *piece);
        let piece = if is_backward {
            inside.find(has_field)
        } else {
            inside.rfind(has_field)
        };
        let Some(piece) = piece else {
            // Nothing is selected in the space below the last block, or at one without text.
            if range.is_empty() {
                self.set_caret(text, selected.caret);
            }
            return;
        };
        let content = self.split.pieces[piece].content;
        let caret = selected.caret.clamp(content.start, content.end);
        self.set_caret(text, self.caret_in(text, piece, caret));
        self.select(text, selected);
    }

    /// Where the selection was started and where the caret is, which are the same without one.
    pub(crate) fn ends(&self) -> Selected {
        self.selected.unwrap_or_else(|| {
            let active = &self.active;
            let (from, to) = active.edit.range();
            let place = |at| self.place_in_field(at).filter(|_| from != to);
            let ends = place(active.edit.anchor).zip(place(active.edit.focus));
            let (anchor, caret) = ends.unwrap_or_else(|| (self.caret(), self.caret()));
            Selected { anchor, caret }
        })
    }

    /// Selects all of the page. The caret stays in its block, so that the page does not scroll.
    pub(super) fn select_all(&mut self, text: &str) {
        let (anchor, caret) = (self.far_end(text, false), self.far_end(text, true));
        self.select(text, Selected { anchor, caret });
    }

    /// Puts the caret at `caret`, and selects what the source editor has selected from `anchor` to there. A
    /// block without a field is selected whole.
    pub(crate) fn select_source(&mut self, text: &str, anchor: usize, caret: usize) {
        let mut near = |at: usize, is_end: bool| {
            self.set_caret(text, at as u32);
            let bounds = match self.active.place {
                Where::Below(piece) => self.bounds(text, piece),
                // In a cell or on a drawn block the caret is where it is.
                Where::Cell(CellPlace { piece, .. }) | Where::On(piece) => self
                    .bounds(text, piece)
                    .filter(|block| at <= block.start as usize || block.end as usize <= at),
                _ => None,
            };
            match bounds {
                // Of a block that the selection only touches, nothing is selected.
                Some(block) if at <= block.start as usize => block.start,
                Some(block) if is_end || at >= block.end as usize => block.end,
                Some(block) => block.start,
                None => self.caret(),
            }
        };
        let start = near(anchor.min(caret), false);
        let end = near(anchor.max(caret), true);
        self.set_caret(text, caret as u32);
        if anchor != caret && start < end {
            let is_backward = caret < anchor;
            let selected = Selected {
                anchor: if is_backward { end } else { start },
                caret: if is_backward { start } else { end },
            };
            self.select_whole(text, selected);
        }
    }

    /// Whether a selection that goes over an edge of a piece takes all of it: a table or a drawn block.
    pub(super) fn is_whole(&self, text: &str, piece: usize) -> bool {
        self.is_table(piece) || self.is_drawn(text, piece)
    }

    /// Whether a piece has text that a selection from outside of it can end in.
    fn has_line(&self, text: &str, piece: usize) -> bool {
        !self.is_whole(text, piece) && self.has_field(text, piece)
    }

    /// Where the text of the page ends, or starts.
    fn far_end(&self, text: &str, is_last: bool) -> u32 {
        let count = self.split.pieces.len();
        let piece = if is_last { count.saturating_sub(1) } else { 0 };
        let Some(bounds) = self.bounds(text, piece) else {
            return 0;
        };
        let range = if self.has_line(text, piece) {
            self.split.pieces[piece].content
        } else {
            bounds
        };
        if is_last { range.end } else { range.start }
    }

    /// Ends the selection and leaves the caret where it is. Returns whether there was one.
    pub(super) fn unselect(&mut self, text: &str) -> bool {
        let Selected { anchor, caret } = self.ends();
        if self.selected.take().is_none() && anchor != caret {
            self.select(
                text,
                Selected {
                    anchor: caret,
                    caret,
                },
            );
        }
        anchor != caret
    }

    /// Ends the selection with the caret at its start or its end.
    pub(super) fn leave_selection(&mut self, text: &str, to_end: bool) {
        let range = self.ends().range();
        let pieces = &self.split.pieces;
        let after = if to_end {
            pieces.partition_point(|piece| piece.range.start < range.end)
        } else {
            pieces.partition_point(|piece| piece.range.start <= range.start)
        };
        let whole = after.checked_sub(1).filter(|piece| {
            let block = self.bounds(text, *piece);
            let is_at_edge = block.is_some_and(|block| {
                if to_end {
                    block.end == range.end
                } else {
                    block.start == range.start
                }
            });
            is_at_edge && self.is_whole(text, *piece)
        });
        match whole {
            Some(piece) => self.go_into(text, piece, !to_end),
            None => self.set_caret(text, if to_end { range.end } else { range.start }),
        }
    }

    /// Whether the selection ends at a block that the caret is not in, or at a table, which it takes whole.
    pub(super) fn is_beyond(&self) -> bool {
        self.selected.is_some_and(|selected| {
            // The field has what is selected inside its cell. This is the table, which can end where the cell does. A drawn
            // block has no text to select.
            if matches!(self.active.place, Where::Cell(_) | Where::On(_)) {
                return true;
            }
            let active = &self.active;
            let len = active.field.text.len();
            // The empty row at the top of the text is before the first block, though both start at 0.
            let is_at_top = active.origin == Origin::Own && selected.caret == 0;
            !is_at_top && active.origin.byte(selected.caret, len).is_none()
        })
    }

    /// The nearest block with text after or before the caret, or after or before the end of the selection. That
    /// passes tables and drawn blocks, which it takes whole.
    pub(super) fn next_text(&self, text: &str, forward: bool, is_extending: bool) -> Option<usize> {
        if !is_extending {
            return self.beside(text, forward);
        }
        let Some(selected) = self.selected.filter(|_| self.is_beyond()) else {
            return self.beside_with(text, forward, |piece| self.has_line(text, piece));
        };
        let pieces = &self.split.pieces;
        let after = pieces.partition_point(|piece| piece.range.start <= selected.caret);
        let has_field = |piece: &usize| self.has_line(text, *piece);
        if forward {
            (after..pieces.len()).find(has_field)
        } else {
            (0..after).rev().find(has_field)
        }
    }

    /// Takes the end of the selection into the next block, or into the one before. Returns whether the
    /// caret was at the end of its own.
    pub(super) fn extend_sideways(&mut self, text: &str, right: bool) -> bool {
        let forward = right != is_right_to_left(&self.active.field.text);
        if !self.is_beyond() && !self.is_at_edge(forward) {
            return false;
        }
        if self.select_table(text, forward) || self.back_to_table(text, forward) {
            return true;
        }
        let anchor = self.ends().anchor;
        let started_in = self.start_block();
        match self.next_text(text, forward, true) {
            Some(piece) => {
                self.go_into(text, piece, forward);
                let caret = self.caret();
                self.select_whole(text, Selected { anchor, caret });
                self.started_in = started_in;
            }
            None => self.extend_far(text, forward),
        }
        true
    }

    /// Takes the end of the selection to the end of the page, or to its start.
    pub(super) fn extend_far(&mut self, text: &str, to_end: bool) {
        let anchor = self.ends().anchor;
        let far = self.far_end(text, to_end);
        let caret = match self.active.place {
            // The tag of code at the top of the page is above the text of the page.
            Where::Language(_) if !to_end => {
                let start = self.active.origin.place(0);
                start.map_or(far, |start| far.min(start))
            }
            _ => far,
        };
        if caret == anchor {
            self.set_caret(text, caret);
            return;
        }
        self.select_whole(text, Selected { anchor, caret });
        self.settle(text);
    }

    /// What is selected of a field with `len` bytes that starts at `start` in the document.
    pub(super) fn selected_in(&self, start: u32, len: usize) -> Option<std::ops::Range<usize>> {
        let range = self.selected?.range();
        let from = range.start.max(start);
        let to = range.end.min(start + len as u32);
        (from < to).then(|| (from - start) as usize..(to - start) as usize)
    }

    /// What is selected of the field with the caret. The language of code is, if Delete takes it: with all of
    /// the code, when the selection goes on in the next block, and with a drawn block, which it takes whole. A cell shows
    /// nothing, as the tint over its table does.
    pub(super) fn selected_in_active(&self, text: &str) -> Option<std::ops::Range<usize>> {
        let len = self.active.field.text.len();
        let own = self.active.origin.whole(&self.active.field)?;
        let piece = match self.active.place {
            Where::Language(piece) => piece,
            Where::Cell(_) => return None,
            _ => return self.selected_in(own.start, len),
        };
        let range = self.selected?.range();
        let is_taken = if self.is_whole(text, piece) {
            let block = self.bounds(text, piece)?;
            range.start <= block.start && block.end <= range.end
        } else {
            let mut below = self.split.pieces[piece + 1..].iter();
            let next = below.find(|piece| matches!(piece.place, Place::Only | Place::First))?;
            range.start <= own.end && next.content.start <= range.end
        };
        (is_taken && len > 0).then_some(0..len)
    }

    /// Whether all of a piece is selected that has no text to show it on: a table, a rule, a drawing or an empty
    /// block.
    pub(super) fn is_whole_selected(&self, text: &str, piece: usize) -> bool {
        let Some(range) = self.selected.map(Selected::range) else {
            return false;
        };
        let Piece { kind, content, .. } = self.split.pieces[piece];
        let covered = match kind {
            PieceKind::Table | PieceKind::Rule => self.bounds(text, piece),
            _ if self.shows_drawing(text, piece) => self.bounds(text, piece),
            _ => content.is_empty().then_some(content),
        };
        covered.is_some_and(|block| range.start <= block.start && block.end <= range.end)
    }

    /// Where a block starts and ends, with its syntax and without the blank lines around it.
    pub(super) fn bounds(&self, text: &str, piece: usize) -> Option<ByteRange> {
        let spot = self.spot(text, piece)?;
        let (start, end) = (spot.block_start(), spot.block_end());
        Some(ByteRange::new(start as u32, end.max(start) as u32))
    }
}

#[cfg(test)]
mod tests;
