//! Holds the selected part in its place on the screen when the diagram gets another drawing: the page scrolls in height. In
//! width a diagram that is too wide scrolls, and another one is moved within the room beside it.

use std::cell::Cell;
use std::rc::Rc;

use nagira_markdown::flowchart::ChartPart;
use rune::Tx;

use super::draw::part_in;
use super::find::middle_of;
use crate::State;
use crate::diagrams::{BoxPlace, Places, Swap};
use crate::view::diagrams::{Lay, scroll_key};

type Point = [f32; 2];

/// What is less than this is no move, in points. A scroll by nothing would stop one that the wheel started.
const LEAST_MOVE: f32 = 0.01;

/// What brings a part back in width, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Across {
    /// How far the drawing is moved to the right.
    shift: f32,
    /// How far it is scrolled.
    scrolled: f32,
}

/// How to have the left edge of a drawing at `left` in its room, or as near to that as it goes. `free` is that of its
/// [`Lay`].
fn across(left: f32, free: f32) -> Across {
    if free < 0.0 {
        Across {
            shift: 0.0,
            scrolled: (-left).clamp(0.0, -free),
        }
    } else {
        Across {
            shift: left.clamp(0.0, free),
            scrolled: 0.0,
        }
    }
}

impl State {
    /// Holds the selected part, or scrolls to it, once there is another drawing. Each poll asks, so it is before the page is
    /// built: one can have arrived, or be there since an edit gave a code that was drawn before.
    pub(crate) fn follow_part(&mut self, has_arrived: bool, tx: &mut Tx) {
        if has_arrived {
            self.reveal_part(tx);
        }
        self.hold_part(tx);
    }

    /// If the diagram with the selected part gets another drawing, has that shown and the part held in its place. Returns
    /// whether anything is held.
    pub(super) fn hold_part(&self, tx: &mut Tx) -> bool {
        let Some((page, doc)) = self.page.as_ref().zip(self.doc.as_ref()) else {
            return false;
        };
        let Some((own, (id, code))) = page.own_part().zip(page.part_code(doc.text())) else {
            return false;
        };
        let owner = self.diagram_owner();
        let Some(swap) = self.diagrams.swap_open(owner, &code) else {
            return false;
        };
        // Else the labels of the old drawing would fade.
        tx.instant();
        let Some([was, is]) = held_points(&swap, own.part, &code) else {
            return false;
        };
        let lay = |size| Lay::of(size, swap.room);
        let (before, after) = (lay(swap.old.picture.size), lay(swap.new.picture.size));
        let [x, y] = [0, 1].map(|side| was[side] * before.scale - is[side] * after.scale);
        let view = Rc::new(Cell::new(None));
        let found = view.clone();
        tx.read_layout("doc", move |_: &mut Self, doc, _| found.set(doc));
        tx.read_layout(self.page_row_key(id), move |_: &mut Self, row, tx| {
            // Out of view it can still be built, and a scroll would only move what is seen.
            let is_in_view = row
                .zip(view.get())
                .is_some_and(|(row, view)| row[1] < view[1] + view[3] && view[1] < row[1] + row[3]);
            if is_in_view && y.abs() > LEAST_MOVE {
                tx.scroll_by_f64("doc", None, Some(f64::from(-y)));
            }
        });
        let key = scroll_key(id);
        tx.read_scroll_offset(key.clone(), move |s: &mut Self, scroll, tx| {
            let was = scroll.map_or(0.0, |scroll| scroll.offset[0]);
            let left = before.shift(swap.shift) - was + x;
            let Across { shift, scrolled } = across(left, after.free);
            s.diagrams.set_shift(owner, shift);
            if after.free < 0.0 && (scrolled - was).abs() > LEAST_MOVE {
                tx.scroll_to_x(key, scrolled);
            }
        });
        true
    }
}

/// Where what is held is in the old drawing and in the new one: the selected part. If the old one lacks that, it is the box
/// that was selected before.
fn held_points(swap: &Swap, part: ChartPart, code: &str) -> Option<[Point; 2]> {
    let (old, new) = (
        swap.old.picture.places.as_ref()?,
        swap.new.picture.places.as_ref()?,
    );
    let [was, is] = [&swap.old, &swap.new].map(|seen| part_in(seen, part, code));
    let own = was.zip(is).and_then(|(was, is)| points(old, was, new, is));
    own.or_else(|| {
        let name = swap.held.as_ref()?;
        let corner = |places: &Places| {
            let mut boxes = places.boxes.iter().flatten();
            boxes.find(|own| own.name == *name).map(corner_of)
        };
        Some([corner(old)?, corner(new)?])
    })
}

/// The left upper corner of a box, or of the text of an arrow. If that has none in one of the drawings, its middle.
fn points(old: &Places, was: ChartPart, new: &Places, is: ChartPart) -> Option<[Point; 2]> {
    let corner = |places: &Places, part| match part {
        ChartPart::Box(number) => {
            let own = places.boxes.get(number as usize)?.as_ref();
            own.map(corner_of)
        }
        ChartPart::Arrow(number) => {
            let text = places.arrows.get(number as usize)?.text.as_ref();
            text.map(|text| [text.rect[0], text.rect[1]])
        }
    };
    if let Some(corners) = corner(old, was).zip(corner(new, is)) {
        return Some(corners.into());
    }
    let middles = middle_of(old, was).zip(middle_of(new, is));
    middles.map(Into::into)
}

fn corner_of(own: &BoxPlace) -> Point {
    [own.rect[0], own.rect[1]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagrams::{Room, Seen};
    use crate::page::diagram::tests::drawn;

    #[test]
    fn in_a_drawing_of_older_code_the_part_is_found_by_its_name() {
        let rt = drawn("```mermaid\nflowchart LR\nA[One]\nB[Two]\n```\n");
        let drawing = rt.state.diagrams.picture("flowchart LR\nA[One]\nB[Two]");
        let drawing = drawing.expect("a drawing");
        let second = drawing.places.as_ref().and_then(|own| own.boxes[1].clone());
        let corner = corner_of(&second.expect("B"));
        let swap = Swap {
            old: Seen::last(drawing.clone()),
            new: Seen::last(drawing),
            room: Room {
                width: 600.0,
                scale: 1.0,
            },
            shift: 0.0,
            held: None,
        };
        // A is deleted since, so B is the first one now.
        let held = held_points(&swap, ChartPart::Box(0), "flowchart LR\nB[Two]");
        assert_eq!(held, Some([corner, corner]));
    }

    #[test]
    fn what_moves() {
        for (left, free, shift, scrolled) in [
            // Room on both sides, up to the end of it, and none on the left.
            (30.0, 100.0, 30.0, 0.0),
            (130.0, 100.0, 100.0, 0.0),
            (-30.0, 100.0, 0.0, 0.0),
            // One that fills its room.
            (30.0, 0.0, 0.0, 0.0),
            // One that scrolls, up to each end.
            (-30.0, -100.0, 0.0, 30.0),
            (-130.0, -100.0, 0.0, 100.0),
            (30.0, -100.0, 0.0, 0.0),
        ] {
            let expected = Across { shift, scrolled };
            assert_eq!(across(left, free), expected, "{left} in {free}");
        }
    }
}
