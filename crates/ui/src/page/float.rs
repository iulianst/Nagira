//! The panel for what is edited on the page. It floats over the page, below what it belongs to, and stays whole in the
//! page area.

use std::ops::Range;
use std::sync::Arc;

use rune::tok::Theme;
use rune::{El, Live, Tx, col};

use super::Page;
use super::diagram::note;
use crate::State;
use crate::dialog::styled;
use crate::style::PANEL_RADIUS;
use crate::view::{PAGE_PAD_X, PAGE_WIDTH};

/// How far the panel is from what it belongs to, and from the edges of the page area, in points.
const GAP: f32 = 8.0;

/// The key of the panel.
const KEY: &str = "page-float";

/// Where the panel is until its place is known: out of sight, but there for the keyboard.
const UNSEEN: [f32; 2] = [-10_000.0, 0.0];

/// The panel of a page.
#[derive(Clone, Debug)]
pub(crate) struct Float {
    /// What it shows, while something is edited in it. Without that it shows what there is to say about a diagram.
    pub(super) inner: Option<fn(&State, &Theme) -> El>,
    /// The page area and what the panel belongs to, as `[x, y, width, height]` in the window. From the last frame.
    area: [f32; 4],
    /// Not known until the row is built and has said where it is.
    row: Option<[f32; 4]>,
    /// Not known until the open panel was drawn once.
    size: Option<[f32; 2]>,
    /// The rows of the page that are in view, once that is known.
    in_view: Option<Range<usize>>,
    /// How far the panel is from the corner that the gap leaves of the page area. The view does not read it, so nothing
    /// is built again in a scroll.
    at: Arc<Live<[f32; 2]>>,
}

impl Default for Float {
    fn default() -> Self {
        Self {
            inner: None,
            area: [0.0; 4],
            row: None,
            size: None,
            in_view: None,
            at: Arc::new(Live::new(UNSEEN)),
        }
    }
}

/// The panel over the page, if it is open.
pub(crate) fn layer(s: &State, t: &Theme) -> Option<El> {
    let float = &s.page.as_ref()?.float;
    let inner = match float.inner {
        Some(inner) => Some(inner(s, t)),
        None => note::panel(s, t),
    };
    let Some(inner) = inner else {
        // It opens out of sight again.
        float.at.set(UNSEEN);
        return None;
    };
    // The panel of another page says anew where it is.
    let key = format!("{KEY}-{}", s.page_count);
    Some(el(float, t, inner).key(key))
}

/// Where the panel goes, in the page area: below what is edited, or above. `caret` is where the caret is from top to
/// bottom.
pub(super) fn place(area: [f32; 4], row: [f32; 4], size: [f32; 2], caret: f32) -> [f32; 2] {
    let [left, top, width, height] = area;
    let first = [left + GAP, top + GAP];
    // A panel larger than the area begins at its edge.
    let last = [
        (left + width - GAP - size[0]).max(first[0]),
        (top + height - GAP - size[1]).max(first[1]),
    ];
    let above = row[1] - GAP - size[1];
    let below = row[1] + row[3] + GAP;
    let is_near_end = caret - first[1] > last[1] + size[1] - caret;
    let y = if below <= last[1] {
        below
    } else if above >= first[1] {
        above
    } else if is_near_end {
        first[1]
    } else {
        last[1]
    };
    [row[0].clamp(first[0], last[0]), y.clamp(first[1], last[1])]
}

/// The panel with `inner`, at its place. While something is edited in it, it holds the page's own field.
fn el(float: &Float, t: &Theme, inner: El) -> El {
    let panel = styled(col(), t)
        .key(KEY)
        .radius(PANEL_RADIUS)
        .max_w_full()
        .max_h_full()
        .live_offset(&*float.at)
        .on_layout_tx(|s: &mut State, [_, _, width, height], tx| {
            follow(s, tx, |float| float.size = Some([width, height]));
        })
        .on_unmount(|s: &mut State, tx| forget(s, tx, |float| float.size = None))
        .child(inner);
    // A note leaves the mouse to what it covers.
    let panel = if float.inner.is_some() {
        panel
            // It takes the press, so that the page does not. That makes no button of it.
            .on_press(|_: &mut State, _: &mut Tx| {})
            // The field in it keeps the keyboard.
            .preserve_focus_on_press(true)
            // A field in it would keep the wheel, so the panel names what scrolls.
            .wheel_scrolls("doc")
    } else {
        panel
    };
    let edge = Some(GAP);
    rune::el()
        .pin(edge, edge, edge, edge)
        .items_start()
        .on_layout_tx(|s: &mut State, [x, y, width, height], tx| {
            let area = [x - GAP, y - GAP, width + 2.0 * GAP, height + 2.0 * GAP];
            follow(s, tx, |float| float.area = area);
        })
        .child(panel.role("group"))
}

/// `row` of the page, which the panel belongs to.
pub(super) fn owner(row: El) -> El {
    row.on_layout_tx(|s: &mut State, row, tx| follow(s, tx, |float| float.row = Some(row)))
        .on_unmount(|s: &mut State, tx| forget(s, tx, |float| float.row = None))
}

fn follow(s: &mut State, tx: &mut Tx, change: impl FnOnce(&mut Float)) {
    // Only the panel moves with it, by a live value.
    tx.live_only();
    if let Some(page) = &mut s.page {
        change(&mut page.float);
        page.place_float();
    }
}

/// What is gone says no more where it is. The panel stays.
fn forget(s: &mut State, tx: &mut Tx, change: impl FnOnce(&mut Float)) {
    tx.live_only();
    if let Some(page) = &mut s.page {
        change(&mut page.float);
    }
}

/// The rows of the page that are in view, now that others are. Says whether the page has to be drawn again.
pub(super) fn show_rows(s: &mut State, rows: Range<usize>) -> bool {
    if let Some(page) = &mut s.page {
        page.float.in_view = Some(rows);
        page.place_float();
    }
    false
}

/// Where the text of the page begins from left to right. It is in the middle of the page area.
fn text_start([left, _, width, _]: [f32; 4]) -> f32 {
    left + (width - PAGE_WIDTH).max(0.0) / 2.0 + PAGE_PAD_X
}

impl Page {
    /// Puts the panel in its place after something moved. One that just opened stays out of sight until its size is known:
    /// a scroll that is under way would show it in the wrong place.
    fn place_float(&self) {
        let float = &self.float;
        let Some(size) = float.size else {
            return;
        };
        let [left, top, _, height] = float.area;
        let edge = |y| Some([text_start(float.area), y, 0.0, 0.0]);
        // A row far out of view is not built, and cannot say where it is. A scroll does not tell it either, as a zoom
        // scrolls too.
        let row = match (self.active.place.piece(), &float.in_view) {
            (Some(own), Some(rows)) if own < rows.start => edge(top),
            (Some(own), Some(rows)) if own >= rows.end => edge(top + height),
            _ => float.row,
        };
        // One that has just come into view says in the next frame where it is. Until then the panel stays.
        let Some(row) = row else {
            return;
        };
        if float.inner.is_none() && (row[1] + row[3] <= top || top + height <= row[1]) {
            // A note goes out of view with its diagram.
            float.at.set(UNSEEN);
            return;
        }
        // Until the drawing has a caret of its own, the start of the row stands for it.
        let [x, y] = place(float.area, row, size, row[1]);
        float.at.set([x - left - GAP, y - top - GAP]);
    }
}

#[cfg(test)]
mod tests;
