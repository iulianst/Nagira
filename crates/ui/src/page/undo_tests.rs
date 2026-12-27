//! Headless tests of undo and redo with the caret out of view, and with text being composed.

use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use super::Where;
use super::keys::tests::press;
use super::tests::{click_at, field_rect, open, open_at, page, shown, text};
use crate::State;
#[cfg(not(target_os = "linux"))]
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{click, primary, settle};

fn types(rt: &mut Runtime<State>, text: &str) {
    for letter in text.chars() {
        press(rt, Key::Text(letter.to_string()));
    }
}

fn compose(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

/// Turns the wheel, down for a positive number.
fn wheel(rt: &mut Runtime<State>, points: f32) {
    for _ in 0..30 {
        rt.wheel(500.0, 600.0, -points / 30.0);
        settle(rt);
    }
}

/// The start of the document.
fn first(rt: &Runtime<State>) -> &str {
    &text(rt)[..6]
}

/// A long page with an `x` typed at its start, and that scrolled out of view.
fn scrolled_away() -> Runtime<State> {
    let mut rt = open_at(&"a\n\n".repeat(600), 1);
    types(&mut rt, "x");
    wheel(&mut rt, 9_000.0);
    assert!(rt.state.scroll_y > 5_000.0);
    rt
}

#[test]
fn the_undo_button_works_with_the_caret_out_of_view() {
    let mut rt = scrolled_away();
    click(&mut rt, "undo");
    settle(&mut rt);
    assert_eq!(first(&rt), "a\n\na\n\n");
    assert!(rt.state.scroll_y < 200.0);
    types(&mut rt, "y");
    assert_eq!(first(&rt), "ay\n\na\n");
}

#[test]
fn a_press_of_undo_takes_back_nothing_typed_after_it() {
    let mut rt = scrolled_away();
    click(&mut rt, "undo");
    settle(&mut rt);
    wheel(&mut rt, -20_000.0);
    let [x, y, ..] = field_rect(&rt, 0);
    click_at(&mut rt, x + 1.0, y + 5.0);
    types(&mut rt, "new ");
    let [x, y, ..] = field_rect(&rt, 2);
    click_at(&mut rt, x + 1.0, y + 5.0);
    assert!(text(&rt).starts_with("new a"), "{:?}", first(&rt));
    assert_eq!(page(&rt).active.place, Where::Piece(2));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn a_pick_in_the_list_works_with_the_caret_out_of_view() {
    let mut rt = scrolled_away();
    click(&mut rt, "undo-steps");
    settle(&mut rt);
    rt.resolve_popup(Some("1")).expect("the step");
    settle(&mut rt);
    assert_eq!(first(&rt), "a\n\na\n\n");
}

#[test]
fn an_undo_works_while_text_is_composed_out_of_view() {
    let mut rt = open_at(&"a\n\n".repeat(600), 1);
    compose(&mut rt, "日");
    wheel(&mut rt, 9_000.0);
    hit(&mut rt, 'z');
    assert_eq!(first(&rt), "a\n\na\n\n");
}

#[test]
fn a_mode_change_works_while_text_is_composed_out_of_view() {
    let mut rt = open_at(&"a\n\n".repeat(600), 1);
    compose(&mut rt, "日");
    wheel(&mut rt, 9_000.0);
    let mods = Mods {
        shift: true,
        ..primary('1').mods
    };
    rt.key(KeyEvent {
        key: Key::Command('1'),
        mods,
    });
    settle(&mut rt);
    assert_eq!(rt.state.mode, Mode::Read);
}

#[test]
fn an_undo_while_the_same_text_is_composed_again_keeps_the_step_before() {
    let mut rt = open("日本|");
    types(&mut rt, "x");
    // The input method takes the word back to convert it again, and shows it as it is.
    rt.ime(Ime::Select(0..6));
    compose(&mut rt, "日本");
    hit(&mut rt, 'z');
    assert_eq!(text(&rt), "日本x");
}

#[test]
fn an_undo_while_a_space_is_composed_at_the_start_keeps_the_step_before() {
    let mut rt = open("|a");
    types(&mut rt, "x");
    press(&mut rt, Key::Left);
    compose(&mut rt, " ");
    hit(&mut rt, 'z');
    assert_eq!(shown(&rt), "|xa");
}

#[cfg(not(target_os = "linux"))]
#[test]
fn the_undo_list_opens_while_the_first_text_is_composed() {
    let mut rt = open("a|");
    compose(&mut rt, "日");
    click(&mut rt, "undo-steps");
    settle(&mut rt);
    assert!(rt.popup_menu().is_some(), "as the Undo button, which works");
}

#[cfg(not(target_os = "linux"))]
#[test]
fn the_redo_list_does_not_open_empty() {
    let mut rt = open("a|");
    types(&mut rt, "x");
    hit(&mut rt, 'z');
    compose(&mut rt, "日");
    click(&mut rt, "redo-steps");
    settle(&mut rt);
    let doc = rt.state.doc.as_ref().expect("the document");
    assert_eq!(doc.steps(Way::Redo), []);
    assert!(rt.popup_menu().is_none(), "a list without steps");
}

#[test]
fn a_task_box_leaves_an_empty_row_open() {
    let mut rt = open("a|\n\n- [ ] b\n");
    press(&mut rt, Key::Enter);
    super::tests::click_box(&mut rt, 1);
    types(&mut rt, "x");
    assert_eq!(shown(&rt), "a\n\nx|\n\n- [x] b\n");
}

#[test]
fn an_undo_puts_the_blocks_below_in_place_at_once() {
    let mut rt = open("```\nc|\n```\n\nb");
    rt.paste("c\n".repeat(60));
    settle(&mut rt);
    rt.key(primary('z'));
    let mut frames = 0;
    while rt.frame(1.0 / 120.0) {
        frames += 1;
    }
    assert!(frames < 120, "{frames} frames, so {} s", frames / 120);
}

#[test]
fn a_backslash_and_a_letter_show_as_typed() {
    for (before, after) in [
        ("a|\nb\n", "a\\\\x|\nb\n"),
        ("a|\r\nb\r\n", "a\\\\x|\r\nb\r\n"),
        ("a|*b", "a\\\\x|*b"),
        ("a|", "a\\\\x|"),
        ("- a|\n- b\n", "- a\\\\x|\n- b\n"),
        ("> a|\n> b\n", "> a\\\\x|\n> b\n"),
        ("| a| |\n|---|\n", "| a\\\\x| |\n|---|\n"),
        ("| a|*b |\n|---|\n", "| a\\\\x|*b |\n|---|\n"),
        ("| a|\\|b |\n|---|\n", "| a\\\\x|\\|b |\n|---|\n"),
        ("```\na|\nb\n```\n", "```\na\\x|\nb\n```\n"),
    ] {
        let caret =
            after.find("x|").expect("the caret") as u32 - after.matches("\\\\x").count() as u32 - 1;
        let source = [&before[..caret as usize], &before[caret as usize + 1..]].concat();
        let mut rt = open_at(&source, caret);
        types(&mut rt, "\\");
        let typed = text(&rt).to_owned();
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), source, "deleted from {typed:?}");
        types(&mut rt, "\\");
        hit(&mut rt, 'z');
        assert_eq!(text(&rt), source, "undone from {typed:?}");
        types(&mut rt, "\\x");
        assert_eq!(shown(&rt), after, "from {before:?}");
    }
    // The sign that ends the cell would be escaped too.
    let mut rt = open_at("|a|\n|---|\n", 2);
    types(&mut rt, "\\x");
    assert_eq!(shown(&rt), "|a\\\\x| |\n|---|\n");
}
