//! Random edits in Source Edit through the window, with clicks between them, undone and made again with
//! the keys and with the buttons. No byte that an edit did not touch may change.

use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::has_focus;
use crate::document::undo::Way;
use crate::edit_tests::{doc, editing, editor_rect, hit, scratch_file, text_of};
use crate::tests::helpers::{click, primary, settle};
use crate::{State, key};

#[derive(Clone, Debug)]
enum Act {
    Press(Key, bool),
    Paste(&'static str),
    Click(f32, f32),
}

fn act() -> impl Strategy<Value = Act> {
    let key = prop::sample::select(vec![
        Key::Text("a".to_owned()),
        Key::Text("日".to_owned()),
        Key::Enter,
        Key::Backspace,
        Key::Delete,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
    ]);
    let pasted = prop::sample::select(vec!["p", "p\nq", "p\r\n", "\r", ""]);
    prop_oneof![
        6 => (key, prop::bool::weighted(0.2)).prop_map(|(key, shift)| Act::Press(key, shift)),
        1 => pasted.prop_map(Act::Paste),
        2 => (0.0..60.0_f32, 0.0..120.0_f32).prop_map(|(x, y)| Act::Click(x, y)),
    ]
}

fn make(rt: &mut Runtime<State>, act: Act) {
    match act {
        Act::Press(key, shift) => {
            let mods = Mods {
                shift,
                ..Mods::default()
            };
            hit(rt, KeyEvent { key, mods });
        }
        Act::Paste(text) => rt.paste(text),
        Act::Click(x, y) => {
            let [left, top, ..] = editor_rect(rt);
            rt.pointer_down(left + x, top + y);
            rt.pointer_up(left + x, top + y);
        }
    }
    settle(rt);
}

fn go(rt: &mut Runtime<State>, way: Way, has_button: bool) {
    let (shortcut, button) = match way {
        Way::Undo => ('z', "undo"),
        Way::Redo => ('y', "redo"),
    };
    let count = doc(rt).steps(way).len();
    if has_button {
        click(rt, button);
    } else {
        // A click below the text takes the keyboard from it. The shortcut then goes to the window.
        rt.update(move |s, tx| {
            if !has_focus(s, tx) {
                key(s, &primary(shortcut), tx);
            }
        });
        if doc(rt).steps(way).len() == count {
            hit(rt, primary(shortcut));
        }
        settle(rt);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    #[test]
    fn source_edits_are_undone_and_made_again_with_keys_and_buttons(
        source in prop::collection::vec(
            prop::sample::select(vec!["a", "b", "日", "\n", "\r\n", "\r"]),
            0..12,
        ).prop_map(|parts| parts.concat()),
        acts in prop::collection::vec((act(), any::<[bool; 2]>()), 1..12),
    ) {
        let path = scratch_file("undo-random", source.as_bytes());
        let mut rt = editing(&path, Some(0));
        for (act, [undo_button, redo_button]) in acts {
            let before = text_of(&rt);
            make(&mut rt, act.clone());
            let after = text_of(&rt);
            let count = doc(&rt).steps(Way::Undo).len();
            if count == 0 {
                prop_assert_eq!(&after, &source, "{:?} is not recorded", act);
                continue;
            }
            go(&mut rt, Way::Undo, undo_button);
            prop_assert_eq!(doc(&rt).steps(Way::Undo).len(), count - 1, "one step after {:?}", act);
            go(&mut rt, Way::Redo, redo_button);
            prop_assert_eq!(&text_of(&rt), &after, "made again after {:?} in {:?}", act, before);
            prop_assert_eq!(doc(&rt).steps(Way::Undo).len(), count, "after {:?}", act);
        }
        let edited = text_of(&rt);
        let count = doc(&rt).steps(Way::Undo).len();
        for left in (0..count).rev() {
            go(&mut rt, Way::Undo, true);
            prop_assert_eq!(doc(&rt).steps(Way::Undo).len(), left);
        }
        prop_assert_eq!(&text_of(&rt), &source);
        prop_assert!(!doc(&rt).is_dirty());
        for left in (0..count).rev() {
            go(&mut rt, Way::Redo, true);
            prop_assert_eq!(doc(&rt).steps(Way::Redo).len(), left);
        }
        prop_assert_eq!(text_of(&rt), edited);
    }
}
