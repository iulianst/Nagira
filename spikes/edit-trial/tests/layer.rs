//! The layer that takes the mouse: what stage 4 of live-preview editing asks of it.

mod common;

use common::{HEIGHT, WIDTH, press, settle};
use edit_trial_spike::layer::view;
use edit_trial_spike::page::{Others, Page, field_key};
use rune::{Cursor, Env, Ime, Key, Runtime};

fn open(source: &str) -> Runtime<Page> {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let page = Page::new(source, Others::ReadOnly);
    let mut rt = Runtime::new(page, view, (WIDTH, HEIGHT), env);
    settle(&mut rt);
    rt
}

fn rect(rt: &Runtime<Page>, key: &str) -> Option<[f32; 4]> {
    let elements = rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.map(|e| e.rect)
}

/// A point near the start of the text of a block.
fn start_of(rt: &Runtime<Page>, id: u64) -> (f32, f32) {
    let [x, y, _, h] = rect(rt, &field_key(id)).expect("the block is drawn");
    (x + 1.0, y + h / 2.0)
}

fn click(rt: &mut Runtime<Page>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

#[test]
fn a_click_puts_the_caret_and_the_keyboard_there() {
    let mut rt = open("one\n\ntwo\n");
    for (id, expected) in [(1, "one\n\nxtwo\n"), (0, "xone\n\nxtwo\n")] {
        let at = start_of(&rt, id);
        click(&mut rt, at);
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(rt.state.source(), expected);
    }
}

#[test]
fn clicks_are_counted_in_every_block() {
    let mut rt = open("one\n\ntwo\n");
    let (x, y) = start_of(&rt, 1);
    for count in 1..=3 {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.01);
        assert_eq!(rt.state.mouse.clicks, count);
    }
}

#[test]
fn a_box_takes_a_click_and_shows_the_hand() {
    let mut rt = open("one\n\ntwo\n");
    let [x, y, w, h] = rect(&rt, "box-1").expect("a box");
    let at = (x + w / 2.0, y + h / 2.0);
    click(&mut rt, at);
    assert_eq!(rt.state.checked, 0b10);
    assert_eq!(rt.state.active, None, "the caret stays");
    assert_eq!(rt.state.mouse.cursor, Cursor::Pointer);
    let (x, y) = start_of(&rt, 0);
    rt.pointer_move(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.mouse.cursor, Cursor::Text);
}

#[test]
fn a_right_click_reaches_its_block() {
    let mut rt = open("one\n\ntwo\n");
    let (x, y) = start_of(&rt, 1);
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.mouse.menu_at, Some(1));
}

#[test]
fn the_wheel_scrolls_the_page_under_the_layer() {
    let mut rt = open(&"more\n\n".repeat(200));
    rt.pointer_move(100.0, 100.0);
    rt.wheel(100.0, 100.0, -300.0);
    settle(&mut rt);
    let top = rect(&rt, &field_key(0));
    assert!(top.is_none_or(|[_, y, ..]| y < 0.0), "{top:?}");
}

/// A drag from the first block to below the window, held there.
fn drag_below(has_caret: bool) -> Runtime<Page> {
    let mut rt = open(&"more\n\n".repeat(200));
    let (x, y) = start_of(&rt, 0);
    if has_caret {
        click(&mut rt, (x, y));
        // A press soon after would be a second click.
        rt.frame(2.0);
    }
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.016);
    rt.pointer_move(x + 20.0, HEIGHT + 200.0);
    for _ in 0..120 {
        rt.frame(0.016);
    }
    assert_eq!(rect(&rt, &field_key(0)), None, "the first block is away");
    rt
}

#[test]
fn a_drag_goes_on_below_the_window_and_without_its_first_block() {
    for has_caret in [false, true] {
        let mut rt = drag_below(has_caret);
        let (from, to) = rt.state.held.expect("a selection");
        assert_eq!(from, (0, 0), "caret: {has_caret}");
        assert!(to.0 > 30, "{to:?}, caret: {has_caret}");
        rt.pointer_up(WIDTH / 2.0, HEIGHT + 200.0);
        settle(&mut rt);
        let held = rt.state.held.expect("it stays");
        assert_eq!(rt.state.active, Some(held.1.0), "the end has the caret");
        rt.pointer_move(50.0, 100.0);
        settle(&mut rt);
        assert_eq!(rt.state.held, Some(held), "the drag is over");
    }
}

#[test]
fn a_drag_up_selects_too() {
    let mut rt = open("one\n\ntwo\n\nthree\n");
    let ((x, y), (to_x, to_y)) = (start_of(&rt, 2), start_of(&rt, 0));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(to_x, to_y);
    rt.pointer_up(to_x, to_y);
    settle(&mut rt);
    assert_eq!(rt.state.held, Some(((0, 0), (2, 0))));
    assert_eq!(rt.state.active, Some(0));
}

fn compose(rt: &mut Runtime<Page>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

#[test]
fn a_composition_replaces_what_was_dragged_over() {
    let mut rt = open("one\n\ntwo\n\nthree\n");
    let ((x, y), (to_x, to_y)) = (start_of(&rt, 0), start_of(&rt, 2));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(to_x, to_y);
    rt.pointer_up(to_x, to_y);
    settle(&mut rt);
    compose(&mut rt, "に");
    assert_eq!(rt.state.source(), "three\n");
    rt.ime(Ime::Commit("日".into()));
    settle(&mut rt);
    assert_eq!(rt.state.source(), "日three\n");
}

#[test]
fn a_click_during_a_composition_writes_it_once() {
    for id in [0, 1] {
        let mut rt = open("one\n\ntwo\n");
        let at = start_of(&rt, 0);
        click(&mut rt, at);
        compose(&mut rt, "に");
        rt.frame(2.0);
        let at = start_of(&rt, id);
        click(&mut rt, at);
        assert_eq!(rt.state.source(), "にone\n\ntwo\n", "a click in {id}");
        press(&mut rt, Key::Text("x".into()));
        let source = rt.state.source();
        assert_eq!(source.matches('に').count(), 1, "{source:?}");
        assert_eq!(source.matches('x').count(), 1, "{source:?}");
    }
}
