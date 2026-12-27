//! Headless tests of a `\` that is typed, composed or pasted.

use rune::{Ime, Key, KeyEvent, Runtime};

use crate::State;
use crate::page::cells::tests::{open, shown, types};
use crate::page::concealed;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{page, text};
use crate::tests::helpers::{primary, settle};

/// What the field with the caret shows, without what is hidden in it.
fn seen(rt: &Runtime<State>) -> String {
    let field = &page(rt).active.field;
    let mut seen = field.text.clone();
    for hidden in concealed(field).into_iter().rev() {
        seen.replace_range(hidden.start as usize..hidden.end as usize, "");
    }
    seen
}

/// Types `typed` in each kind of text, with each line ending.
fn check(typed: &str, written: &str) {
    for (before, after) in [
        ("a", "\n"),
        ("- a", "\n- b\n"),
        ("> a", "\n> b\n"),
        ("# a", "\n\nb\n"),
        ("| a", " |\n|---|\n"),
        ("a\n\n- ", "\n"),
    ] {
        for ending in ["\n", "\r\n"] {
            let marked = |new: &str| [before, new, "¦", after].concat().replace('\n', ending);
            let mut rt = open(&marked(""));
            types(&mut rt, typed);
            assert_eq!(shown(&rt), marked(written), "{typed:?}");
        }
    }
}

#[test]
fn every_typed_backslash_is_written_twice() {
    check("\\", "\\\\");
    check("\\*", "\\\\*");
    check("\\new", "\\\\new");
    check("\\\\server\\share", "\\\\\\\\server\\\\share");
    check(":\\*.txt", ":\\\\*.txt");
    let mut rt = open("¦");
    types(&mut rt, "C:\\*.txt");
    assert_eq!(shown(&rt), "C:\\\\*.txt¦");
    assert_eq!(seen(&rt), "C:\\*.txt");
}

#[test]
fn a_backslash_and_a_pipe_in_a_cell_are_both_seen() {
    let mut rt = open("| a¦ | b |\n|---|---|\n");
    types(&mut rt, "\\|");
    assert_eq!(shown(&rt), "| a\\\\\\|¦ | b |\n|---|---|\n");
    assert_eq!(seen(&rt), "a\\|");
}

#[test]
fn code_keeps_one_backslash() {
    let mut rt = open("```\na¦\n```\n");
    types(&mut rt, "\\*");
    assert_eq!(shown(&rt), "```\na\\*¦\n```\n");
    let mut rt = open("`a¦b`\n");
    types(&mut rt, "\\*");
    assert_eq!(shown(&rt), "`a\\*¦b`\n");
}

#[test]
fn composed_text_is_typed_and_pasted_text_is_markdown() {
    let mut rt = open("a¦\n");
    rt.ime(Ime::Commit("\\*".into()));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\\\\*¦\n");

    let mut rt = open("a¦\n");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    board.set_text("\\*b");
    rt.key(primary('v'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "a\\*b¦\n");
}

#[test]
fn the_keys_take_a_typed_backslash_as_one_character() {
    let before = "a¦*b\n";
    let source = "a*b\n";
    let mut rt = open(before);
    types(&mut rt, "\\");
    assert_eq!(shown(&rt), "a\\\\¦*b\n");
    press(&mut rt, Key::Left);
    assert_eq!(shown(&rt), "a¦\\\\*b\n");
    press(&mut rt, Key::Delete);
    assert_eq!(text(&rt), source);
    types(&mut rt, "\\");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert_eq!(shown(&rt), "a\\\\¦*b\n");
    press(&mut rt, Key::Backspace);
    assert_eq!(text(&rt), source);
    types(&mut rt, "\\");
    rt.key(primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), source);
}

#[test]
fn a_line_break_goes_right_behind_a_typed_backslash() {
    for (mods, after) in [
        (rune::Mods::default(), "a\\\\\n\n¦b\n"),
        (shift(), "a\\\\\\\n¦b\n"),
    ] {
        let mut rt = open("a¦b\n");
        types(&mut rt, "\\");
        press_with(&mut rt, Key::Enter, mods);
        assert_eq!(shown(&rt), after);
        press(&mut rt, Key::Backspace);
        assert_eq!(shown(&rt), "a\\\\¦b\n");
    }
}

#[test]
fn a_backslash_replaces_a_selection_over_blocks() {
    let mut rt = open("a¦b\n\n*c*\n");
    rt.key(KeyEvent {
        key: Key::Down,
        mods: shift(),
    });
    settle(&mut rt);
    types(&mut rt, "\\*");
    assert_eq!(text(&rt).matches("\\\\*").count(), 1, "{:?}", text(&rt));
}
