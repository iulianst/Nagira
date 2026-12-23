//! Headless tests of undo and redo in the window.

use nagira_core::history::StepKind;
use rune::a11y::Action;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::document::undo::Way;
use crate::edit_tests::{
    assist, doc, editing, editor_rect, enter, hit, press, primary_shift, save, scratch_file,
    text_of, typed,
};
use crate::mode::Mode;
use crate::page::tests::{open, page, shown, text};
use crate::tests::helpers::{primary, settle};

fn key_of(key: Key) -> KeyEvent {
    let mods = Mods::default();
    KeyEvent { key, mods }
}

fn steps(rt: &Runtime<State>) -> Vec<StepKind> {
    doc(rt).steps(Way::Undo)
}

#[test]
fn each_edit_in_source_edit_is_one_step() {
    use StepKind::{Deletion, LineBreak, Other, Paste, Typing};
    let original = "one\r\ntwo\nthree\r";
    let path = scratch_file("steps", original.as_bytes());
    let mut rt = editing(&path, Some(3));
    let mut expected = Vec::new();
    let mut texts = vec![original.to_owned()];
    let mut done = |rt: &mut Runtime<State>, kind| {
        rt.frame(0.0);
        expected.insert(0, kind);
        assert_eq!(steps(rt), expected);
        texts.push(text_of(rt));
    };
    hit(&mut rt, typed("x"));
    hit(&mut rt, typed("y"));
    done(&mut rt, Typing);
    hit(&mut rt, enter());
    done(&mut rt, LineBreak);
    rt.paste("p\nq");
    done(&mut rt, Paste);
    press(&mut rt, key_of(Key::Tab));
    done(&mut rt, Typing);
    hit(&mut rt, key_of(Key::Backspace));
    hit(&mut rt, key_of(Key::Backspace));
    done(&mut rt, Deletion);
    hit(&mut rt, key_of(Key::Left));
    hit(&mut rt, key_of(Key::Right));
    hit(&mut rt, key_of(Key::Delete));
    done(&mut rt, Deletion);
    rt.ime(Ime::Commit("日本".into()));
    done(&mut rt, Typing);
    assist(&mut rt, Action::ReplaceSelectedText, "z\nz");
    done(&mut rt, Other);
    for text in texts.iter().rev().skip(1) {
        hit(&mut rt, primary('z'));
        assert_eq!(&text_of(&rt), text);
    }
    for (index, text) in texts.iter().enumerate().skip(1) {
        hit(
            &mut rt,
            if index % 2 == 0 {
                primary('y')
            } else {
                primary_shift('z')
            },
        );
        assert_eq!(&text_of(&rt), text);
    }
}

#[test]
fn a_caret_moved_with_the_keys_or_the_mouse_starts_a_new_step() {
    let path = scratch_file("steps-caret", b"one two");
    let mut rt = editing(&path, Some(7));
    hit(&mut rt, typed("x"));
    hit(&mut rt, key_of(Key::Left));
    hit(&mut rt, typed("y"));
    assert_eq!(steps(&rt).len(), 2);
    let [x, y, ..] = editor_rect(&rt);
    rt.pointer_down(x + 1.0, y + 5.0);
    rt.pointer_up(x + 1.0, y + 5.0);
    rt.frame(0.0);
    hit(&mut rt, typed("z"));
    assert_eq!(text_of(&rt), "zone twoyx");
    assert_eq!(steps(&rt).len(), 3);
    hit(&mut rt, primary('z'));
    assert_eq!(doc(&rt).edit.range(), (0, 0));
    hit(&mut rt, primary('z'));
    assert_eq!(doc(&rt).edit.range(), (7, 7));
}

#[test]
fn an_undo_shows_where_the_text_changed() {
    let text = "line\r\n".repeat(400);
    let path = scratch_file("undo-scroll", text.as_bytes());
    let mut rt = editing(&path, Some(4));
    hit(&mut rt, typed("x"));
    let mods = primary('z').mods;
    hit(
        &mut rt,
        KeyEvent {
            key: Key::End,
            mods,
        },
    );
    settle(&mut rt);
    let far = rt.state.scroll_y;
    assert!(far > 1_000.0, "at the end: {far}");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(text_of(&rt), text);
    assert!(rt.state.scroll_y < 100.0, "{}", rt.state.scroll_y);
}

#[test]
fn read_mode_undoes_nothing() {
    let path = scratch_file("undo-read", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("b"));
    press(&mut rt, primary_shift('1'));
    press(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "ab");
    press(&mut rt, primary_shift('2'));
    settle(&mut rt);
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "a");
}

#[test]
fn undo_works_while_a_button_has_the_focus() {
    let path = scratch_file("undo-button-focus", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("b"));
    rt.update(|_, tx| tx.focus("mode-button", false));
    settle(&mut rt);
    press(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "a");
    settle(&mut rt);
    hit(&mut rt, typed("c"));
    assert_eq!(text_of(&rt), "ac", "the text has the focus again");
}

fn compose(rt: &mut Runtime<State>, text: &str) {
    let end = text.len();
    rt.ime(Ime::Preedit(text.into(), Some((end, end)), Vec::new()));
    settle(rt);
}

fn is_composing(rt: &Runtime<State>) -> bool {
    rt.state.is_composing()
}

#[test]
fn an_undo_takes_back_only_the_text_being_composed() {
    let path = scratch_file("undo-compose", b"a\r\nb");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("x"));
    compose(&mut rt, "日");
    assert!(is_composing(&rt));
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert!(!is_composing(&rt));
    assert_eq!(text_of(&rt), "ax\r\nb");
    hit(&mut rt, primary('y'));
    assert_eq!(text_of(&rt), "ax日\r\nb");
    hit(&mut rt, primary('z'));
    hit(&mut rt, typed("y"));
    assert_eq!(text_of(&rt), "axy\r\nb", "the text keeps the focus");

    let mut rt = open("a|\r\n\r\nb");
    hit(&mut rt, typed("x"));
    compose(&mut rt, "日");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert!(!is_composing(&rt));
    assert_eq!(shown(&rt), "ax|\r\n\r\nb");
    hit(&mut rt, primary('y'));
    settle(&mut rt);
    assert_eq!(shown(&rt), "ax日|\r\n\r\nb");
    hit(&mut rt, typed("y"));
    assert_eq!(text(&rt), "ax日y\r\n\r\nb");
}

#[test]
fn an_undo_while_the_same_text_is_composed_again_keeps_the_step_before() {
    let path = scratch_file("undo-reconvert", "日本".as_bytes());
    let mut rt = editing(&path, Some(6));
    hit(&mut rt, typed("x"));
    rt.ime(Ime::Select(0..6));
    compose(&mut rt, "日本");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert!(!is_composing(&rt));
    assert_eq!(text_of(&rt), "日本x");
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "日本");
}

#[test]
fn an_undo_in_an_empty_row_takes_back_the_text_being_composed() {
    let mut rt = open("a|");
    hit(&mut rt, enter());
    settle(&mut rt);
    compose(&mut rt, "日");
    hit(&mut rt, primary('z'));
    settle(&mut rt);
    assert_eq!(text(&rt), "a");
    assert!(page(&rt).has_open_row());
}

/// Rune keeps the window's shortcuts from the app during a composition, so the field has to pass them on.
#[test]
fn the_shortcuts_of_the_window_work_during_a_composition() {
    let path = scratch_file("compose-keys", b"a");
    let mut rt = editing(&path, Some(1));
    compose(&mut rt, "日");
    rt.key(primary('s'));
    settle(&mut rt);
    let bytes = std::fs::read(&path).expect("reads");
    assert_eq!(bytes, "a日".as_bytes());
    compose(&mut rt, "本");
    rt.key(primary_shift('1'));
    settle(&mut rt);
    assert_eq!(rt.state.mode, Mode::Read);
    assert_eq!(text_of(&rt), "a日本");

    let mut rt = open("a|");
    compose(&mut rt, "日");
    rt.key(primary_shift('1'));
    settle(&mut rt);
    assert_eq!(rt.state.mode, Mode::Read);
    assert_eq!(text(&rt), "a日");
}

#[test]
fn a_mode_change_in_source_edit_writes_the_text_being_composed() {
    let path = scratch_file("compose-mode", b"a\r\nb");
    let mut rt = editing(&path, Some(1));
    compose(&mut rt, "日");
    press(&mut rt, primary_shift('1'));
    settle(&mut rt);
    assert_eq!(rt.state.mode, Mode::Read);
    assert_eq!(text_of(&rt), "a日\r\nb");
    assert!(!is_composing(&rt));
}

#[test]
fn a_save_in_source_edit_writes_the_text_being_composed() {
    let path = scratch_file("compose-save", b"a\r\n");
    let mut rt = editing(&path, Some(1));
    compose(&mut rt, "日");
    save(&mut rt);
    settle(&mut rt);
    let bytes = std::fs::read(&path).expect("reads");
    assert_eq!(bytes, "a日\r\n".as_bytes());
    hit(&mut rt, typed("x"));
    assert_eq!(text_of(&rt), "a日x\r\n", "the text keeps the focus");
}
