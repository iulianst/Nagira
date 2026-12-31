//! Random edits in Source Edit through the window, with clicks between them, undone and made again with
//! the keys and with the buttons. No byte that an edit did not touch may change.

use proptest::prelude::*;
use rune::{Key, Runtime};

use crate::State;
use crate::document::undo::Way;
use crate::edit_tests::{doc, editing, editor_rect, scratch_file, text_of};
use crate::tests::acts::{
    self, Act, First, composing, go, moving, pasting, pressing, steps, undo_all,
};

/// The points are those of the editor.
fn act() -> impl Strategy<Value = Act> {
    let keys = vec![
        Key::Text("a".to_owned()),
        Key::Text("日".to_owned()),
        Key::Enter,
        Key::Backspace,
        Key::Delete,
    ];
    prop_oneof![
        4 => pressing(keys, 0.2),
        9 => moving([0.0..60.0, 0.0..120.0]),
        1 => pasting(vec!["p", "p\nq", "p\r\n", "\r", ""]),
        1 => composing(vec!["か", "カ\n", "か本"]),
    ]
}

fn make(rt: &mut Runtime<State>, act: &Act) {
    let [left, top, ..] = editor_rect(rt);
    let in_window = |[x, y]: [f32; 2]| [left + x, top + y];
    match act {
        Act::Click(at) => acts::make(rt, &Act::Click(in_window(*at))),
        Act::Drag(from, to) => acts::make(rt, &Act::Drag(in_window(*from), in_window(*to))),
        act => acts::make(rt, act),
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
        acts in prop::collection::vec((act(), any::<[bool; 2]>()), 1..20),
    ) {
        let path = scratch_file("undo-random", source.as_bytes());
        let mut rt = editing(&path, Some(0));
        let mut first = First::of(&rt);
        for (act, [undo_button, redo_button]) in acts {
            first.note(&rt);
            let before = text_of(&rt);
            make(&mut rt, &act);
            let after = text_of(&rt);
            let count = steps(&rt, Way::Undo);
            if count == 0 {
                prop_assert_eq!(&after, &source, "{:?} is not recorded", act);
                continue;
            }
            go(&mut rt, Way::Undo, undo_button);
            prop_assert_eq!(steps(&rt, Way::Undo), count - 1, "one step after {:?}", act);
            go(&mut rt, Way::Redo, redo_button);
            prop_assert_eq!(&text_of(&rt), &after, "made again after {:?} in {:?}", act, before);
            prop_assert_eq!(steps(&rt, Way::Undo), count, "after {:?}", act);
        }
        let edited = text_of(&rt);
        let count = steps(&rt, Way::Undo);
        undo_all(&mut rt, first, true)?;
        prop_assert_eq!(&text_of(&rt), &source);
        prop_assert!(!doc(&rt).is_dirty());
        for left in (0..count).rev() {
            go(&mut rt, Way::Redo, true);
            prop_assert_eq!(steps(&rt, Way::Redo), left);
        }
        prop_assert_eq!(text_of(&rt), edited);
    }
}
