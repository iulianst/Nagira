//! Edit mode as a whole: random keys and clicks, and files that are opened and saved.

use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::tests::{assert_focused, click_at, open_at, page, text};
use crate::State;
use crate::documents::nested;
use crate::tests::helpers::settle;

/// Something a person does.
#[derive(Clone, Debug)]
enum Act {
    Press(Key, bool),
    Click(f32, f32),
}

impl Act {
    /// Whether it only moves the caret.
    fn moves(&self) -> bool {
        match self {
            Self::Press(key, _) => matches!(
                key,
                Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
            ),
            Self::Click(..) => true,
        }
    }
}

fn act() -> impl Strategy<Value = Act> {
    let typed = [
        "a", "é", " ", "*", "`", "-", "#", ">", "1", ".", "[", "]", "|", "\\", "_",
    ];
    let typed = prop::sample::select(typed.to_vec()).prop_map(|text| Key::Text(text.to_owned()));
    let edits = [Key::Enter, Key::Backspace, Key::Delete, Key::Tab];
    let moves = [
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
    ];
    prop_oneof![
        3 => typed.prop_map(|key| Act::Press(key, false)),
        3 => (prop::sample::select(edits.to_vec()), prop::bool::weighted(0.3))
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        3 => (prop::sample::select(moves.to_vec()), prop::bool::weighted(0.2))
            .prop_map(|(key, shift)| Act::Press(key, shift)),
        // A task box is at the left of the text, and a click on it is an edit.
        1 => (290.0_f32..860.0, 90.0_f32..900.0).prop_map(|(x, y)| Act::Click(x, y)),
    ]
}

/// Checks that the page is what it would be if it was made again from the document.
fn check(rt: &Runtime<State>) -> Result<(), TestCaseError> {
    let (page, text) = (page(rt), text(rt));
    let active = &page.active;
    prop_assert!(text.is_char_boundary(page.caret() as usize));
    prop_assert_eq!(&page.split.pieces, &nagira_markdown::split(text).pieces);
    prop_assert_eq!(page.ids.len(), page.split.pieces.len());
    let (start, field) = page.field_at(text, active.place);
    prop_assert_eq!(start, active.start);
    prop_assert_eq!(&field.text, &active.field.text);
    prop_assert_eq!(&field.text, &active.edit.text);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_keys_and_clicks_keep_the_page_and_the_document_together(
        source in nested(),
        acts in prop::collection::vec(act(), 30),
    ) {
        let mut rt = open_at(&source, 0);
        for act in acts {
            let before = text(&rt).to_owned();
            match &act {
                Act::Click(x, y) => click_at(&mut rt, *x, *y),
                Act::Press(key, shift) => {
                    let mods = Mods { shift: *shift, ..Mods::default() };
                    rt.key(KeyEvent { key: key.clone(), mods });
                    settle(&mut rt);
                }
            }
            check(&rt).map_err(|problem| {
                TestCaseError::fail(format!("{act:?} in {before:?}: {problem}"))
            })?;
            assert_focused(&rt, &format!("{act:?} in {before:?}"));
            if act.moves() {
                prop_assert_eq!(text(&rt), &before, "{:?}", act);
            }
        }
    }
}
