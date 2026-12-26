//! Headless tests of undo and redo in the window.

use std::fs;
use std::path::{Path, PathBuf};

use nagira_core::history::StepKind;
use rune::a11y::Action;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::dialog::{Answer, Next};
use crate::document::undo::Way;
use crate::edit_tests::{
    assist, doc, editing, editor_rect, enter, hit, press, primary_shift, save, scratch_file,
    text_of, typed,
};
use crate::mode::Mode;
use crate::page::tests::{open, page, shown, text};
use crate::tests::helpers::{click, primary, settle};
use crate::{edits, io, load_file};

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
    rt.update(|_, tx| tx.focus("mode-read", false));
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
    let bytes = fs::read(&path).expect("reads");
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
    let bytes = fs::read(&path).expect("reads");
    assert_eq!(bytes, "a日\r\n".as_bytes());
    hit(&mut rt, typed("x"));
    assert_eq!(text_of(&rt), "a日x\r\n", "the text keeps the focus");
}

/// A file of CRLFs with one bare line feed, whose line `b` was deleted, and then a click in the text.
fn deleted_then_clicked(name: &str) -> (PathBuf, Runtime<State>) {
    let path = scratch_file(name, b"a\r\nb\nc\r\n");
    let mut rt = editing(&path, Some(3));
    hit(&mut rt, key_of(Key::Delete));
    hit(&mut rt, key_of(Key::Delete));
    let [x, y, ..] = editor_rect(&rt);
    rt.pointer_down(x + 1.0, y + 5.0);
    rt.pointer_up(x + 1.0, y + 5.0);
    settle(&mut rt);
    (path, rt)
}

#[test]
fn the_buttons_keep_the_line_endings_an_undo_brings_back() {
    let (path, mut rt) = deleted_then_clicked("button-endings");
    click(&mut rt, "undo");
    assert_eq!(text_of(&rt), "a\r\nb\nc\r\n");
    assert!(!doc(&rt).is_dirty());
    click(&mut rt, "redo");
    save(&mut rt);
    let bytes = fs::read(&path).expect("reads");
    assert_eq!(String::from_utf8_lossy(&bytes), "a\r\nc\r\n");
}

/// What the watcher reports, as read from the disk now.
fn disk_reports(rt: &mut Runtime<State>, path: &Path) {
    let loaded = load_file(path).expect("loads");
    rt.update(|s, _| {
        edits::apply_disk(s, loaded);
    });
    settle(rt);
}

#[test]
fn the_text_keeps_the_keyboard_when_its_file_is_reloaded() {
    let path = scratch_file("reload-focus", b"a");
    let mut rt = editing(&path, Some(1));
    fs::write(&path, "ab").expect("write");
    disk_reports(&mut rt, &path);
    hit(&mut rt, typed("x"));
    assert_eq!(text_of(&rt), "axb");
}

#[test]
fn a_save_keeps_the_history_when_the_text_starts_with_a_bom() {
    let path = scratch_file("undo-bom", "x\u{feff}y".as_bytes());
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, key_of(Key::Backspace));
    save(&mut rt);
    disk_reports(&mut rt, &path);
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "x\u{feff}y");
}

#[test]
fn a_save_after_a_bom_at_the_start_asks_nothing() {
    let path = scratch_file("undo-bom-save", "x\u{feff}y".as_bytes());
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, key_of(Key::Backspace));
    save(&mut rt);
    hit(&mut rt, primary('z'));
    save(&mut rt);
    assert_eq!(rt.state.dialog, None, "only the app wrote the file");
    let bytes = fs::read(&path).expect("reads");
    assert_eq!(bytes, "x\u{feff}y".as_bytes());
}

#[test]
fn an_undo_during_a_save_is_kept_when_another_file_arrives() {
    let a = scratch_file("undo-race", b"a");
    let b = a.with_file_name("b.md");
    fs::write(&b, "b").expect("write");
    let mut rt = editing(&a, Some(1));
    io::hold(&mut rt.state);
    let next = Next::Open(b);
    rt.update(move |s, tx| edits::leave_or_run(s, tx, next));
    hit(&mut rt, typed("1"));
    save(&mut rt);
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "a");
    rt.update(io::run_held);
    settle(&mut rt);
    let asks = rt.state.dialog.is_some();
    let disk = fs::read_to_string(&a);
    assert!(text_of(&rt) == "a" || asks, "left without asking: {disk:?}");
}

#[test]
fn cancel_stops_a_reload_that_has_not_arrived() {
    let path = scratch_file("reload-cancel", b"a");
    let mut rt = editing(&path, Some(1));
    io::hold(&mut rt.state);
    hit(&mut rt, typed("1"));
    fs::write(&path, "theirs").expect("write");
    disk_reports(&mut rt, &path);
    rt.update(|s, tx| edits::answer(s, tx, Answer::Reload));
    rt.update(|s, tx| {
        edits::quit_request(s, tx);
        edits::answer(s, tx, Answer::Cancel);
    });
    rt.update(io::run_held);
    assert_eq!(text_of(&rt), "a1");
}

#[test]
fn a_save_asked_for_during_a_save_ends_the_run() {
    let path = scratch_file("run-save", b"");
    let mut rt = editing(&path, Some(0));
    io::hold(&mut rt.state);
    hit(&mut rt, typed("a"));
    save(&mut rt);
    hit(&mut rt, typed("b"));
    save(&mut rt);
    hit(&mut rt, typed("c"));
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "ab");
}

#[test]
fn a_save_with_nothing_to_write_ends_the_run() {
    let path = scratch_file("run-save-clean", b"abc");
    let mut rt = editing(&path, Some(3));
    hit(&mut rt, typed("d"));
    hit(&mut rt, key_of(Key::Backspace));
    save(&mut rt);
    hit(&mut rt, key_of(Key::Backspace));
    hit(&mut rt, primary('z'));
    assert_eq!(text_of(&rt), "abc");
}
