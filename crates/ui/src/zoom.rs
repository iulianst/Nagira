//! Text zoom and the scrolling of the document, its thumb included.

use std::path::Path;

use crate::State;
use crate::page::mouse;
use nagira_render::Item;
use rune::tok::{self};
use rune::{Drag, El, MagnifyEvent, Phase, ScrollPos, Tx, WheelEvent, col, el};

impl State {
    /// Creates view state for `items` at the default text size, with no file list.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }

    /// The path of the shown document, or `None` when nothing is open.
    pub fn shown_path(&self) -> Option<&Path> {
        self.active
            .and_then(|i| self.files.get(i))
            .map(|listed| listed.file.path.as_path())
    }

    /// Font scale for the text zoom: 1.0 at the default size.
    pub(crate) fn font_scale(&self) -> f32 {
        1.0 + self.font_steps as f32 * FONT_ZOOM_STEP
    }

    /// Applies wheel notches to the text zoom, one whole notch per font step.
    pub(crate) fn zoom_by_notches(&mut self, notches: f32) {
        if !notches.is_finite() {
            return;
        }
        self.pending_notches += notches;
        let steps = self.pending_notches.trunc();
        if steps == 0.0 {
            return;
        }
        self.pending_notches -= steps;
        self.font_steps = self
            .font_steps
            .saturating_add(steps as i32)
            .clamp(MIN_FONT_ZOOM_STEPS, MAX_FONT_ZOOM_STEPS);
    }
}

/// The track on the document's right edge, holding the scroll thumb. The track keeps its width
/// while the document fits, so the page doesn't shift when the thumb appears; the thumb has no
/// length then and draws nothing.
pub(crate) fn scroll_track(s: &State, t: &tok::Theme) -> El {
    col()
        .key("scroll-track")
        .h_full()
        .w(SCROLL_BAR_WIDTH)
        .child(
            el().key("scroll-spacer")
                .w_full()
                .live_height(&*s.thumb_top),
        )
        .child(
            el().key("scroll-thumb")
                .w_full()
                .live_height(&*s.thumb_len)
                .radius(SCROLL_BAR_WIDTH / 2.0)
                .fill(t.control_off)
                .on_drag(drag_thumb),
        )
}

/// Scrolls the document as the thumb is dragged: the thumb's travel maps onto the scroll range.
pub(crate) fn drag_thumb(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    if drag.phase == Phase::Down {
        if let Some(page) = &mut s.page {
            page.forget_awaited_part();
        }
        s.grab_scroll = s.scroll_y;
    }
    let (_, len) = thumb_geometry(s.scroll_y, s.scroll_max_y, s.viewport_h);
    let travel = s.viewport_h - len;
    if travel <= 0.0 {
        return;
    }
    let offset = s.grab_scroll + drag.dy * s.scroll_max_y / travel;
    tx.scroll_to_y("doc", offset.max(0.0).min(s.scroll_max_y));
}

/// The scroll thumb's top and length in points, in a track as tall as the viewport. The length is
/// the viewport's share of the content, at least [`SCROLL_THUMB_MIN`]; the top follows the offset.
/// Without a scroll range there is no thumb: both are 0.
pub(crate) fn thumb_geometry(offset: f32, max: f32, viewport: f32) -> (f32, f32) {
    if max <= 0.0 || viewport <= 0.0 {
        return (0.0, 0.0);
    }
    let content = viewport + max;
    let len = (viewport * viewport / content)
        .max(SCROLL_THUMB_MIN)
        .min(viewport);
    let top = (viewport - len) * (offset / max).clamp(0.0, 1.0);
    (top, len)
}

/// Handles Ctrl + wheel magnification (notched wheels and pixel-precise Ctrl + scroll).
pub(crate) fn magnify_zoom(s: &mut State, e: MagnifyEvent, tx: &mut Tx) -> bool {
    if !e.wheel || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        // Pixel-precise Ctrl + scroll reports `dy / 200`; one notch is delta 0.2.
        _ => e.delta / WHEEL_NOTCH_MAGNIFY_DELTA,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    zoom(s, tx, notches);
    true
}

/// Makes the text larger by a number of steps of the wheel.
pub(crate) fn zoom(s: &mut State, tx: &mut Tx, notches: f32) {
    // The fields of a page are made again in the new size.
    s.when_written(tx, move |s, tx| {
        let old_scale = s.font_scale();
        s.zoom_by_notches(notches);
        anchor_zoom(s, old_scale, tx);
    });
}

/// Handles Ctrl + wheel on platforms where it arrives as a wheel event (macOS). Any other wheel scrolls, and the page does
/// not scroll back from there to a part of a diagram.
pub(crate) fn wheel_zoom(s: &mut State, e: WheelEvent, tx: &mut Tx) -> bool {
    if let Some(page) = &mut s.page {
        page.forget_awaited_part();
    }
    if !e.mods.ctrl || e.mods.alt || e.touch || e.cancelled {
        return false;
    }
    let notches = match e.ticks {
        Some(ticks) if ticks != 0.0 => ticks,
        _ => e.dy / WHEEL_NOTCH_POINTS,
    };
    if !notches.is_finite() || notches == 0.0 {
        return false;
    }
    zoom(s, tx, notches);
    true
}

/// Records where the document viewport is scrolled, so a zoom can keep its center anchored, and
/// moves the scroll thumb. The view never reads these, so `live_only` keeps a scroll from
/// rebuilding the whole document; the thumb moves through live values instead. The pictures of the
/// formulas that were scrolled away go a while later.
pub(crate) fn track_scroll(s: &mut State, pos: ScrollPos, tx: &mut Tx) {
    s.scroll_y = pos.offset[1];
    s.viewport_h = pos.viewport[1];
    s.scroll_max_y = pos.max[1].max(0.0);
    let (top, len) = thumb_geometry(s.scroll_y, s.scroll_max_y, s.viewport_h);
    s.thumb_top.set(top);
    s.thumb_len.set(len);
    if let Some(at) = s.formulas.scrolled(tx.clock()) {
        tx.wake_at(at);
    }
    mouse::follow_scroll(s, tx);
    // A scroll can make room for a formula that has none.
    if !s.formulas.is_crowded {
        tx.live_only();
    }
}

/// Keeps the viewport center fixed when a zoom changed the font scale: the text the reader is
/// looking at stays under their eyes instead of drifting, as it does when the scroll offset is
/// simply kept while the content grows.
pub(crate) fn anchor_zoom(s: &State, old_scale: f32, tx: &mut Tx) {
    let new_scale = s.font_scale();
    if old_scale <= 0.0 || new_scale <= 0.0 || new_scale == old_scale {
        // Exact equality is intended: the scale only changes in whole zoom steps.
        return;
    }
    let target = anchored_scroll(s.scroll_y, s.viewport_h, new_scale / old_scale);
    tx.scroll_to_y("doc", target);
}

/// The scroll offset that keeps the viewport center fixed when the font scale changes by `r`.
/// Text grows with the zoom, so a point at content offset `scroll + h / 2` moves to
/// `(scroll + h / 2) * r`; requiring it to stay at the center (`scroll' + h / 2`) gives
/// `r * scroll + (r - 1) * h / 2`.
pub(crate) fn anchored_scroll(scroll: f32, viewport_h: f32, r: f32) -> f32 {
    r * scroll + (r - 1.0) * viewport_h / 2.0
}

/// Font scale change per Ctrl + wheel notch: a small 5% step.
pub(crate) const FONT_ZOOM_STEP: f32 = 0.05;

/// Smallest text zoom, in steps: 50%.
pub(crate) const MIN_FONT_ZOOM_STEPS: i32 = -10;

/// Largest text zoom, in steps: 300%.
pub(crate) const MAX_FONT_ZOOM_STEPS: i32 = 40;

/// Pixel-precise scroll points that count as one wheel notch for text zoom.
pub(crate) const WHEEL_NOTCH_POINTS: f32 = 40.0;

/// Pixel-precise magnify delta (`dy / 200`) equivalent to one wheel notch.
pub(crate) const WHEEL_NOTCH_MAGNIFY_DELTA: f32 = 0.2;

/// Width of the document's scroll track, which holds the scroll thumb, in points.
pub(crate) const SCROLL_BAR_WIDTH: f32 = 10.0;

/// Shortest scroll thumb, in points, so it stays easy to grab on a long document.
pub(crate) const SCROLL_THUMB_MIN: f32 = 32.0;
