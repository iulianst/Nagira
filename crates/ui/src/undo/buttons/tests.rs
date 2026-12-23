use rune::{Ime, Key, KeyEvent, Runtime};

use crate::State;
use crate::edit_tests::{editing, enter, hit, press, primary_shift, scratch_file, text_of, typed};
use crate::page::tests::{assert_focused, open, open_at, page, put_caret, shown, text};
use crate::tests::helpers::{click, primary, settle};

fn has(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

fn press_button(rt: &mut Runtime<State>, key: &str) {
    click(rt, key);
    settle(rt);
}

fn keys(rt: &mut Runtime<State>, keys: &str) {
    for key in keys.chars() {
        let ev = if key == '\n' {
            enter()
        } else {
            typed(&key.to_string())
        };
        hit(rt, ev);
        settle(rt);
    }
}

#[test]
fn the_buttons_are_in_the_edit_modes_only() {
    let path = scratch_file("undo-buttons", b"a");
    let mut rt = editing(&path, Some(1));
    assert!(has(&rt, "undo") && has(&rt, "redo"));
    press(&mut rt, primary_shift('1'));
    settle(&mut rt);
    assert!(!has(&rt, "undo") && !has(&rt, "redo"));
    assert!(has(&open("a|"), "undo"));
}

#[test]
fn a_press_goes_one_step_and_leaves_the_focus_in_the_text() {
    let path = scratch_file("undo-press", b"a");
    let mut rt = editing(&path, Some(1));
    press_button(&mut rt, "undo");
    press_button(&mut rt, "redo");
    assert_eq!(text_of(&rt), "a", "there is nothing to undo");
    hit(&mut rt, typed("b"));
    press_button(&mut rt, "undo");
    assert_eq!(text_of(&rt), "a");
    press_button(&mut rt, "redo");
    assert_eq!(text_of(&rt), "ab");
    hit(&mut rt, typed("c"));
    assert_eq!(text_of(&rt), "abc");

    let mut rt = open("a|\n\nb");
    keys(&mut rt, "x");
    press_button(&mut rt, "undo");
    assert_eq!(shown(&rt), "a|\n\nb");
    assert_focused(&rt, "after Undo");
    press_button(&mut rt, "redo");
    keys(&mut rt, "y");
    assert_eq!(shown(&rt), "axy|\n\nb");
}

#[test]
fn a_press_that_does_nothing_leaves_the_keyboard_with_the_text() {
    let path = scratch_file("undo-press-out", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("b"));
    let (x, y) = rt.find("undo").expect("the button");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y + 200.0);
    settle(&mut rt);
    hit(&mut rt, typed("c"));
    assert_eq!(text_of(&rt), "abc");
}

#[test]
fn a_press_shows_where_the_text_changed() {
    let source = "Some text.\n\n".repeat(600);
    let path = scratch_file("undo-press-scroll", source.as_bytes());
    let end = primary('z').mods;
    let mut rt = editing(&path, Some(4));
    hit(&mut rt, typed("x"));
    hit(
        &mut rt,
        KeyEvent {
            key: Key::End,
            mods: end,
        },
    );
    settle(&mut rt);
    assert!(rt.state.scroll_y > 1_000.0, "at the end");
    press_button(&mut rt, "undo");
    assert_eq!(text_of(&rt), source);
    assert!(rt.state.scroll_y < 200.0, "{}", rt.state.scroll_y);

    let mut rt = open_at(&source, 4);
    keys(&mut rt, "x");
    put_caret(&mut rt, source.len() as u32 - 1);
    rt.update(|s, tx| s.reveal_page_caret(tx));
    settle(&mut rt);
    assert!(rt.state.scroll_y > 1_000.0, "at the end");
    press_button(&mut rt, "undo");
    assert_eq!(text(&rt), source);
    assert!(rt.state.scroll_y < 200.0, "{}", rt.state.scroll_y);
}

#[test]
fn an_empty_row_is_something_to_undo() {
    let mut rt = open("a|");
    keys(&mut rt, "\n");
    assert!(page(&rt).has_open_row());
    press_button(&mut rt, "undo");
    assert!(!page(&rt).has_open_row());
    assert_focused(&rt, "after Undo");
}

/// Rune writes the text on any press, before the button knows of it, so it belongs to the typing.
#[test]
fn a_press_takes_back_the_text_being_composed_with_the_typing() {
    let compose = |rt: &mut Runtime<State>| {
        rt.ime(Ime::Preedit("日".into(), Some((3, 3)), Vec::new()));
        settle(rt);
    };
    let path = scratch_file("undo-press-compose", b"a");
    let mut rt = editing(&path, Some(1));
    hit(&mut rt, typed("x"));
    compose(&mut rt);
    press_button(&mut rt, "undo");
    assert_eq!(text_of(&rt), "a");
    press_button(&mut rt, "redo");
    assert_eq!(text_of(&rt), "ax日");

    let mut rt = open("a|");
    compose(&mut rt);
    press_button(&mut rt, "undo");
    assert_eq!(shown(&rt), "a|");
    press_button(&mut rt, "redo");
    assert_eq!(shown(&rt), "a日|");
    assert_focused(&rt, "after Redo");
}

/// Pop-up menus do not open on Linux, so there are no lists.
#[cfg(not(target_os = "linux"))]
mod lists {
    use rune::PopupEntry;

    use super::*;
    use crate::document::undo::Way;

    /// The names in the open list.
    fn listed(rt: &Runtime<State>) -> Vec<String> {
        let menu = rt.popup_menu().expect("a list");
        let name = |entry: &PopupEntry| match entry {
            PopupEntry::Item(item) => Some(item.title.clone()),
            _ => None,
        };
        menu.entries().iter().filter_map(name).collect()
    }

    #[test]
    fn a_pick_goes_up_to_that_step() {
        let mut rt = open("- a|\n\nb");
        keys(&mut rt, "x\ny");
        rt.paste("p");
        settle(&mut rt);
        let edited = shown(&rt);
        press_button(&mut rt, "undo-steps");
        assert_eq!(listed(&rt), ["Paste", "Typing", "New line", "Typing"]);
        rt.resolve_popup(Some("3")).expect("the third step");
        settle(&mut rt);
        assert_eq!(shown(&rt), "- ax|\n\nb");
        assert_eq!(
            page(&rt).split.pieces,
            nagira_markdown::split(text(&rt)).pieces
        );
        assert_focused(&rt, "after a pick");
        press_button(&mut rt, "redo-steps");
        assert_eq!(listed(&rt), ["New line", "Typing", "Paste"]);
        rt.resolve_popup(Some("3")).expect("the third step");
        settle(&mut rt);
        assert_eq!(shown(&rt), edited);
        assert!(
            rt.state
                .doc
                .as_ref()
                .is_some_and(|doc| doc.steps(Way::Redo).is_empty())
        );
        press_button(&mut rt, "undo-steps");
        rt.resolve_popup(None).expect("closed");
        settle(&mut rt);
        assert_eq!(shown(&rt), edited, "a list that is closed does nothing");
        assert_focused(&rt, "after a list is closed");
    }

    #[test]
    fn a_list_has_a_limit() {
        let path = scratch_file("undo-list", b"");
        let mut rt = editing(&path, Some(0));
        for _ in 0..25 {
            hit(&mut rt, enter());
        }
        hit(&mut rt, typed("x"));
        press_button(&mut rt, "undo-steps");
        assert_eq!(listed(&rt).len(), 20);
        rt.resolve_popup(Some("20")).expect("the last step");
        settle(&mut rt);
        assert_eq!(text_of(&rt), "\n".repeat(6));
        hit(&mut rt, primary('z'));
        assert_eq!(text_of(&rt), "\n".repeat(5));
    }
}
