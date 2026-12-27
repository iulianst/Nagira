//! The box that shows where a link leads, before a click on it.

use nagira_core::links::{ShownAddress, shown_address};
use rune::tok::{self, type_};
use rune::{Direction, El, PointerEvent, Tx, row, text};

use super::open::target;
use crate::State;
use crate::mode::Mode;
use crate::style::{BORDER_WIDTH, PANEL_RADIUS};

/// How high the corner is that the box takes, in points. While the mouse is there, the box is at the right.
pub(crate) const CORNER_HEIGHT: f32 = 40.0;
/// Space beside the address in the box, in points.
const PAD_X: f32 = 8.0;
/// Space above and below it, in points.
const PAD_Y: f32 = 4.0;

/// The links that the mouse and the keyboard are on.
#[derive(Debug, Default)]
pub(crate) struct Pointed {
    is_mouse_in_corner: bool,
    hovered: Option<Shown>,
    focused: Option<Shown>,
}

/// A link that the box is for.
#[derive(Debug)]
struct Shown {
    address: ShownAddress,
    source: Source,
}

/// The element that tells of its links, in the document that it was built for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Source {
    /// Its item and cell.
    pub(super) at: (usize, Option<usize>),
    /// Whether it is a picture that is a link, and not a text with links.
    pub(super) is_picture: bool,
    /// `items_revision` of the document.
    pub(super) revision: u64,
}

/// What is on a link.
#[derive(Clone, Copy, Debug)]
pub(super) enum By {
    Mouse,
    Keys,
}

/// Takes from `source` that the mouse or the keyboard is on its link to `dest` now, or on none. The element that is
/// entered can tell so before the one that is left does, so each takes back only what it told itself.
pub(super) fn point(s: &mut State, source: Source, by: By, dest: Option<&str>) {
    if source.revision != s.items_revision {
        return;
    }
    let shown = dest.map(|dest| Shown {
        address: shown_address(&target(s, dest).address),
        source,
    });
    let slot = match by {
        By::Mouse => &mut s.pointed.hovered,
        By::Keys => &mut s.pointed.focused,
    };
    if shown.is_some() || slot.as_ref().is_some_and(|old| old.source == source) {
        *slot = shown;
    }
}

/// Follows the mouse over the document area. That draws only when it moves a box.
pub(crate) fn track_mouse(s: &mut State, at: PointerEvent, tx: &mut Tx) {
    let is_in_corner = at.x < at.w / 2.0 && at.y > at.h - CORNER_HEIGHT;
    let was_in_corner = std::mem::replace(&mut s.pointed.is_mouse_in_corner, is_in_corner);
    if is_in_corner == was_in_corner || current(s).is_none() {
        tx.live_only();
    }
}

/// The link that the box is for now: one of the shown document, in Read mode. That of the mouse comes first.
fn current(s: &State) -> Option<&Shown> {
    let pointed = [&s.pointed.hovered, &s.pointed.focused];
    let mut links = pointed
        .into_iter()
        .flatten()
        .filter(|shown| shown.source.revision == s.items_revision);
    links.next().filter(|_| s.mode == Mode::Read)
}

/// The box, while the mouse or the keyboard is on a link of the shown document in Read mode.
pub(crate) fn box_el(s: &State, t: &tok::Theme) -> Option<El> {
    let ShownAddress { site, rest } = &current(s)?.address;
    let part = |key: &str, part: &str| {
        text(part.to_owned())
            .key(key)
            .font(type_::LABEL)
            .color(t.text_secondary)
            .max_lines(1)
    };
    let edge = Some(0.0);
    let (left, right) = if s.pointed.is_mouse_in_corner {
        (None, edge)
    } else {
        (edge, None)
    };
    let shape = row()
        .key("link-box")
        .inert()
        .pin(left, None, right, edge)
        .max_w_full()
        .px(PAD_X)
        .py(PAD_Y)
        .radius(PANEL_RADIUS)
        .fill(t.card)
        .border(BORDER_WIDTH, t.separator);
    Some(if site.is_empty() {
        shape.child(part("link-box-rest", rest).truncate_middle())
    } else {
        shape
            // It keeps its width, up to that of the box, so what follows it is cut first.
            .child(
                part("link-box-site", site)
                    .truncate_head()
                    // A site without its start can begin with a letter of Hebrew, and its end would come to the left.
                    .dir(Direction::Ltr)
                    .max_w_full()
                    .shrink_by(0.0),
            )
            .child(part("link-box-rest", rest).truncate())
    })
}

#[cfg(test)]
mod tests;
