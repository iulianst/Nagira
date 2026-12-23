use rune::{Ime, Key, Runtime};

use super::*;
use crate::edit_tests::{editing, hit, press, scratch_file, text_of};
use crate::page::tests::{assert_focused, open, page, shown, text};
use crate::tests::helpers::{primary, settle};

fn hold(rt: &mut Runtime<State>, key: char) {
    hit(rt, primary(key));
    settle(rt);
}

#[test]
fn the_ids_are_different() {
    for command in Command::all() {
        assert_eq!(Command::from_id(command.id()), Some(command));
    }
}

#[test]
fn the_shortcuts_change_the_text_and_keep_the_focus() {
    let mut rt = open("on|e\n");
    hold(&mut rt, 'b');
    assert_eq!(shown(&rt), "**on|e**\n");
    hold(&mut rt, 'i');
    assert_eq!(shown(&rt), "***on|e***\n");
    assert_focused(&rt, "after the shortcut");
}

#[test]
fn text_being_composed_is_written_first() {
    let mut rt = open("a |\n");
    rt.ime(Ime::Preedit("日本".into(), Some((6, 6)), Vec::new()));
    settle(&mut rt);
    hold(&mut rt, 'b');
    assert!(!page(&rt).is_composing());
    assert!(text(&rt).contains("日本"), "{:?}", text(&rt));
    assert_focused(&rt, "after the shortcut");
}

#[test]
fn the_shortcuts_do_nothing_in_source_edit() {
    let path = scratch_file("commands-source", b"one");
    let mut rt = editing(&path, Some(1));
    hold(&mut rt, 'b');
    press(&mut rt, primary('b'));
    assert_eq!(text_of(&rt), "one");
}

#[test]
fn a_link_opens_its_form_from_the_shortcut() {
    let mut rt = open("on|e\n");
    hold(&mut rt, 'k');
    assert!(matches!(rt.state.dialog, Some(Dialog::Form(_))));
    let escape = rune::KeyEvent {
        key: Key::Escape,
        mods: rune::Mods::default(),
    };
    hit(&mut rt, escape);
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_focused(&rt, "after the form");
}
