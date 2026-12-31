use std::cell::Cell;

use nagira_core::{ByteRange, Replacement};
use rune::tok::Theme;
use rune::{El, Key, Runtime, TextEdit, el, text, text_input};

use super::super::Where;
use super::super::draw::PAGE_KEY;
use super::super::keys::tests::press;
use super::super::tests::{assert_focused, page, rect_of, state};
use super::{GAP, KEY, place};
use crate::style::body_font;
use crate::tests::helpers::{centre, drag, env, settle};
use crate::zoom::zoom;
use crate::{State, view};

const AREA: [f32; 4] = [0.0, 0.0, 1100.0, 700.0];
const LOW: [f32; 4] = [0.0, 0.0, 1100.0, 300.0];

thread_local! {
    /// How often the panel was built.
    static BUILT: Cell<u32> = const { Cell::new(0) };
}

/// A page with a formula in the middle and more than one screen above and below it.
fn long() -> (String, u32) {
    let text = "A line of text.\n\n".repeat(60);
    let source = format!("{text}```math\nx\n```\n\n{text}");
    (source, text.len() as u32 + 8)
}

fn with_panel(source: &str, caret: u32, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(state(source, caret), view, size, env());
    settle(&mut rt);
    show_row(&mut rt);
    open(&mut rt);
    settle(&mut rt);
    rt
}

fn show_row(rt: &mut Runtime<State>) {
    rt.update(|s: &mut State, tx| s.reveal_page_caret(tx));
    settle(rt);
}

fn open(rt: &mut Runtime<State>) {
    rt.update(|s: &mut State, _| {
        let page = s.page.as_mut().expect("the page");
        page.float.inner = Some(|_, _| {
            BUILT.set(BUILT.get() + 1);
            el().w(400.0)
                .max_w_full()
                .h(120.0)
                .child(text("in the panel"))
        });
    });
}

/// A field with the keyboard, as what is in the panel.
fn field(_: &State, _: &Theme) -> El {
    let mut edit = TextEdit::new("in the panel");
    edit.focused = true;
    text_input(&edit, body_font(1.0))
        .key("inner")
        .focusable(true)
}

fn row(rt: &Runtime<State>) -> Option<[f32; 4]> {
    let Where::On(piece) = page(rt).active.place else {
        panic!("not on the formula");
    };
    let key = rt.state.page_row_key(page(rt).ids[piece]);
    let elements = rt.elements();
    let row = elements.iter().find(|e| e.key.as_deref() == Some(&*key));
    row.map(|e| e.rect)
}

fn scroll_to(rt: &mut Runtime<State>, y: f32) {
    rt.update(move |_, tx| tx.scroll_to_y("doc", y));
    settle(rt);
}

/// Whether the panel is just below or above the formula. The gap below a row is part of it here.
fn is_beside(rt: &Runtime<State>) -> bool {
    let [_, y, _, height] = row(rt).expect("the row");
    let [_, top, _, own] = rect_of(rt, KEY);
    (top - y - height).abs() < 12.0 || (y - top - own).abs() < 12.0
}

/// Whether the panel is all in the page area, with its gap.
fn is_whole(rt: &Runtime<State>) -> bool {
    let [left, top, width, height] = rect_of(rt, "doc-area");
    let [x, y, w, h] = rect_of(rt, KEY);
    let near = 0.6;
    x + near >= left + GAP
        && y + near >= top + GAP
        && x + w <= left + width - GAP + near
        && y + h <= top + height - GAP + near
}

#[test]
fn each_place_of_the_panel() {
    let size = [400.0, 120.0];
    for (area, row, caret, expected) in [
        (AREA, [200.0, 100.0, 60.0, 30.0], 100.0, [200.0, 138.0]),
        (AREA, [200.0, 600.0, 60.0, 30.0], 600.0, [200.0, 472.0]),
        (AREA, [900.0, 100.0, 60.0, 30.0], 100.0, [692.0, 138.0]),
        (LOW, [200.0, 100.0, 60.0, 150.0], 240.0, [200.0, 8.0]),
        (LOW, [200.0, 100.0, 60.0, 150.0], 110.0, [200.0, 172.0]),
        // Out of view above and below, and an area that is too small.
        (AREA, [200.0, -90.0, 60.0, 30.0], -90.0, [200.0, 8.0]),
        (AREA, [200.0, 900.0, 60.0, 30.0], 900.0, [200.0, 572.0]),
        (
            [10.0, 20.0, 300.0, 90.0],
            [50.0, 30.0, 60.0, 30.0],
            30.0,
            [18.0, 28.0],
        ),
    ] {
        assert_eq!(
            place(area, row, size, caret),
            expected,
            "{row:?} at {caret}"
        );
    }
}

#[test]
fn the_panel_stays_whole() {
    let (source, caret) = long();
    for size in [(1100.0, 760.0), (480.0, 640.0), (360.0, 420.0)] {
        let mut rt = with_panel(&source, caret, size);
        assert!(is_whole(&rt), "{size:?}: {:?}", rect_of(&rt, KEY));
        assert!(is_beside(&rt), "{size:?}: {:?}", rect_of(&rt, KEY));
        for (to, is_top) in [(0.0, false), (100_000.0, true)] {
            scroll_to(&mut rt, to);
            assert!(is_whole(&rt), "{size:?} at {to}: {:?}", rect_of(&rt, KEY));
            // The formula is out of view, and the panel is at the edge on its side.
            let [_, area_top, _, area_height] = rect_of(&rt, "doc-area");
            let [_, top, _, own] = rect_of(&rt, KEY);
            let expected = if is_top {
                area_top + GAP
            } else {
                area_top + area_height - GAP - own
            };
            assert!(
                (top - expected).abs() < 1.0,
                "{size:?} at {to}: {top}, not {expected}"
            );
        }
    }
}

#[test]
fn the_panel_follows_a_scroll_without_a_new_view() {
    let (source, caret) = long();
    // In a lower window the panel could go to the other side of the row.
    let mut rt = with_panel(&source, caret, (1100.0, 1100.0));
    // That check builds the view itself, which would count.
    rt.check_live_only(false);
    let (before, gap) = (rect_of(&rt, KEY), row(&rt).expect("the row"));
    let built = BUILT.get();
    // The wheel over the panel scrolls the page.
    let (x, y) = (before[0] + 20.0, before[1] + 20.0);
    rt.pointer_move(x, y);
    rt.wheel(x, y, -60.0);
    settle(&mut rt);
    let (after, row) = (rect_of(&rt, KEY), row(&rt).expect("the row"));
    assert!((gap[1] - row[1]).abs() > 10.0, "{gap:?} {row:?}");
    assert!(
        (after[1] - before[1] - (row[1] - gap[1])).abs() < 1.0,
        "{before:?} {after:?}"
    );
    assert_eq!(BUILT.get(), built);
}

#[test]
fn a_panel_that_opens_in_a_scroll_is_unseen_at_first() {
    let (source, caret) = long();
    let mut rt = Runtime::new(state(&source, caret), view, (1100.0, 760.0), env());
    settle(&mut rt);
    show_row(&mut rt);
    // The second time it has a size, but of what it showed before.
    for by in [-150.0, 150.0] {
        rt.pointer_move(600.0, 300.0);
        rt.wheel(600.0, 300.0, by);
        rt.frame(0.016);
        open(&mut rt);
        rt.frame(0.016);
        let panel = rect_of(&rt, KEY);
        assert!(panel[0] + panel[2] < 0.0, "{panel:?}");
        settle(&mut rt);
        assert!(is_whole(&rt), "{:?}", rect_of(&rt, KEY));
        assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
        rt.update(|s: &mut State, _| s.page.as_mut().expect("the page").float.inner = None);
        settle(&mut rt);
    }
}

#[test]
fn the_wheel_over_a_field_in_the_panel_scrolls_the_page() {
    let (source, caret) = long();
    let mut rt = with_panel(&source, caret, (1100.0, 760.0));
    rt.update(|s: &mut State, _| {
        let page = s.page.as_mut().expect("the page");
        page.active.edit.focused = false;
        page.float.inner = Some(field);
    });
    settle(&mut rt);
    let before = rt.state.scroll_y;
    let (x, y) = centre(rect_of(&rt, "inner"));
    rt.pointer_move(x, y);
    rt.wheel(x, y, -60.0);
    settle(&mut rt);
    assert!(rt.state.scroll_y - before > 10.0);
    assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
}

#[test]
fn the_panel_stays_at_a_row_that_a_scroll_does_not_move() {
    let (source, caret) = long();
    let mut rt = with_panel(&source, caret, (1100.0, 760.0));
    let (before, scrolled) = (row(&rt).expect("the row"), rt.state.scroll_y);
    // Text comes in far above, and the view stays as it is.
    rt.update(|s: &mut State, _| {
        let (Some(doc), Some(page)) = (&mut s.doc, &mut s.page) else {
            panic!("no page");
        };
        let new = Replacement {
            range: ByteRange::new(0, 0),
            text: "More.\n\n".repeat(3),
        };
        let made = doc.replace(new).expect("it fits");
        let caret = made.moved(page.caret());
        page.update(doc.text(), &made, caret);
    });
    settle(&mut rt);
    let after = row(&rt).expect("the row");
    assert!((after[1] - before[1]).abs() < 1.0, "{before:?} {after:?}");
    assert!(rt.state.scroll_y - scrolled > 50.0);
    assert!(is_beside(&rt), "{after:?} {:?}", rect_of(&rt, KEY));
}

#[test]
fn a_zoom_leaves_the_panel_on_the_side_of_its_formula() {
    let text = "A line of text.\n\n".repeat(300);
    let source = format!("{text}```math\nx\n```\n");
    let mut rt = with_panel(&source, text.len() as u32 + 8, (1100.0, 760.0));
    let y = rt.state.scroll_y;
    scroll_to(&mut rt, y - 1800.0);
    // The page scrolls down by more than the formula was away, but that gets further away too.
    rt.update(|s: &mut State, tx| zoom(s, tx, 7.0));
    settle(&mut rt);
    assert!(rt.state.scroll_y > y);
    assert!(row(&rt).is_none());
    let [_, area_top, _, area_height] = rect_of(&rt, "doc-area");
    let [_, top, _, own] = rect_of(&rt, KEY);
    let expected = area_top + area_height - GAP - own;
    assert!((top - expected).abs() < 1.0, "{top}, not {expected}");
}

#[test]
fn the_panel_of_a_new_page_finds_its_place() {
    let (source, caret) = long();
    let mut rt = with_panel(&source, caret, (1100.0, 760.0));
    rt.update(|s: &mut State, tx| {
        let inner = s.page.as_ref().and_then(|page| page.float.inner);
        s.open_page();
        s.page.as_mut().expect("the page").float.inner = inner;
        s.reveal_page_caret(tx);
    });
    settle(&mut rt);
    assert!(is_whole(&rt), "{:?}", rect_of(&rt, KEY));
    assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
}

#[test]
fn a_panel_whose_row_comes_into_view_is_never_in_the_corner() {
    let (source, caret) = long();
    // The page is built again, as after a change on disk, or the panel opens while the formula is out of view.
    for is_new_page in [true, false] {
        let mut rt = Runtime::new(state(&source, caret), view, (1100.0, 760.0), env());
        settle(&mut rt);
        if is_new_page {
            show_row(&mut rt);
            rt.update(|s: &mut State, _| s.open_page());
        }
        open(&mut rt);
        if !is_new_page {
            settle(&mut rt);
        }
        rt.update(|s: &mut State, tx| s.reveal_page_caret(tx));
        for _ in 0..5 {
            rt.frame(0.016);
            let [_, area_top, _, area_height] = rect_of(&rt, "doc-area");
            let [x, top, width, _] = rect_of(&rt, KEY);
            // The formula comes in from below.
            let is_low = top > area_top + area_height / 2.0;
            assert!(x + width < 0.0 || is_low, "{is_new_page}: {x}, {top}");
        }
        settle(&mut rt);
        assert!(is_whole(&rt), "{:?}", rect_of(&rt, KEY));
        assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
    }
}

#[test]
fn a_panel_whose_row_comes_back_is_not_where_the_row_was() {
    let (source, caret) = long();
    let mut rt = with_panel(&source, caret, (1100.0, 760.0));
    // The formula is near the top when the page goes to its start, and near the bottom when it is shown again.
    let y = rt.state.scroll_y;
    scroll_to(&mut rt, y + 450.0);
    scroll_to(&mut rt, 0.0);
    assert!(row(&rt).is_none());
    let left = rect_of(&rt, KEY)[0];
    rt.update(|s: &mut State, tx| s.reveal_page_caret(tx));
    for _ in 0..5 {
        rt.frame(0.016);
        let [_, area_top, _, area_height] = rect_of(&rt, "doc-area");
        let [x, top, ..] = rect_of(&rt, KEY);
        assert!(top > area_top + area_height / 2.0, "{top}");
        assert!((x - left).abs() < 1.0, "{x}, not {left}");
    }
    assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
}

#[test]
fn a_panel_of_a_row_out_of_view_begins_where_the_text_does() {
    let (source, caret) = long();
    let mut rt = with_panel(&source, caret, (1500.0, 760.0));
    scroll_to(&mut rt, 0.0);
    assert!(row(&rt).is_none());
    let is_in_line = |rt: &Runtime<State>| {
        let [text, x] = [PAGE_KEY, KEY].map(|key| rect_of(rt, key)[0]);
        assert!((x - text).abs() < 1.0, "{x}, not {text}");
        assert!(is_whole(rt), "{:?}", rect_of(rt, KEY));
    };
    is_in_line(&rt);
    // The text is in the middle of the window, so it moves with the width.
    rt.set_viewport((1000.0, 760.0), 2.0);
    settle(&mut rt);
    is_in_line(&rt);
    rt.set_viewport((1500.0, 760.0), 2.0);
    // The page is built again, as after a change on disk.
    rt.update(|s: &mut State, _| s.open_page());
    open(&mut rt);
    settle(&mut rt);
    assert!(row(&rt).is_none());
    is_in_line(&rt);
}

#[test]
fn the_panel_goes_with_the_caret_to_another_formula() {
    let source = "```math\nx\n```\n\n```math\ny\n```\n";
    // It is open while the caret moves, or opens after that.
    for is_open in [true, false] {
        let mut rt = Runtime::new(state(source, 8), view, (900.0, 700.0), env());
        settle(&mut rt);
        for (key, piece) in [(Key::Down, 1), (Key::Up, 0), (Key::Down, 1)] {
            if is_open {
                open(&mut rt);
                settle(&mut rt);
            }
            press(&mut rt, key);
            open(&mut rt);
            settle(&mut rt);
            assert_eq!(page(&rt).active.place, Where::On(piece));
            assert!(is_whole(&rt), "{:?}", rect_of(&rt, KEY));
            assert!(is_beside(&rt), "{:?} {:?}", row(&rt), rect_of(&rt, KEY));
            rt.update(|s: &mut State, _| s.page.as_mut().expect("the page").float.inner = None);
            settle(&mut rt);
        }
    }
}

#[test]
fn the_panel_is_no_button() {
    let (source, caret) = long();
    let rt = with_panel(&source, caret, (1100.0, 760.0));
    let elements = rt.elements();
    let panel = elements.iter().find(|e| e.key.as_deref() == Some(KEY));
    assert_eq!(panel.expect("the panel").role, "group");
}

#[test]
fn opening_moves_no_row() {
    let source = "a\n\n```math\nx\n```\n\nb\n";
    let mut rt = Runtime::new(state(source, 12), view, (900.0, 700.0), env());
    settle(&mut rt);
    let rows = |rt: &Runtime<State>| -> Vec<_> {
        let ids = page(rt).ids.iter();
        ids.map(|id| rect_of(rt, &rt.state.page_row_key(*id)))
            .collect()
    };
    let before = rows(&rt);
    open(&mut rt);
    settle(&mut rt);
    assert_eq!(rows(&rt), before);
    assert_focused(&rt, "with the panel");
}

#[test]
fn a_click_in_the_panel_does_not_reach_the_page() {
    let mut rt = with_panel(
        "a\n\n```math\nx\n```\n\nb\n\nc\n\nd\n\ne\n",
        12,
        (900.0, 700.0),
    );
    let [x, y, width, height] = rect_of(&rt, KEY);
    drag(
        &mut rt,
        (x + 5.0, y + 5.0),
        (x + width / 2.0, y + height - 5.0),
    );
    assert_eq!(page(&rt).active.place, Where::On(1));
    assert!(page(&rt).ends().range().is_empty());
    assert_focused(&rt, "after a click in the panel");
}

#[test]
fn the_first_frame_is_unseen_and_has_the_keyboard() {
    let mut rt = Runtime::new(state("```math\nx\n```\n", 8), view, (900.0, 700.0), env());
    settle(&mut rt);
    for _ in 0..2 {
        rt.update(|s: &mut State, _| {
            let page = s.page.as_mut().expect("the page");
            page.active.edit.focused = false;
            page.float.inner = Some(field);
        });
        rt.frame(0.0);
        let panel = rect_of(&rt, KEY);
        assert!(panel[0] + panel[2] < 0.0, "{panel:?}");
        let elements = rt.elements();
        let focused = elements.iter().find(|e| e.focused);
        assert_eq!(focused.and_then(|e| e.key.as_deref()), Some("inner"));
        // It does not glide to its place.
        rt.frame(0.0);
        rt.frame(0.0);
        assert!(is_whole(&rt), "{:?}", rect_of(&rt, KEY));
        rt.update(|s: &mut State, _| s.page.as_mut().expect("the page").float.inner = None);
        settle(&mut rt);
    }
}
