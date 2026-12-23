//! The mouse on the page. A layer over the page takes it, because a drag has to go on outside the window
//! and after the block it began in is scrolled away.

use nagira_core::{BlockId, ByteRange, Replacement};
use rune::edit::EditCmd;
use rune::{Cursor, Drag, El, Phase, Pick, Picked, PointerEvent, TextHit, Tx, el};

use super::draw::{PAGE_KEY, Target};
use super::selected::Selected;
use super::{Page, Where, edit_of};
use crate::State;

/// How far the pointer goes with the button down before it selects, in points.
const SLOP: f32 = 3.0;

/// How far the page scrolls in a frame while the pointer is outside it, as a part of how far it is outside.
const SCROLL_PART: f32 = 0.2;

/// The most that the page scrolls in a frame, in points.
const SCROLL_MAX: f32 = 60.0;

/// What is under the pointer where no text is. The elements of the page say it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Under {
    /// The box of a task.
    Box(BlockId),
    /// A block without text of its own: a table or a rule.
    Block(BlockId),
    /// The space below the last block.
    End,
}

/// What the mouse does on the page.
#[derive(Clone, Debug, Default)]
pub(super) struct Mouse {
    under: Option<Under>,
    press: Option<Press>,
    is_down: bool,
    cursor: Cursor,
}

/// The last press of the button.
#[derive(Clone, Copy, Debug)]
struct Press {
    /// What stays selected during a drag: a place, a word or a block.
    anchor: ByteRange,
    /// What was pressed.
    found: ByteRange,
    grain: Grain,
    /// Where the caret goes, unless something is selected.
    aim: Option<Aim>,
}

/// What a drag selects by.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Grain {
    Letter,
    Word,
    Block,
}

/// Where a click puts the caret.
#[derive(Clone, Copy, Debug)]
enum Aim {
    At(u32),
    End,
    /// It stays, in a row that is not in the document.
    Stay,
}

impl Mouse {
    /// Follows an edit of the document.
    pub(super) fn follow(&mut self, made: &Replacement) {
        let Some(press) = &mut self.press else {
            return;
        };
        for range in [&mut press.anchor, &mut press.found] {
            let (start, end) = (made.moved(range.start), made.moved(range.end));
            *range = ByteRange::new(start, end.max(start));
        }
        if let Some(Aim::At(at)) = &mut press.aim {
            *at = made.moved(*at);
        }
    }
}

/// The layer over the page.
pub(crate) fn layer(page: &Page) -> El {
    let edge = Some(0.0);
    el().key("page-mouse")
        .pin(edge, edge, edge, edge)
        .cursor(page.mouse.cursor)
        .wheel_passes_below()
        .preserve_focus_on_press(true)
        .on_drag(drag)
        .on_pointer_move_local(hover)
}

/// The pointer is a hand over the box of a task.
fn hover(_: &mut State, at: PointerEvent, tx: &mut Tx) {
    let (x, y) = (at.window_x, at.window_y);
    tx.element_at_in_with(PAGE_KEY, x, y, Pick::new(), |s: &mut State, hit, _| {
        let is_box = matches!(under(hit.as_ref()), Some(Under::Box(_)));
        if let Some(page) = &mut s.page {
            page.mouse.cursor = if is_box {
                Cursor::Pointer
            } else {
                Cursor::Text
            };
        }
    });
}

fn under(hit: Option<&Picked>) -> Option<Under> {
    hit?.data::<Under>().copied()
}

/// Asks what is at a point. The answer for the text comes after the one for what is not text, in the same
/// frame. One asked for in an answer would come a frame later, after the next move.
fn find(
    tx: &mut Tx,
    [x, y]: [f32; 2],
    then: impl FnOnce(&mut State, Option<TextHit>, &mut Tx) + Send + 'static,
) {
    tx.element_at_in_with(PAGE_KEY, x, y, Pick::new(), |s: &mut State, hit, _| {
        if let Some(page) = &mut s.page {
            page.mouse.under = under(hit.as_ref());
        }
    });
    tx.text_at_in(PAGE_KEY, x, y, true, then);
}

fn drag(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    let point = drag.window_point();
    if drag.phase == Phase::Down {
        let grain = match drag.clicks {
            0 | 1 => Grain::Letter,
            2 => Grain::Word,
            _ => Grain::Block,
        };
        let has_shift = drag.press_mods().shift;
        drag.data = 0.0;
        if let Some(page) = &mut s.page {
            page.mouse.press = None;
            page.mouse.is_down = true;
        }
        find(tx, point, move |s, hit, tx| {
            press(s, hit, point, grain, has_shift, tx);
        });
        return;
    }
    let is_over = drag.phase == Phase::Up;
    if drag.dx.abs().max(drag.dy.abs()) > SLOP {
        drag.data = 1.0;
    }
    if drag.data > 0.0 {
        let point = keep_inside(drag, is_over, tx);
        find(tx, point, |s, hit, _| extend(s, hit.as_ref()));
    }
    if is_over {
        // Also a question, so that it is answered after the ones before it.
        find(tx, point, |s, _, tx| release(s, tx));
    }
}

/// The nearest point on the page. The page scrolls while the pointer is above or below it.
fn keep_inside(drag: &Drag, is_over: bool, tx: &mut Tx) -> [f32; 2] {
    let [x, y] = drag.window_point();
    let top = y - drag.y;
    let bottom = top + drag.h;
    let outside = (y - bottom).max(0.0) + (y - top).min(0.0);
    if outside != 0.0 && !is_over {
        let step = (outside * SCROLL_PART).clamp(-SCROLL_MAX, SCROLL_MAX);
        tx.scroll_by_f64("doc", None, Some(f64::from(step)));
        tx.drag_repeat_next_frame();
    }
    [x, y.clamp(top + 1.0, (bottom - 1.0).max(top + 1.0))]
}

/// The button went down at `point`.
fn press(
    s: &mut State,
    hit: Option<TextHit>,
    [x, y]: [f32; 2],
    grain: Grain,
    has_shift: bool,
    tx: &mut Tx,
) {
    let under = s.page.as_ref().and_then(|page| page.mouse.under);
    if let Some(Under::Box(id)) = under {
        press_box(s, tx, id);
        return;
    }
    let line = hit.as_ref().map(TextHit::rect);
    let is_beside = |[_, top, _, height]: &[f32; 4]| *top <= y && y <= top + height;
    let hit = match (under, line) {
        // Above or below the text, the answer is its start or its end. A click goes to the nearest
        // letter.
        (None, Some(line)) if !is_beside(&line) => {
            let [_, top, _, height] = line;
            let y = y.clamp(top + 1.0, (top + height - 1.0).max(top + 1.0));
            tx.text_at_in(PAGE_KEY, x, y, true, move |s: &mut State, hit, tx| {
                press_at(s, hit.as_ref(), grain, has_shift, tx);
            });
            return;
        }
        _ => hit,
    };
    press_at(s, hit.as_ref(), grain, has_shift, tx);
}

/// Checks the box of a task, or clears it. The caret stays.
fn press_box(s: &mut State, tx: &mut Tx, id: BlockId) {
    s.when_written(tx, move |s, _| {
        s.on_page(|page, doc| {
            page.toggle_box(doc, id);
            page.take_focus();
        });
    });
}

fn press_at(s: &mut State, hit: Option<&TextHit>, grain: Grain, has_shift: bool, tx: &mut Tx) {
    s.on_page(|page, doc| page.start_press(doc.text(), hit, grain, has_shift));
    // Text that is written first moves the place, which the press follows.
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| page.show_press(doc.text()));
    });
}

fn extend(s: &mut State, hit: Option<&TextHit>) {
    if s.is_composing() {
        return;
    }
    s.on_page(|page, doc| page.extend(doc.text(), hit));
}

fn release(s: &mut State, tx: &mut Tx) {
    s.when_written(tx, |s, _| {
        s.on_page(|page, doc| page.release(doc.text()));
    });
}

impl Page {
    fn start_press(&mut self, text: &str, hit: Option<&TextHit>, grain: Grain, has_shift: bool) {
        let Some((found, aim)) = self.found(text, hit, grain) else {
            return;
        };
        let start = self.ends().anchor;
        let is_click = grain == Grain::Letter && !has_shift;
        self.mouse.press = Some(Press {
            anchor: if has_shift {
                ByteRange::new(start, start)
            } else {
                found
            },
            found,
            grain,
            aim: is_click.then_some(aim),
        });
    }

    /// Shows what was pressed. The caret waits for the release if a row opens or closes with it.
    fn show_press(&mut self, text: &str) {
        let Some(press) = self.mouse.press else {
            return;
        };
        if !self.mouse.is_down {
            self.release(text);
        } else if let Some(aim) = press.aim {
            let is_piece = |place| matches!(place, Where::Piece(_));
            if let Aim::At(at) = aim
                && is_piece(self.active.place)
                && is_piece(self.place_of(text, at))
            {
                self.set_caret(text, at);
            }
        } else {
            self.extend_to(press.found);
        }
        self.take_focus();
    }

    /// Selects to what is under the pointer.
    fn extend(&mut self, text: &str, hit: Option<&TextHit>) {
        let grain = self.mouse.press.map(|press| press.grain);
        let found = grain.and_then(|grain| self.found(text, hit, grain));
        if let Some((found, _)) = found {
            self.extend_to(found);
        }
    }

    fn extend_to(&mut self, found: ByteRange) {
        let Some(press) = &mut self.mouse.press else {
            return;
        };
        press.aim = None;
        let ByteRange { start, end } = press.anchor;
        let selected = if found.start < start {
            Selected {
                anchor: end,
                caret: found.start,
            }
        } else {
            Selected {
                anchor: start,
                caret: found.end.max(end),
            }
        };
        self.select(selected);
    }

    fn release(&mut self, text: &str) {
        self.mouse.is_down = false;
        let Some(press) = self.mouse.press else {
            return;
        };
        match press.aim {
            Some(Aim::At(at)) => self.set_caret(text, at),
            Some(Aim::End) => self.set_caret_at_end(text),
            Some(Aim::Stay) => {}
            None => self.settle(text),
        }
        self.take_focus();
    }

    /// What is at the point asked about last, and where a click there puts the caret.
    fn found(&self, text: &str, hit: Option<&TextHit>, grain: Grain) -> Option<(ByteRange, Aim)> {
        match self.mouse.under {
            Some(Under::Block(id)) => {
                let piece = self.ids.iter().position(|other| *other == id)?;
                let block = self.bounds(text, piece)?;
                return Some((block, Aim::At(self.split.pieces[piece].content.start)));
            }
            Some(Under::End) => {
                let last = self.split.pieces.len().checked_sub(1)?;
                let end = self.bounds(text, last)?.end;
                return Some((ByteRange::new(end, end), Aim::End));
            }
            Some(Under::Box(_)) | None => {}
        }
        let hit = hit?;
        let target = Target::of_key(hit.key()?)?;
        let Some(at) = self.caret_at(text, target, hit.offset()) else {
            let caret = self.caret();
            return Some((ByteRange::new(caret, caret), Aim::Stay));
        };
        let place = Aim::At(at);
        let piece = self.ids.iter().position(|other| *other == target.id);
        let Some(piece) = piece.filter(|_| grain != Grain::Letter) else {
            return Some((ByteRange::new(at, at), place));
        };
        let (start, field) = self.field_at(text, Where::Piece(piece));
        let mut edit = edit_of(&field);
        if grain == Grain::Word {
            edit.set_caret(hit.offset());
            edit.apply_command(EditCmd::SelectWord, None, true, None, 0);
        } else {
            edit.set_selection(0, field.text.len());
        }
        let (from, to) = edit.range();
        Some((
            ByteRange::new(start + from as u32, start + to as u32),
            place,
        ))
    }
}

#[cfg(test)]
pub(super) mod tests;
