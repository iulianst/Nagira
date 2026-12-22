//! Edit mode as a whole: random keys and clicks, and files that are opened and saved.

use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::tests::{assert_focused, click_at, open_at, page, text};
use crate::State;
use crate::documents::{files, nested};
use crate::mode::Mode;
use crate::tests::helpers::{env, opened, settle};
use crate::view;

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
                // A click can be on a task box, which it checks or clears.
                let is_click = matches!(act, Act::Click(..));
                let boxes = |text: &str| {
                    if is_click {
                        text.replace("[x]", "[ ]").replace("[X]", "[ ]")
                    } else {
                        text.to_owned()
                    }
                };
                prop_assert_eq!(boxes(text(&rt)), boxes(&before), "{:?}", act);
            }
        }
    }
}

#[test]
fn every_file_opened_and_written_is_the_same() {
    let folder = std::env::temp_dir().join(format!("nagira-edit-mode-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    for (index, (name, _)) in files().iter().enumerate() {
        let bytes = std::fs::read(name).expect("the file reads");
        let path = folder.join(format!("{index}.md"));
        std::fs::write(&path, &bytes).expect("the copy is written");
        let mut state = opened(&path);
        state.mode = Mode::Edit;
        state.open_page();
        let mut rt = Runtime::new(state, view, (900.0, 1400.0), env());
        settle(&mut rt);
        let end = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        };
        let mut keys = vec![(Key::Down, Mods::default()); 40];
        keys.extend([
            (Key::End, end),
            (Key::Up, Mods::default()),
            (Key::Home, end),
        ]);
        for (key, mods) in keys {
            rt.key(KeyEvent { key, mods });
            rt.frame(0.0);
        }
        // Without an edit nothing is written, and the test would pass whatever the page did.
        let doc = rt.state.doc.as_mut().expect("the document");
        assert!(!doc.is_dirty(), "{name} was edited");
        doc.mark_stale();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
            .expect("the time is set");
        rt.update(crate::edits::save);
        settle(&mut rt);
        assert_eq!(std::fs::read(&path).expect("it reads"), bytes, "{name}");
        let modified = std::fs::metadata(&path).and_then(|data| data.modified());
        assert_ne!(
            modified.expect("a time"),
            std::time::UNIX_EPOCH,
            "{name} was not written"
        );
    }
    std::fs::remove_dir_all(&folder).expect("the folder goes");
}
