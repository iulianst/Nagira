use nagira_core::history::StepKind;
use rune::{Ime, Key, Runtime};

use super::super::keys::tests::press;
use super::super::mouse::tests::selected;
use super::super::replaced::tests::{open_selected, steps};
use super::super::tests::{assert_focused, page, shown, text};
use crate::mode::Mode;
use crate::tests::helpers::{click, primary, settle};
use crate::{State, show_mode};

fn compose(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

fn commit(rt: &mut Runtime<State>, text: &str) {
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

fn undo(rt: &mut Runtime<State>) {
    rt.key(primary('z'));
    settle(rt);
}

/// What is composed in the field with the caret.
fn composed(rt: &Runtime<State>) -> Option<String> {
    let edit = &page(rt).active.edit;
    edit.preedit().map(|(text, _)| text.to_owned())
}

#[test]
fn a_composition_replaces_what_is_selected_as_one_step() {
    for (before, deleted, after) in [
        ("o[ne\n\ntw|o\n", "o|o\n", "o日本|o\n"),
        ("o|ne\n\ntw[o\n", "o|o\n", "o日本|o\n"),
        ("[one\n\ntwo|\n", "|\n", "日本|\n"),
        (
            "- a\n- [b\n- c|\n- d\n",
            "- a\n- |\n- d\n",
            "- a\n- 日本|\n- d\n",
        ),
        (
            "o[ne\r\n\r\n---\r\n\r\n- tw|o\r\n",
            "o|o\r\n",
            "o日本|o\r\n",
        ),
        (
            "a\n\n[one\n\ntwo|\n\nb\n",
            "a\n\n|\n\nb\n",
            "a\n\n日本|\n\nb\n",
        ),
    ] {
        let (mut rt, _board) = open_selected(before);
        let was = selected(&rt);
        compose(&mut rt, "に");
        assert_eq!(shown(&rt), deleted, "{before:?}");
        assert_eq!(composed(&rt).as_deref(), Some("に"), "the first letter");
        assert_focused(&rt, before);
        compose(&mut rt, "にほ");
        assert_eq!(composed(&rt).as_deref(), Some("にほ"));
        assert_eq!(steps(&rt), [], "nothing is written yet");
        commit(&mut rt, "日本");
        assert_eq!(shown(&rt), after, "{before:?}");
        assert_eq!(steps(&rt), [StepKind::Typing], "{before:?}");
        undo(&mut rt);
        assert_eq!(selected(&rt), was, "undone");
        rt.key(primary('y'));
        settle(&mut rt);
        assert_eq!(shown(&rt), after, "redone");
    }
}

#[test]
fn a_composition_goes_where_text_typed_would_when_nothing_can_be_deleted() {
    for (before, after) in [
        ("a\n\n***[\n|", "a\n\n***\n\n日本|\n"),
        ("a\n\n***|\n[", "a\n\n***\n\n日本|\n"),
        ("> a\n> > ***[\n|", "> a\n> > ***\n> >\n> > 日本|\n"),
    ] {
        let (mut rt, _board) = open_selected(before);
        let was = selected(&rt);
        compose(&mut rt, "に");
        assert_eq!(composed(&rt).as_deref(), Some("に"), "{before:?}");
        assert_focused(&rt, before);
        commit(&mut rt, "日本");
        assert_eq!(shown(&rt), after, "{before:?}");
        assert_eq!(steps(&rt), [StepKind::Typing], "{before:?}");
        undo(&mut rt);
        assert_eq!(selected(&rt), was, "undone");
    }
}

#[test]
fn letters_after_the_composition_are_in_its_step() {
    let (mut rt, _board) = open_selected("o[ne\n\ntw|o\n");
    compose(&mut rt, "に");
    commit(&mut rt, "日");
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), "o日x|o\n");
    assert_eq!(steps(&rt), [StepKind::Typing]);
}

#[test]
fn a_cancelled_composition_leaves_the_deletion() {
    let (mut rt, _board) = open_selected("o[ne\n\ntw|o\n");
    let was = selected(&rt);
    compose(&mut rt, "に");
    compose(&mut rt, "");
    assert_eq!(shown(&rt), "o|o\n");
    assert_eq!(steps(&rt), [StepKind::Deletion]);
    press(&mut rt, Key::Text("x".into()));
    assert_eq!(shown(&rt), "ox|o\n");
    undo(&mut rt);
    assert_eq!(shown(&rt), "o|o\n");
    undo(&mut rt);
    assert_eq!(selected(&rt), was);
}

#[test]
fn an_undo_during_the_composition_brings_all_back() {
    for by_key in [true, false] {
        let (mut rt, _board) = open_selected("o[ne\n\ntw|o\n");
        let was = selected(&rt);
        compose(&mut rt, "に");
        if by_key {
            undo(&mut rt);
        } else {
            click(&mut rt, "undo");
            settle(&mut rt);
        }
        assert_eq!(selected(&rt), was);
        assert_eq!(composed(&rt), None);
        rt.key(primary('y'));
        settle(&mut rt);
        assert_eq!(shown(&rt), "oに|o\n");
    }
}

#[test]
fn a_mode_change_during_the_composition_writes_it() {
    let (mut rt, _board) = open_selected("o[ne\n\ntw|o\n");
    compose(&mut rt, "に");
    rt.update(|s, tx| s.when_written(tx, |s, tx| show_mode(s, tx, Mode::Source)));
    settle(&mut rt);
    assert_eq!(text(&rt), "oにo\n");
    assert_eq!(steps(&rt), [StepKind::Typing]);
}

#[test]
fn a_composition_in_one_block_replaces_only_what_is_selected_there() {
    let (mut rt, _board) = open_selected("o[n|e\n\ntwo\n");
    compose(&mut rt, "に");
    commit(&mut rt, "日");
    assert_eq!(shown(&rt), "o日|e\n\ntwo\n");
    assert_eq!(steps(&rt), [StepKind::Typing]);
}
