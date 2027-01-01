use nagira_core::history::StepKind;
use rune::a11y::{Action, ActionData};
use rune::rune_a11y::TextEdit;
use rune::{Ime, Key, Runtime};

use super::super::keys::tests::press;
use super::super::mouse::tests::selected;
use super::super::replaced::tests::{open_selected, steps};
use super::super::tests::{assert_focused, page, shown, text};
use crate::mode::Mode;
use crate::tests::helpers::{click, primary, settle};
use crate::{State, show_mode};

pub(super) fn compose(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

pub(super) fn commit(rt: &mut Runtime<State>, text: &str) {
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

pub(super) fn undo(rt: &mut Runtime<State>) {
    rt.key(primary('z'));
    settle(rt);
}

/// The place `at` in the field, in signs as a tool counts.
fn text_edit_place(rt: &Runtime<State>, at: usize) -> usize {
    page(rt).active.edit.text[..at].chars().count()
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

/// The input method or a tool can choose another place while text is composed. What was selected before stays as it is.
#[test]
fn a_composition_goes_where_it_is_moved_to() {
    for (marked, place, after) in [
        ("a [$x$| b", 5..5, "a $x$日 b"),
        ("a [$x$| b", 2..2, "a 日$x$ b"),
        ("a [![i](u)| b", 9..9, "a ![i](u)日 b"),
        ("a [&amp;| b", 7..7, "a &amp;日 b"),
        // The field starts behind the first `> `.
        ("> [a\n> b| c", 5..5, "> a\n> b日 c"),
        ("o[ne| two", 4..7, "one 日"),
    ] {
        let before = marked.replacen('[', "", 1).replace('|', "");
        let (mut rt, board) = open_selected(marked);
        board.set_text("日");
        compose(&mut rt, "に");
        // A tool pastes, which writes what is composed first.
        let at = text_edit_place(&rt, place.start);
        let (key, data) = (
            page(&rt).active_key(),
            ActionData::Edit(TextEdit::Paste(at)),
        );
        assert!(rt.accessibility_action(&key, Action::ReplaceSelectedText, Some(data)));
        settle(&mut rt);
        let pasted = text(&rt).replacen('日', "", 1);
        assert!(before == pasted || place.len() > 1, "{pasted:?}");
        for is_moved_first in [false, true] {
            let (mut rt, _board) = open_selected(marked);
            let go = |rt: &mut Runtime<State>| {
                rt.ime(Ime::Select(place.clone()));
                settle(rt);
            };
            if is_moved_first {
                go(&mut rt);
            }
            compose(&mut rt, "日");
            if !is_moved_first {
                go(&mut rt);
            }
            commit(&mut rt, "日");
            assert_eq!(text(&rt), after, "{marked:?} {is_moved_first}");
            undo(&mut rt);
            assert_eq!(text(&rt), before);
        }
    }
}

/// As when it is moved before: only what is typed at the same caret goes on in the format there.
#[test]
fn a_composition_that_only_takes_more_keeps_the_format() {
    for is_moved_first in [false, true] {
        let (mut rt, board) = open_selected("a\n\n[x|");
        board.set_text("*p*");
        rt.key(primary('v'));
        settle(&mut rt);
        if !is_moved_first {
            compose(&mut rt, "に");
        }
        rt.ime(Ime::Select(0..3));
        settle(&mut rt);
        if is_moved_first {
            compose(&mut rt, "に");
        }
        commit(&mut rt, "日");
        assert_eq!(text(&rt), "a\n\n日", "{is_moved_first}");
    }
}
