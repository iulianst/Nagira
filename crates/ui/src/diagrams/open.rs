//! The last drawing of the diagram with the caret. It stays on the page while the code that an edit gave is drawn, so
//! that nothing flashes, and also if that code cannot be drawn.

use std::sync::Arc;

use nagira_markdown::flowchart;

use super::{Diagrams, Drawing, Failure, LIMITS, Picture, Shown, check};

/// The diagram that a drawing is of: the count of the page, and that of the visits of its caret to a block. The id of the
/// block does not say it, since the next one gets that of a diagram that is deleted.
pub(crate) type Owner = (u64, u64);

pub(super) struct Open {
    owner: Owner,
    code: Arc<str>,
    picture: Arc<Picture>,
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
}

impl Diagrams {
    /// The row of the diagram with the caret is built, and shows `shown` for its code. Gives the last drawing if that has
    /// to stay in its place.
    pub(crate) fn follow_open(&self, owner: Owner, code: &str, shown: &Shown) -> Option<Seen> {
        let mut open = self.open.borrow_mut();
        if let Shown::Picture(picture) = shown {
            let is_new = |open: &Open| open.owner != owner || !Arc::ptr_eq(&open.picture, picture);
            if open.as_ref().is_none_or(is_new) {
                *open = Some(Open {
                    owner,
                    code: Arc::from(code),
                    picture: picture.clone(),
                });
            }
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
        let has_no_box = flowchart::read(code, &LIMITS).is_ok_and(|chart| chart.boxes().is_empty());
        (!has_no_box).then(|| Seen {
            picture: open.picture.clone(),
            is_old: *open.code != *code,
            failure,
        })
    }

    /// The caret is where `owner` says now. Lets go of the last drawing of a diagram that it was on before.
    pub(crate) fn leave_open(&self, owner: Owner) {
        let mut open = self.open.borrow_mut();
        if open.as_ref().is_some_and(|open| open.owner != owner) {
            *open = None;
        }
    }
}
