//! The keys that go up and down. They keep their place across the page, which only what is drawn can tell.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nagira_core::{BlockId, ByteRange};
use rune::text::Affinity;
use rune::{Key, KeyEvent, TextLine, Tx};

use super::draw::{PAGE_KEY, Target};
use super::pictures::{concealed, is_drawn, shows};
use super::selected::Selected;
use super::{Active, Page, Where};
use crate::State;

/// How often a block that is not built yet is looked for again. It is built in a frame after the page
/// scrolled to it.
const TRIES: u32 = 4;

/// How much of what is in view Page Up and Page Down scroll.
const PAGE_PART: f32 = 0.9;

/// Further to the side than any field reaches.
const FAR: f32 = 1.0e6;

/// Where the caret goes across the page, and what it takes along.
#[derive(Clone, Copy, Debug)]
struct Column {
    x: f32,
    /// Where the selection was started, if the caret takes its end along.
    anchor: Option<u32>,
}

/// How far a table that scrolls sideways moved the cell with the caret. Up and Down go on at a place in the window, which
/// is another one in the cell then.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slide {
    /// The table and the column of the cell, and where that started when it was last laid out.
    seen: Option<(BlockId, usize, f32)>,
    /// How far it moved since the last press.
    by: f32,
}

impl Page {
    /// The cell `target` starts here now, after a scroll or a move of the caret.
    pub(super) fn follow_cell(&mut self, target: Target, left: f32) {
        let Where::Cell(place) = self.active.place else {
            return;
        };
        if target != self.active_target() {
            return;
        }
        if let Some((id, column, was)) = self.slide.seen
            && (id, column) == (target.id, place.column)
        {
            self.slide.by += left - was;
        }
        self.slide.seen = Some((target.id, place.column, left));
    }

    /// Where across the page Up and Down go, for a caret at `x`.
    fn column_from(&mut self, x: f32) -> f32 {
        let by = std::mem::take(&mut self.slide.by);
        if !matches!(self.active.place, Where::Cell(_)) {
            self.slide.seen = None;
        }
        *self
            .column
            .insert(self.column.map_or(x, |column| column + by))
    }

    /// A byte of the field that is on the line with the caret. Where a line wraps, its end is at the same byte as the start
    /// of the next one, so it is the sign before the caret then, but not a mark that is hidden.
    fn byte_on_line(&self) -> usize {
        let edit = &self.active.edit;
        let mut byte = edit.focus;
        if edit.affinity != Affinity::Upstream {
            return byte;
        }
        let hidden = concealed(&self.active.field);
        let is_behind = |range: &&ByteRange, byte: usize| {
            (range.start as usize) < byte && byte <= range.end as usize
        };
        while let Some(range) = hidden.iter().find(|range| is_behind(range, byte)) {
            byte = range.start as usize;
        }
        let before = edit.text[..byte].chars().next_back();
        byte - before.map_or(0, char::len_utf8)
    }

    /// Whether nothing is seen between two bytes of the field.
    fn is_nothing_between(&self, one: usize, other: usize) -> bool {
        let between = one.min(other)..one.max(other);
        between.is_empty() || !shows(&self.active.field, &between)
    }

    /// The other end of the image or formula that holds the caret, and whether it is the start of a line. The next line can be in the
    /// image too, where the caret has no place, so the hit at `offset` does not take it onward. `None` if it does.
    /// `line_break` is where the line with the caret ends, or starts for Up.
    fn past_image(
        &self,
        offset: usize,
        is_line_start: bool,
        line_break: Option<usize>,
        down: bool,
    ) -> Option<(usize, bool)> {
        let Active { edit, field, .. } = &self.active;
        let goes_on = if self.is_nothing_between(offset, edit.focus) {
            // Only a line break has two sides at one place, and the caret has to get to the other one.
            let was_line_start = edit.affinity != Affinity::Upstream;
            is_line_start == down
                && was_line_start != down
                && line_break.is_some_and(|at| self.is_nothing_between(at, edit.focus))
        } else {
            (offset > edit.focus) == down
        };
        if goes_on {
            return None;
        }
        let mut images = field.units.iter().filter(|unit| is_drawn(unit));
        let (near, far) = if down {
            let image = images.find(|image| image.range.end as usize > edit.focus)?;
            (image.range.start as usize, image.range.end as usize)
        } else {
            let image = images.rfind(|image| (image.range.start as usize) < edit.focus)?;
            (image.range.end as usize, image.range.start as usize)
        };
        self.is_nothing_between(near, edit.focus)
            .then_some((far, !down))
    }
}

/// Goes to the line above or below, at the place across the page where the first of these keys was
/// pressed.
pub(super) fn go_vertically(s: &mut State, tx: &mut Tx, arrow: KeyEvent) -> bool {
    let down = arrow.key == Key::Down;
    let is_extending = arrow.mods.shift;
    let (Some(page), Some(doc)) = (&mut s.page, &s.doc) else {
        return false;
    };
    let active = page.active_target();
    let key = active.key();
    let is_edge = tx.input_at_visual_edge(&key, !down);
    let (Some([x, y, _, height]), Some(is_edge)) = (tx.input_caret(&key), is_edge) else {
        find_caret(tx, active, arrow);
        return true;
    };
    let anchor = is_extending.then(|| page.ends().anchor);
    let column = Column {
        x: page.column_from(x),
        anchor,
    };
    if is_edge || page.is_beyond() {
        let text = doc.text();
        if is_extending && (page.select_table(text, down) || page.back_to_table(text, down)) {
            return true;
        }
        if let Some(cell) = page.cell_in_column(doc.text(), down) {
            find_line(tx, cell.target(active.id), column, down, TRIES);
            return true;
        }
        match page.next_text(doc.text(), down, is_extending) {
            Some(piece) if page.is_table(piece) => {
                if let Some(cell) = page.end_cell(doc.text(), piece, down) {
                    find_row(tx, cell.target(page.ids[piece]), column, down, TRIES);
                }
            }
            Some(piece) if page.shows_drawing(doc.text(), piece) => {
                page.go_into(doc.text(), piece, down);
                page.column = Some(column.x);
            }
            Some(piece) => {
                // Such code has no field of its own while the caret is on the line of its fence.
                let is_hidden = page.active.place == Where::Language(piece)
                    && page.split.pieces[piece].content.is_empty();
                if is_hidden {
                    page.go_into(doc.text(), piece, true);
                } else {
                    find_line(tx, page.target(piece), column, down, TRIES);
                }
            }
            None if is_extending => page.extend_far(doc.text(), down),
            None if down => page.go_after_last(doc.text(), Some(column.x)),
            None => {}
        }
        return true;
    }
    let byte = page.byte_on_line();
    // The answers come in the order of the questions.
    let start = Rc::new(Cell::new(None));
    let own = Rc::new(Cell::new(None));
    let (found, found_own) = (Rc::clone(&start), Rc::clone(&own));
    tx.text_line(key.clone(), byte, move |_: &mut State, line, _| {
        found.set(line.and_then(|line| if down { line.next } else { line.prev }));
        found_own.set(line.map(|line| line.start));
    });
    // Rune counts an image that wraps and what is beside it as one line. Then only the ends of the line tell its start.
    // These questions also find a line that is out of view.
    let y = y + if down { height * 1.5 } else { height * -0.5 };
    let first = Rc::new(Cell::new(None));
    for edge in [-FAR, FAR] {
        let first = Rc::clone(&first);
        tx.text_offset_at(key.clone(), edge, y, move |_: &mut State, offset, _| {
            first.set(first.get().into_iter().chain(offset).min());
        });
    }
    tx.text_offset_at(key, column.x, y, move |s: &mut State, offset, _| {
        if let (Some(offset), Some(page)) = (offset, &s.page) {
            let offset = page.past_formula(offset, down);
            // Marks that are hidden can be between the start of the line and what was hit.
            let is_same = |start| page.is_nothing_between(start, offset);
            let is_line_start =
                start.get().is_some_and(is_same) || first.get().is_some_and(is_same);
            let line_break = if down { start.get() } else { own.get() };
            let (offset, is_line_start) = page
                .past_image(offset, is_line_start, line_break, down)
                .unwrap_or((offset, is_line_start));
            go_to_column(s, active, offset, column, !is_line_start);
        }
    });
    true
}

/// Scrolls by a page, and takes the end of the selection along.
pub(super) fn extend_by_page(s: &mut State, tx: &mut Tx, down: KeyEvent) {
    let (Some(page), Some(doc)) = (&mut s.page, &s.doc) else {
        return;
    };
    let is_down = down.key == Key::PageDown;
    let Some([x, y, _, height]) = tx.input_caret(&page.active_key()) else {
        find_caret(tx, page.active_target(), down);
        return;
    };
    let far = s.viewport_h * PAGE_PART;
    let left = if is_down {
        s.scroll_max_y - s.scroll_y
    } else {
        s.scroll_y
    };
    let scrolled = far.min(left.max(0.0));
    if scrolled < 1.0 {
        page.extend_far(doc.text(), is_down);
        return;
    }
    let column = Column {
        x: page.column_from(x),
        anchor: Some(page.ends().anchor),
    };
    let sign = if is_down { 1.0 } else { -1.0 };
    tx.scroll_by_f64("doc", None, Some(f64::from(sign * scrolled)));
    let y = y + height / 2.0 + sign * (far - scrolled);
    // The rows that come into view are built in the next frame.
    tx.text_at_in(PAGE_KEY, x, y, true, move |_: &mut State, _, tx| {
        tx.text_at_in(
            PAGE_KEY,
            column.x,
            y,
            true,
            move |_: &mut State, hit, tx| {
                let hit = hit.and_then(|hit| Some((Target::of_key(hit.key()?)?, hit.offset())));
                if let Some((target, offset)) = hit {
                    // The line that starts there is below the point if the end of the one above was found.
                    tx.text_line(target.key(), offset, move |s: &mut State, line, _| {
                        let is_line_end = line.is_some_and(|line| y < line.rect[1]);
                        go_to_column(s, target, offset, column, is_line_end);
                    });
                }
            },
        );
    });
}

/// Scrolls to the block with the caret, which is out of view, and presses the key again there.
pub(super) fn find_caret(tx: &mut Tx, target: Target, pressed: KeyEvent) {
    try_caret(tx, target, pressed, TRIES);
}

fn try_caret(tx: &mut Tx, target: Target, pressed: KeyEvent, tries: u32) {
    let found = move |s: &mut State, line: Option<TextLine>, tx: &mut Tx| {
        if line.is_some() {
            tx.send_key(pressed);
        } else if tries > 0 {
            tx.scroll_into_view(s.page_row_key(target.id));
            try_caret(tx, target, pressed, tries - 1);
        }
    };
    tx.text_line(target.key(), 0, found);
}

/// Puts the caret on the first or last line of a block. One out of view is not built, so the page
/// scrolls to it first.
fn find_line(tx: &mut Tx, target: Target, column: Column, down: bool, tries: u32) {
    let found = move |s: &mut State, offset: Option<usize>, tx: &mut Tx| match offset {
        Some(offset) => go_to_column(s, target, offset, column, down),
        None if tries > 0 => {
            tx.scroll_into_view(s.page_row_key(target.id));
            find_line(tx, target, column, down, tries - 1);
        }
        None => {}
    };
    tx.text_offset_on_edge_line(target.key(), down, column.x, found);
}

impl State {
    /// The cells in the row of a table that has the cell `target`.
    fn cells_beside(&self, target: Target) -> Vec<Target> {
        let page = self.page.as_ref().zip(self.doc.as_ref());
        page.map_or_else(Vec::new, |(page, doc)| page.row_of(doc.text(), target))
    }
}

/// Puts the caret in the row of a table that has the cell `target`, in the cell at the place across the page.
fn find_row(tx: &mut Tx, target: Target, column: Column, down: bool, tries: u32) {
    let found = move |s: &mut State, line: Option<TextLine>, tx: &mut Tx| match line {
        Some(_) => {
            // A point would not find a row that is out of view, and a scroll to one of its cells would move the table
            // sideways too. All is asked at once, since a question asked after an answer would come a frame later.
            let cells = s.cells_beside(target);
            let rects = Rc::new(RefCell::new(Vec::new()));
            let offsets = Rc::new(RefCell::new(Vec::new()));
            for cell in &cells {
                let rects = Rc::clone(&rects);
                let offsets = Rc::clone(&offsets);
                tx.read_layout(cell.key(), move |_: &mut State, rect, _| {
                    rects.borrow_mut().push(rect);
                });
                let found = move |_: &mut State, offset: Option<usize>, _: &mut Tx| {
                    offsets.borrow_mut().push(offset);
                };
                tx.text_offset_on_edge_line(cell.key(), down, column.x, found);
            }
            // The answers come in the order of the questions, so this one is the last.
            tx.read_layout(target.key(), move |s: &mut State, _, _| {
                let (rects, offsets) = (rects.borrow(), offsets.borrow());
                let answers = cells.iter().zip(rects.iter().zip(offsets.iter()));
                let found = answers.filter_map(|(cell, (rect, offset))| {
                    let [left, _, width, _] = (*rect)?;
                    let gap = (left - column.x).max(column.x - left - width).max(0.0);
                    Some((gap, left, *cell, (*offset)?))
                });
                let nearest = found.min_by(|(one, ..), (other, ..)| one.total_cmp(other));
                if let Some((_, left, cell, offset)) = nearest {
                    go_to_column(s, cell, offset, column, down);
                    // The table can scroll to the caret before the cell is laid out again.
                    if let Some(page) = &mut s.page {
                        page.follow_cell(cell, left);
                    }
                }
            });
        }
        None if tries > 0 => {
            tx.scroll_into_view(s.page_row_key(target.id));
            find_row(tx, target, column, down, tries - 1);
        }
        None => {}
    };
    tx.text_line(target.key(), 0, found);
}

/// Puts the caret at byte `offset` of a field. Where a line wraps, it is at the end of the line above
/// the break or at the start of the one below.
fn go_to_column(s: &mut State, target: Target, offset: usize, column: Column, is_line_end: bool) {
    s.on_page(|page, doc| {
        // An edit or another move came before the answer, whose places are gone.
        if page.column != Some(column.x) {
            return;
        }
        let Some(caret) = page.caret_at(doc.text(), target, offset) else {
            return;
        };
        let selected = column
            .anchor
            .map(|anchor| page.with_whole_tables(doc.text(), Selected { anchor, caret }));
        let started_in = page.start_block();
        page.go_to_target(doc.text(), target, caret);
        if let Some(selected) = selected {
            page.select(doc.text(), selected);
            page.started_in = started_in;
        }
        page.active.edit.affinity = if is_line_end {
            Affinity::Upstream
        } else {
            Affinity::Downstream
        };
        page.column = Some(column.x);
        page.take_focus();
    });
}

#[cfg(test)]
mod tests;
