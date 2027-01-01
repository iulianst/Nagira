//! The last drawing of the diagram with the caret. It stays on the page while the code that an edit gave is drawn, so
//! that nothing flashes, and also if that code cannot be drawn.

use std::mem;
use std::sync::Arc;

use nagira_markdown::flowchart::{self, Unread};

use super::{Diagrams, Drawing, Failure, LIMITS, Picture, Shown, check};

/// The diagram that a drawing is of: the count of the page, and that of the visits of its caret to a block. The id of the
/// block does not say it, since the next one gets that of a diagram that is deleted.
pub(crate) type Owner = (u64, u64);

pub(super) struct Open {
    pub(super) owner: Owner,
    pub(super) code: Arc<str>,
    pub(super) picture: Arc<Picture>,
    room: Room,
    /// How far the drawing is moved to the right in its room, in points, so that the selected part stays in its place.
    shift: f32,
    /// The name of the box that was selected last, of those in the drawing.
    held: Option<Box<str>>,
}

/// The room for a drawing on the page.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    /// In points.
    pub(crate) width: f32,
    /// The zoom of the page.
    pub(crate) scale: f32,
}

/// The diagram with the caret gets another drawing.
pub(crate) struct Swap {
    pub(crate) old: Seen,
    pub(crate) new: Seen,
    pub(crate) room: Room,
    pub(crate) shift: f32,
    /// The box that was selected last in the old drawing.
    pub(crate) held: Option<Box<str>>,
}

/// The drawing that is seen of the diagram with the caret.
pub(crate) struct Seen {
    pub(crate) picture: Arc<Picture>,
    /// Whether it is of older code than the diagram has now.
    pub(crate) is_old: bool,
    /// Why the code of now has no drawing.
    pub(crate) failure: Option<Failure>,
}

impl Seen {
    /// The drawing of the code of now.
    pub(crate) fn now(picture: Arc<Picture>) -> Self {
        Self {
            picture,
            is_old: false,
            failure: None,
        }
    }

    /// A drawing of older code.
    pub(crate) fn last(picture: Arc<Picture>) -> Self {
        Self {
            is_old: true,
            ..Self::now(picture)
        }
    }
}

impl Diagrams {
    /// The row of the diagram with the caret is built in this room, and shows `shown` for its code. Gives the last drawing
    /// if that has to stay in its place.
    pub(crate) fn follow_open(
        &self,
        owner: Owner,
        code: &str,
        shown: &Shown,
        room: Room,
    ) -> Option<Seen> {
        let mut open = self.open.borrow_mut();
        if let Some(open) = open.as_mut().filter(|open| open.owner == owner) {
            open.room = room;
        }
        if let Shown::Picture(picture) = shown {
            let is_new = |open: &Open| open.owner != owner || !Arc::ptr_eq(&open.picture, picture);
            if open.as_ref().is_none_or(is_new) {
                let last = open.take().filter(|open| open.owner == owner);
                *open = Some(Open {
                    owner,
                    code: Arc::from(code),
                    picture: picture.clone(),
                    room,
                    shift: last.as_ref().map_or(0.0, |open| open.shift),
                    held: last.and_then(|open| open.held),
                });
            }
            return None;
        }
        if has_no_box(code) {
            // Nor does it come back with the next box.
            *open = None;
            return None;
        }
        drop(open);
        self.seen(owner, code)
    }

    /// The drawing that is seen of the diagram with the caret, which has the code `code` now.
    pub(crate) fn seen(&self, owner: Owner, code: &str) -> Option<Seen> {
        let entries = self.entries.borrow();
        let failure = match entries.get(code).map(|entry| &entry.drawing) {
            Some(Drawing::Ready(_, picture)) => {
                return Some(Seen::now(picture.clone()));
            }
            Some(Drawing::Failed(failure)) => Some(failure.clone()),
            // What the engine may not get has no entry.
            _ => check(code).err(),
        };
        let open = self.open.borrow();
        let open = open.as_ref().filter(|open| open.owner == owner)?;
        // The last drawing would show a box that is no more.
        (!has_no_box(code)).then(|| Seen {
            picture: open.picture.clone(),
            is_old: *open.code != *code,
            failure,
        })
    }

    /// Takes the drawing of the code of now in place of the last one of the diagram with the caret, before the page is
    /// built with it. If that is not there, it is the one that came last. `None` if the page shows that already.
    pub(crate) fn swap_open(&self, owner: Owner, code: &str) -> Option<Swap> {
        let latest = self.take_latest();
        let of_now = self.picture(code).map(|new| (Arc::from(code), new));
        let of_latest = || latest.and_then(|code| Some((code.clone(), self.picture(&code)?)));
        let (new_code, new) = of_now.or_else(of_latest)?;
        let mut open = self.open.borrow_mut();
        let open = open.as_mut().filter(|open| open.owner == owner)?;
        if Arc::ptr_eq(&open.picture, &new) {
            return None;
        }
        let seen = |picture, own: &str| Seen {
            picture,
            is_old: *own != *code,
            failure: None,
        };
        let old_code = mem::replace(&mut open.code, new_code);
        let old = mem::replace(&mut open.picture, new.clone());
        Some(Swap {
            old: seen(old, &old_code),
            new: seen(new, &open.code),
            room: open.room,
            shift: open.shift,
            held: open.held.clone(),
        })
    }

    /// How far the drawing of the diagram with the caret is moved to the right.
    pub(crate) fn shift(&self, owner: Owner) -> f32 {
        let open = self.open.borrow();
        let open = open.as_ref().filter(|open| open.owner == owner);
        open.map_or(0.0, |open| open.shift)
    }

    /// Moves the drawing of the diagram with the caret.
    pub(crate) fn set_shift(&self, owner: Owner, shift: f32) {
        let mut open = self.open.borrow_mut();
        if let Some(open) = open.as_mut().filter(|open| open.owner == owner) {
            open.shift = shift;
        }
    }

    /// The box `name` of the last drawing is selected, or no box.
    pub(crate) fn hold_box(&self, name: Option<Box<str>>) {
        if let Some(open) = &mut *self.open.borrow_mut() {
            open.held = name;
        }
    }
}

/// Whether this is the code of a flowchart without a box, or none at all.
pub(super) fn has_no_box(code: &str) -> bool {
    match flowchart::read(code, &LIMITS) {
        Ok(chart) => chart.boxes().is_empty(),
        Err(unread) => unread == Unread::Empty,
    }
}
