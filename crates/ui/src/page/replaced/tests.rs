use nagira_core::history::StepKind;
use rune::clipboard::MemoryClipboard;
use rune::{Key, Mods, Runtime};

use super::super::Selected;
use super::super::keys::tests::{press, press_with, shift};
use super::super::mouse::tests::selected;
use super::super::tests::{assert_focused, open, open_at, page, put_caret, shown, text};
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{primary, settle};
use crate::{State, show_mode};

/// The page of `text`, with what is from `[` to `|` selected, and a clipboard.
pub(in crate::page) fn open_selected(text: &str) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = open(&text.replacen('[', "", 1));
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let (anchor, caret) = text.find('[').zip(text.find('|')).expect("a selection");
    let anchor = (anchor - usize::from(caret < anchor)) as u32;
    let caret = page(&rt).caret();
    select(&mut rt, anchor, caret);
    (rt, board)
}

fn select(rt: &mut Runtime<State>, anchor: u32, caret: u32) {
    rt.update(move |s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        page.select(text, Selected { anchor, caret });
    });
    settle(rt);
}

fn hit(rt: &mut Runtime<State>, shortcut: char) {
    rt.key(primary(shortcut));
    settle(rt);
}

pub(in crate::page) fn steps(rt: &Runtime<State>) -> Vec<StepKind> {
    let doc = rt.state.doc.as_ref().expect("the document");
    doc.steps(Way::Undo)
}

/// Does `act` over the selection of `before`, checks what it gives, and goes back and forth in the history.
fn check(before: &str, act: impl Fn(&mut Runtime<State>), kind: StepKind, after: &str) {
    let (mut rt, _board) = open_selected(before);
    let was = selected(&rt);
    act(&mut rt);
    assert_eq!(shown(&rt), after, "{before:?}");
    assert_focused(&rt, before);
    assert_eq!(steps(&rt), [kind], "{before:?}");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), was, "undone");
    hit(&mut rt, 'y');
    assert_eq!(shown(&rt), after, "redone");
}

fn with_key(key: Key) -> impl Fn(&mut Runtime<State>) {
    move |rt| press(rt, key.clone())
}

#[test]
fn backspace_and_delete_take_what_is_selected() {
    for (before, after) in [
        ("o[ne\n\ntwo\n\nth|ree\n", "o|ree\n"),
        ("o|ne\n\ntwo\n\nth[ree\n", "o|ree\n"),
        ("# Ti[tle\n\nte|xt\n", "# Ti|xt\n"),
        ("- a[b\n- c|d\n- e\n", "- a|d\n- e\n"),
        ("a[b\r\n\r\n---\r\n\r\nc|d\r\n", "a|d\r\n"),
        // The quote has no text, and what is typed next must not get in it.
        ("[one\n\ntwo|\n> ", "|\n> "),
        ("[one\n\ntwo|\n\n>\n", "|\n\n>\n"),
        ("[one\n\ntwo|", "|"),
        ("[one\n\ntwo|\n", "|\n"),
    ] {
        for key in [Key::Backspace, Key::Delete] {
            check(before, with_key(key), StepKind::Deletion, after);
        }
    }
}

#[test]
fn a_deletion_with_any_key_held_takes_what_is_selected() {
    let word = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for mods in [word, shift()] {
        let act = move |rt: &mut Runtime<State>| press_with(rt, Key::Backspace, mods);
        check("one a[b\n\nc|d\n", act, StepKind::Deletion, "one a|d\n");
    }
}

#[test]
fn cut_copies_and_deletes() {
    let source = "o[ne\n\n- two|\n";
    check(source, |rt| hit(rt, 'x'), StepKind::Cut, "o|\n");
    let (mut rt, board) = open_selected(source);
    hit(&mut rt, 'x');
    assert_eq!(
        board.text().expect("what was cut").to_string(),
        "ne\n\n- two"
    );
}

#[test]
fn both_keys_for_copying_copy() {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let (mut rt, board) = open_selected("o[ne\n\ntw|o\n");
    press_with(&mut rt, Key::Insert, ctrl);
    assert_eq!(board.text().expect("a copy").to_string(), "ne\n\ntw");
    assert_eq!(selected(&rt), "o[ne\n\ntw|o\n");
}

#[test]
fn typed_text_replaces_what_is_selected() {
    for (before, new, after) in [
        ("o[ne\n\ntwo\n\nth|ree\n", "x", "ox|ree\n"),
        ("o|ne\n\ntwo\n\nth[ree\n", "x", "ox|ree\n"),
        ("- [ab\n- c|d\n", "é", "- é|d\n"),
        ("[one\n\ntwo|\n", "x", "x|\n"),
        ("[one\n\ntwo|\n> ", "x", "x|\n> "),
        ("a\n\n[one\n\ntwo|\n\nb\n", "x", "a\n\nx|\n\nb\n"),
        ("- a\n- [b\n- c|\n- d\n", "x", "- a\n- x|\n- d\n"),
        ("a **b[c**\n\nd|e\n", "x", "a **bx|**e\n"),
        ("```\na[b\n```\n\nc|d\n", "x", "```\nax|\n```\n\nd\n"),
    ] {
        let act = |rt: &mut Runtime<State>| press(rt, Key::Text(new.into()));
        check(before, act, StepKind::Typing, after);
    }
}

#[test]
fn text_typed_where_nothing_can_be_deleted_is_written() {
    let source = "one\n\n| a |\n|---|\n| b |\n\n\ntwo\n";
    let mut rt = open_at(source, source.len() as u32 - 1);
    // From inside the table to the blank lines below it.
    rt.update(|s: &mut State, _| {
        let text = s.doc.as_ref().expect("the document").text();
        let page = s.page.as_mut().expect("the page");
        page.select(
            text,
            Selected {
                anchor: 8,
                caret: 24,
            },
        );
    });
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(text(&rt), source.replace("| a |", "| ax |"));
}

#[test]
fn letters_typed_over_a_selection_are_one_step() {
    let (mut rt, _board) = open_selected("o[ne\n\ntw|o\n");
    for letter in ["x", "y", "z"] {
        press(&mut rt, Key::Text(letter.into()));
    }
    assert_eq!(shown(&rt), "oxyz|o\n");
    assert_eq!(steps(&rt), [StepKind::Typing]);
}

#[test]
fn pasted_text_replaces_what_is_selected() {
    for (before, after) in [
        ("o[ne\r\n\r\ntw|o\r\n", "oa\r\n\r\nb|o\r\n"),
        ("[one\r\n\r\ntwo|\r\n", "a\r\n\r\nb|\r\n"),
        // The text below in the item is not where its marker is.
        (
            "-   [o\r\n\r\n    t|\r\n\r\n    c\r\n",
            "-   a\r\n\r\n    b|\r\n\r\n    c\r\n",
        ),
    ] {
        let (mut rt, board) = open_selected(before);
        board.set_text("a\n\nb");
        hit(&mut rt, 'v');
        assert_eq!(shown(&rt), after);
        assert_eq!(steps(&rt), [StepKind::Paste]);
    }
}

#[test]
fn enter_splits_where_the_selection_was() {
    for (before, after) in [
        ("o[ne\n\ntw|o\n", "o\n\n|o\n"),
        ("- a[b\n- c|d\n", "- a\n- |d\n"),
        // Enter in an empty item goes out of it, which takes a key of its own.
        ("- a\n- [b\n- c|\n", "- a\n- |\n"),
    ] {
        check(before, with_key(Key::Enter), StepKind::LineBreak, after);
    }
}

#[test]
fn shift_enter_breaks_the_line_where_the_selection_was() {
    let act = |rt: &mut Runtime<State>| press_with(rt, Key::Enter, shift());
    check("o[ne\n\ntw|o\n", act, StepKind::LineBreak, "o\\\n|o\n");
    // A heading has no line breaks, so its text stays.
    let (mut rt, _board) = open_selected("# o[ne\n\ntw|o\n");
    act(&mut rt);
    assert_eq!(selected(&rt), "# o[ne\n\ntw|o\n");
    assert_eq!(steps(&rt), []);
}

/// As [`check`], for keys that keep the selection.
fn moves(before: &str, mods: Mods, after: &str) {
    let (mut rt, _board) = open_selected(before);
    press_with(&mut rt, Key::Tab, mods);
    assert_eq!(selected(&rt), after, "{before:?}");
    assert_focused(&rt, before);
    if before == after {
        assert_eq!(steps(&rt), [], "{before:?}");
        return;
    }
    assert_eq!(steps(&rt), [StepKind::Indent], "{before:?}");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), before, "undone");
    hit(&mut rt, 'y');
    assert_eq!(selected(&rt), after, "redone");
}

#[test]
fn tab_moves_the_selected_items() {
    let plain = Mods::default();
    for (before, after) in [
        ("- a\n- b[c\n- d|e\n", "- a\n  - b[c\n  - d|e\n"),
        ("- a\n- b|c\n- d[e\n", "- a\n  - b|c\n  - d[e\n"),
        ("- a\n- b[c\n\nd|e\n", "- a\n  - b[c\n\nd|e\n"),
        ("- a\n- b[cd|e\n", "- a\n  - b[cd|e\n"),
        ("- a\n- b|cd[e\n", "- a\n  - b|cd[e\n"),
        ("a[bc|d\n", "a[bc|d\n"),
        ("a[b\n\nc|d\n", "a[b\n\nc|d\n"),
    ] {
        moves(before, plain, after);
        if before != after {
            moves(after, shift(), before);
        }
    }
}

#[test]
fn a_blank_line_that_tab_adds_goes_with_shift_tab() {
    let source = "- a\n- [\n- b|\n";
    let (mut rt, _board) = open_selected(source);
    press(&mut rt, Key::Tab);
    assert_eq!(selected(&rt), "- a\n\n  - [\n  - b|\n");
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(selected(&rt), source);
}

#[test]
fn a_selection_from_above_the_blank_line_of_tab_keeps_its_start() {
    let (mut rt, _board) = open_selected("- a\n- [\n- b|\n");
    press(&mut rt, Key::Tab);
    select(&mut rt, 3, 15);
    assert_eq!(selected(&rt), "- a[\n\n  - \n  - b|\n");
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(selected(&rt), "- a[\n- \n- b|\n");
}

#[test]
fn a_letter_typed_over_an_empty_line_goes_there() {
    let (mut rt, _board) = open_selected("[\n|***\na");
    put_caret(&mut rt, 6);
    select(&mut rt, 0, 1);
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(text(&rt), "x\n\n***\na");
}

#[test]
fn a_letter_typed_over_a_rule_does_not_join_the_text_below() {
    let (mut rt, _board) = open_selected("b\n\n[***|\na\n");
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), "b\n\nx|\n\na\n");
}

#[test]
fn a_letter_typed_over_a_rule_between_two_kinds_of_line_breaks_stays() {
    let (mut rt, _board) = open_selected("a\r\r[***|\n\nb");
    press(&mut rt, Key::Text("x".into()));
    assert!(text(&rt).contains('x'), "{:?}", text(&rt));
}

#[test]
fn everything_can_be_selected_and_deleted_out_of_view() {
    let source = "- some words\n".repeat(400);
    let mut rt = open(&format!("|{source}"));
    rt.wheel(400.0, 700.0, -4000.0);
    settle(&mut rt);
    hit(&mut rt, 'a');
    press(&mut rt, Key::Delete);
    settle(&mut rt);
    assert!(text(&rt).trim().len() <= 1, "{:?}", text(&rt));
    assert!(rt.state.scroll_y < 1.0);
    assert_focused(&rt, "all is deleted");
    press(&mut rt, Key::Text("x".into()));
    assert!(shown(&rt).contains("x|"));
}

fn go_to(rt: &mut Runtime<State>, mode: Mode) {
    rt.update(move |s, tx| show_mode(s, tx, mode));
    settle(rt);
}

#[test]
fn a_mode_change_keeps_the_selection() {
    for source in [
        "o[ne\n\n- tw|o\n",
        "o|ne\n\n- tw[o\n",
        "o[n|e\n",
        "a\n\n[---\n\nb|\n",
        "one|\n",
    ] {
        let mut rt = if source.contains('[') {
            open_selected(source).0
        } else {
            open(source)
        };
        let was = selected(&rt);
        let ends = page(&rt).ends();
        go_to(&mut rt, Mode::Source);
        let edit = &rt.state.doc.as_ref().expect("the document").edit;
        let shown = (edit.anchor as u32, edit.focus as u32);
        assert_eq!(shown, (ends.anchor, ends.caret), "{source:?}");
        go_to(&mut rt, Mode::Edit);
        assert_eq!(selected(&rt), was, "{source:?}");
    }
}

#[test]
fn a_selection_from_the_source_covers_what_shows() {
    for (source, anchor, caret, expected) in [
        ("# one\n\n- two\n", 0, 10, "# [one\n\n- t|wo\n"),
        ("# one\n\n- two\n", 10, 1, "# |one\n\n- t[wo\n"),
        (
            "a\n\n| x |\n|---|\n\nb\n",
            5,
            17,
            "a\n\n[| x |\n|---|\n\nb|\n",
        ),
        (
            "a\n\n| x |\n|---|\n\nb\n",
            0,
            5,
            "[a\n\n| x |\n|---||\n\nb\n",
        ),
    ] {
        let mut rt = open(&format!("|{source}").replacen("|# ", "# |", 1));
        go_to(&mut rt, Mode::Source);
        rt.update(move |s: &mut State, _| {
            let doc = s.doc.as_mut().expect("the document");
            doc.edit.set_selection(anchor, caret);
        });
        go_to(&mut rt, Mode::Edit);
        assert_eq!(selected(&rt), expected);
    }
}

#[test]
fn an_undo_shows_the_selection_of_an_edit_in_the_source() {
    let mut rt = open("|one\n\ntwo\n");
    go_to(&mut rt, Mode::Source);
    rt.update(|s: &mut State, _| {
        let doc = s.doc.as_mut().expect("the document");
        doc.set_selection(1, 6);
    });
    settle(&mut rt);
    press(&mut rt, Key::Text("x".into()));
    go_to(&mut rt, Mode::Edit);
    assert_eq!(text(&rt), "oxwo\n");
    hit(&mut rt, 'z');
    assert_eq!(selected(&rt), "o[ne\n\nt|wo\n");
    assert!(page(&rt).selected.is_some());
}

#[test]
fn a_blank_line_that_goes_with_shift_tab_moves_only_what_is_below_it() {
    let mut rt = open("- aé\n- |\n- b\n");
    press(&mut rt, Key::Tab);
    assert_eq!(shown(&rt), "- aé\n\n  - |\n- b\n");
    press_with(&mut rt, Key::Left, shift());
    press_with(&mut rt, Key::Tab, shift());
    assert_eq!(selected(&rt), "- aé|\n- [\n- b\n");
}
