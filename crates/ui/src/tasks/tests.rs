use std::fs;
use std::path::Path;

use nagira_core::history::StepKind;
use rune::{Cursor, Key, Runtime};

use super::*;
use crate::document::undo::Way;
use crate::edit_tests::{doc, editing, press, primary_shift, scratch_file, text_of, typed};
use crate::mode::Mode;
use crate::tests::helpers::{env, opened, settle, state_of};
use crate::view;

fn reading(path: &Path) -> Runtime<State> {
    let mut rt = Runtime::new(opened(path), view, (900.0, 700.0), env());
    settle(&mut rt);
    rt
}

/// The middle of the box of the row that shows `text`.
fn box_at(rt: &Runtime<State>, text: &str) -> (f32, f32) {
    let elements = rt.elements();
    let row = elements
        .iter()
        .find(|e| e.text.as_deref().is_some_and(|shown| shown.contains(text)));
    let row = row.expect("the row");
    let [x, y, _, height] = row.rect;
    let indent = 20.0;
    (x + indent + 6.0, y + height / 2.0)
}

fn click_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn hit(rt: &mut Runtime<State>, key: Key) {
    rt.key(rune::KeyEvent {
        key,
        mods: rune::Mods::default(),
    });
    settle(rt);
}

fn shows(rt: &Runtime<State>, text: &str) -> bool {
    let elements = rt.elements();
    elements.iter().any(|e| e.text.as_deref() == Some(text))
}

#[test]
fn a_click_on_a_box_changes_its_mark_and_saves_the_file() {
    let source = b"\xEF\xBB\xBF# A  \r\n\r\n- [ ] one\r\n- [X] two\n\n* [ ] **three**   \r";
    let file = scratch_file("task", source);
    let mut rt = reading(&file);
    let first = box_at(&rt, "one");
    click_at(&mut rt, first);
    let checked = b"\xEF\xBB\xBF# A  \r\n\r\n- [x] one\r\n- [X] two\n\n* [ ] **three**   \r";
    assert_eq!(fs::read(&file).expect("it reads"), checked);
    assert!(shows(&rt, "\u{2611} one"));
    assert!(!doc(&rt).is_dirty());
    assert_eq!(rt.state.mode, Mode::Read);
    rt.frame(2.0);
    click_at(&mut rt, first);
    assert_eq!(fs::read(&file).expect("it reads"), source);
    let second = box_at(&rt, "two");
    click_at(&mut rt, second);
    let third = box_at(&rt, "three");
    click_at(&mut rt, third);
    let last = b"\xEF\xBB\xBF# A  \r\n\r\n- [ ] one\r\n- [ ] two\n\n* [x] **three**   \r";
    assert_eq!(fs::read(&file).expect("it reads"), last);
}

#[test]
fn the_pointer_is_a_hand_over_a_box_only() {
    let file = scratch_file("task-hand", b"- [ ] one\n- two\n");
    let mut rt = reading(&file);
    let (x, y) = box_at(&rt, "one");
    let mut over = |x: f32, y: f32| {
        rt.pointer_move(x, y);
        rt.frame(0.016);
        rt.cursor()
    };
    assert_eq!(over(x, y), Cursor::Pointer);
    assert_eq!(over(x + 30.0, y), Cursor::Text);
}

#[test]
fn a_click_beside_the_box_changes_nothing() {
    let source = b"- [ ] one\n- two\n";
    let file = scratch_file("task-beside", source);
    let mut rt = reading(&file);
    let (x, y) = box_at(&rt, "one");
    click_at(&mut rt, (x + 30.0, y));
    let bullet = box_at(&rt, "two");
    click_at(&mut rt, bullet);
    assert_eq!(fs::read(&file).expect("it reads"), source);
}

#[test]
fn the_step_can_be_undone_in_the_other_modes() {
    let file = scratch_file("task-undo", b"- [ ] one\n");
    let mut rt = reading(&file);
    let point = box_at(&rt, "one");
    click_at(&mut rt, point);
    assert_eq!(doc(&rt).steps(Way::Undo), [StepKind::TaskBox]);
    press(&mut rt, primary_shift('2'));
    settle(&mut rt);
    rt.key(crate::tests::helpers::primary('z'));
    settle(&mut rt);
    assert_eq!(text_of(&rt), "- [ ] one\n");
}

#[test]
fn a_box_is_checked_with_the_keyboard() {
    let file = scratch_file("task-key", b"- [ ] one\n");
    let mut rt = reading(&file);
    let bytes = |file: &Path| fs::read(file).expect("it reads");
    // Tab goes over the buttons to the box, which is the last. A key on one of the buttons would press it.
    let has_button = |rt: &Runtime<State>| {
        let elements = rt.elements();
        elements.iter().any(|e| e.focused && e.key.is_some())
    };
    hit(&mut rt, Key::Tab);
    for _ in 0..20 {
        if !has_button(&rt) {
            break;
        }
        hit(&mut rt, Key::Tab);
    }
    hit(&mut rt, Key::Text(" ".to_owned()));
    assert_eq!(bytes(&file), b"- [x] one\n");
    hit(&mut rt, Key::Enter);
    assert_eq!(bytes(&file), b"- [ ] one\n");
}

#[test]
fn a_file_changed_on_disk_is_not_overwritten() {
    let file = scratch_file("task-changed", b"- [ ] one\n");
    let mut rt = reading(&file);
    fs::write(&file, "- [ ] other\n").expect("it writes");
    let point = box_at(&rt, "one");
    click_at(&mut rt, point);
    assert_eq!(fs::read(&file).expect("it reads"), b"- [ ] other\n");
    assert!(rt.state.dialog.is_some(), "it asks");
}

#[test]
fn a_document_that_is_no_file_has_no_boxes_to_click() {
    let mut rt = Runtime::new(state_of("- [ ] one\n"), view, (900.0, 700.0), env());
    settle(&mut rt);
    let point = box_at(&rt, "one");
    click_at(&mut rt, point);
    assert!(shows(&rt, "\u{2610} one"));
}

#[test]
fn a_click_keeps_what_is_selected_in_the_editor() {
    let file = scratch_file("task-caret", b"- [ ] one\n\nend\n");
    let mut rt = editing(&file, Some(14));
    press(&mut rt, primary_shift('1'));
    settle(&mut rt);
    let point = box_at(&rt, "one");
    click_at(&mut rt, point);
    press(&mut rt, primary_shift('2'));
    settle(&mut rt);
    rt.key(typed("!"));
    settle(&mut rt);
    assert_eq!(text_of(&rt), "- [x] one\n\nend!\n");
}

#[test]
fn only_a_box_is_changed() {
    for text in ["", "[ ", "[a]", "é ]", "a [ ]", "[é]"] {
        assert_eq!(toggled(text, 0), None, "{text:?}");
    }
    assert_eq!(toggled("[ ]", u32::MAX - 1), None);
}

#[test]
fn other_unsaved_edits_are_saved_with_the_box() {
    let file = scratch_file("task-dirty", b"- [ ] one\n\nend\n");
    let mut rt = editing(&file, Some(14));
    rt.key(typed("!"));
    settle(&mut rt);
    press(&mut rt, primary_shift('1'));
    settle(&mut rt);
    let point = box_at(&rt, "one");
    click_at(&mut rt, point);
    assert_eq!(fs::read(&file).expect("it reads"), b"- [x] one\n\nend!\n");
    assert!(!doc(&rt).is_dirty());
}
