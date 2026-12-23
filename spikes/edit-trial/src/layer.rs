//! A see-through layer over the page that takes the mouse. A press on it goes on as a drag wherever the
//! pointer is, also when the block it began in is no longer drawn.

use rune::{Cursor, Cx, Drag, El, Phase, Pick, PointerEvent, PointerPress, Tx, el};

use crate::page::{self, PAGE_KEY, Page, Place, field_key};

pub const LAYER_KEY: &str = "layer";
/// How far the page scrolls in a frame while the pointer is above or below it, in points.
const SCROLL_STEP: f64 = 20.0;

/// What the layer does with the mouse.
#[derive(Clone, Debug, Default)]
pub struct Mouse {
    /// Where the selection being dragged began.
    anchor: Option<Place>,
    /// Whether the last press was on a task box.
    is_on_box: bool,
    pub cursor: Cursor,
    /// How many clicks the last press was.
    pub clicks: u32,
    /// The block of the last right-click.
    pub menu_at: Option<u64>,
}

/// What is drawn at a point, told by the element itself.
pub struct Task(pub u64);

/// The page under the layer.
#[must_use]
pub fn view(page: &Page, cx: &mut Cx<Page>) -> El {
    let edge = Some(0.0);
    let layer = el()
        .key(LAYER_KEY)
        .pin(edge, edge, edge, edge)
        .cursor(page.mouse.cursor)
        .wheel_passes_below()
        .preserve_focus_on_press(true)
        .on_drag(drag)
        .on_pointer_move_local(hover)
        .on_secondary_press(secondary);
    el().w_full()
        .h_full()
        .child(page::view(page, cx))
        .child(layer)
}

fn drag(page: &mut Page, drag: &mut Drag, tx: &mut Tx) {
    let [x, y] = drag.window_point();
    if drag.phase == Phase::Down {
        page.mouse.anchor = None;
        page.mouse.clicks = drag.clicks;
        page.mouse.is_on_box = false;
        // Both at once: what is asked for in an answer comes a frame later, after the first moves.
        tx.element_at_in(PAGE_KEY, x, y, |page: &mut Page, found, _| {
            if let Some(Task(id)) = found.as_ref().and_then(|found| found.data::<Task>()) {
                page.checked ^= 1 << id;
                page.mouse.is_on_box = true;
            }
        });
        press(tx, x, y);
        return;
    }
    let top = drag.window_point()[1] - drag.y;
    let below = top + drag.h;
    if y < top || y > below {
        let step = if y < top { -SCROLL_STEP } else { SCROLL_STEP };
        tx.scroll_by_f64(PAGE_KEY, None, Some(step));
    }
    let is_over = drag.phase == Phase::Up;
    if !is_over {
        tx.drag_repeat_next_frame();
    }
    let y = y.clamp(top + 1.0, below - 1.0);
    tx.text_at_in(PAGE_KEY, x, y, true, move |page: &mut Page, hit, tx| {
        let hit = hit.and_then(|hit| Some((id_of(hit.key()?)?, hit.offset())));
        if let (Some(anchor), Some(hit)) = (page.mouse.anchor, hit) {
            page.hold(anchor, hit);
            if is_over && page.held.is_some() {
                activate(page, hit, tx);
            }
        }
    });
}

fn press(tx: &mut Tx, x: f32, y: f32) {
    tx.text_at_in(PAGE_KEY, x, y, true, |page: &mut Page, hit, tx| {
        let hit = hit.and_then(|hit| Some((id_of(hit.key()?)?, hit.offset())));
        if let Some(hit) = hit.filter(|_| !page.mouse.is_on_box) {
            page.held = None;
            page.mouse.anchor = Some(hit);
            activate(page, hit, tx);
        }
    });
}

fn activate(page: &mut Page, (id, at): Place, tx: &mut Tx) {
    page.active = Some(id);
    if let Some(block) = page.block_mut(id)
        && !block.text.edit.is_composing()
    {
        block.text.edit.set_caret(at);
        block.text.refresh();
    }
    tx.focus(field_key(id), false);
}

fn hover(_: &mut Page, at: PointerEvent, tx: &mut Tx) {
    tx.element_at_in_with(
        PAGE_KEY,
        at.window_x,
        at.window_y,
        Pick::new(),
        |page: &mut Page, found, _| {
            let is_box = found.is_some_and(|found| found.data::<Task>().is_some());
            page.mouse.cursor = if is_box {
                Cursor::Pointer
            } else {
                Cursor::Text
            };
        },
    );
}

fn secondary(_: &mut Page, at: PointerPress, tx: &mut Tx) {
    tx.text_at_in(PAGE_KEY, at.x, at.y, true, |page: &mut Page, hit, _| {
        page.mouse.menu_at = hit.and_then(|hit| id_of(hit.key()?));
    });
}

fn id_of(key: &str) -> Option<u64> {
    key.strip_prefix("block-")?.parse().ok()
}
