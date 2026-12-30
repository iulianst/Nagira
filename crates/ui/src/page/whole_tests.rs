//! Edit mode as a whole: random keys and clicks, and files that are opened and saved.

use std::sync::Arc;

use nagira_core::ByteRange;
use nagira_markdown::PieceKind;
use proptest::prelude::*;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::Where;
use super::selection_tests::math::with_math;
use super::tests::{assert_focused, click_at, open_at, page, text};
use crate::document::Seen;
use crate::document::undo::Way;
use crate::documents::{files, nested};
use crate::mode::Mode;
use crate::tests::folder::test_folder;
use crate::tests::helpers::{click, env, opened, primary, settle};
use crate::{State, show_mode, view};

/// Any documents. Half of them have formulas in place of code.
fn source() -> impl Strategy<Value = String> {
    prop_oneof![nested(), nested().prop_map(|text| with_math(&text))]
}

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
pub(crate) fn check(rt: &Runtime<State>) -> Result<(), TestCaseError> {
    let (page, text) = (page(rt), text(rt));
    let active = &page.active;
    prop_assert!(text.is_char_boundary(page.caret() as usize));
    prop_assert_eq!(&page.split.pieces, &nagira_markdown::split(text).pieces);
    prop_assert_eq!(page.ids.len(), page.split.pieces.len());
    // Spaces typed at the end of a cell show as long as the caret is in it.
    let end = active.origin.place(active.field.text.len());
    let (origin, field) = page.field_at(text, active.place, end.unwrap_or(active.caret));
    prop_assert_eq!(origin, active.origin);
    prop_assert_eq!(&field.text, &active.field.text);
    prop_assert_eq!(&field.text, &active.edit.text);
    Ok(())
}

/// The bytes of the block with the caret and of the ones beside it. `None` with text selected, or outside
/// a block.
fn near(rt: &Runtime<State>) -> Option<ByteRange> {
    let page = page(rt);
    let piece = page.active.place.field_piece()?;
    let pieces = &page.split.pieces;
    let first = &pieces[piece.saturating_sub(1)];
    let last = &pieces[(piece + 1).min(pieces.len() - 1)];
    let is_caret = page.ends().range().is_empty();
    is_caret.then(|| ByteRange::new(first.range.start, last.range.end))
}

/// Checks that typed text is in the document, and that nothing far from the caret changed.
fn check_typed(
    before: &str,
    near: Option<ByteRange>,
    after: &str,
    new: &str,
    act: &Act,
) -> Result<(), TestCaseError> {
    let Some(near) = near else {
        return Ok(());
    };
    let (start, end) = (near.start as usize, near.end as usize);
    prop_assert!(after.starts_with(&before[..start]), "{act:?} in {before:?}");
    prop_assert!(after.ends_with(&before[end..]), "{act:?} in {before:?}");
    let count = |text: &str| text.matches(new).count();
    let is_letter = new.chars().all(char::is_alphabetic);
    prop_assert!(
        !is_letter || count(after) == count(before) + 1,
        "{act:?} in {before:?} gave {after:?}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn random_keys_and_clicks_keep_the_page_and_the_document_together(
        source in source(),
        acts in prop::collection::vec(act(), 30),
    ) {
        let mut rt = open_at(&source, 0);
        for act in acts {
            let before = text(&rt).to_owned();
            let near = near(&rt);
            let place = page(&rt).active.place;
            let has_selection = !page(&rt).ends().range().is_empty();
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
            if let Act::Press(Key::Text(new), _) = &act {
                check_typed(&before, near, text(&rt), new, &act)?;
                let is_apart = matches!(place, Where::Below(_) | Where::New(_) | Where::End);
                if is_apart && !has_selection && new == "a" {
                    let page = page(&rt);
                    let piece = page.active.place.field_piece().expect("a block with the letter");
                    let piece = &page.split.pieces[piece];
                    let ByteRange { start, end } = piece.content;
                    let content = &text(&rt)[start as usize..end as usize];
                    // Known issue 143: below open HTML in an item, the row goes on with that.
                    let is_in_html = piece.kind == PieceKind::Html && !piece.levels.is_empty();
                    prop_assert!(is_in_html || content == "a", "{content:?} at {place:?} in {before:?}");
                }
            }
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn a_letter_typed_in_code_and_taken_back_changes_nothing(
        source in source(),
        moves in prop::collection::vec(0..4_usize, 30),
    ) {
        let mut rt = open_at(&source, 0);
        for at in moves {
            let keys = [Key::Right, Key::Down, Key::End, Key::Left];
            press(&mut rt, keys[at].clone());
            // In words the rules for hidden marks can join what is beside the letter.
            let piece = page(&rt).active.place.field_piece();
            let kind = piece.map(|piece| page(&rt).split.pieces[piece].kind);
            let is_code = matches!(
                kind,
                Some(PieceKind::Code(_) | PieceKind::Html | PieceKind::Source)
            ) && page(&rt).own_drawn().is_none();
            if !is_code {
                continue;
            }
            // Known issue 142: HTML right below a table becomes a row of it.
            let above = piece.and_then(|piece| piece.checked_sub(1));
            let above = above.map(|above| page(&rt).split.pieces[above].kind);
            if kind == Some(PieceKind::Html) && above == Some(PieceKind::Table) {
                continue;
            }
            let place = page(&rt).caret();
            press(&mut rt, Key::Text("x".to_owned()));
            let typed = text(&rt).to_owned();
            press(&mut rt, Key::Backspace);
            // A line of code can need an indent or a line break of its own with the letter, and keeps it.
            let words = |text: &str| text.replace([' ', '\t', '>', '\r', '\n'], "");
            prop_assert_eq!(
                words(text(&rt)), words(&source), "at {} by {:?}", place, typed
            );
            let lines = |text: &str| text.lines().filter(|line| !is_blank(line)).count();
            prop_assert_eq!(
                lines(text(&rt)), lines(&source), "at {} by {:?}", place, typed
            );
        }
    }
}

/// The text, with where the caret is and what it is in. On a drawn block it has no place, since nothing of the block is
/// seen as text.
fn place(rt: &Runtime<State>) -> (String, Option<u32>, Where) {
    let page = page(rt);
    let place = page.active.place;
    let caret = (!matches!(place, Where::On(_))).then(|| page.caret());
    (text(rt).to_owned(), caret, place)
}

pub(super) fn steps(rt: &Runtime<State>, way: Way) -> usize {
    let doc = rt.state.doc.as_ref().expect("the document");
    doc.steps(way).len()
}

/// Goes one step in the history, with the shortcut or the button.
fn go(rt: &mut Runtime<State>, way: Way, has_button: bool) {
    let (shortcut, button) = match way {
        Way::Undo => ('z', "undo"),
        Way::Redo => ('y', "redo"),
    };
    if has_button {
        click(rt, button);
    } else {
        rt.key(primary(shortcut));
    }
    settle(rt);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    #[test]
    fn every_edit_is_undone_and_made_again(
        source in source(),
        acts in prop::collection::vec((act(), prop::bool::weighted(0.05), any::<bool>()), 20),
    ) {
        let mut rt = open_at(&source, 0);
        for (act, changes_mode, has_button) in acts {
            if changes_mode {
                rt.update(|s, tx| show_mode(s, tx, Mode::Source));
                settle(&mut rt);
                press(&mut rt, Key::Text("s".to_owned()));
                rt.update(|s, tx| show_mode(s, tx, Mode::Edit));
                settle(&mut rt);
            }
            let (key, shift) = match act {
                Act::Click(x, y) => {
                    click_at(&mut rt, x, y);
                    continue;
                }
                Act::Press(key, shift) => (key, shift),
            };
            let mods = Mods { shift, ..Mods::default() };
            let ev = KeyEvent { key, mods };
            rt.state.doc.as_mut().expect("the document").end_run();
            let (was, count) = (place(&rt), steps(&rt, Way::Undo));
            rt.key(ev.clone());
            settle(&mut rt);
            if steps(&rt, Way::Undo) == count {
                prop_assert_eq!(&place(&rt).0, &was.0, "{:?} is not recorded", ev);
                continue;
            }
            let is = place(&rt);
            let row = matches!(is.2, Where::New(_));
            if row {
                go(&mut rt, Way::Undo, false);
            }
            for _ in 0..2 {
                go(&mut rt, Way::Undo, has_button);
                prop_assert_eq!(&place(&rt), &was, "undo of {:?}", ev);
                check(&rt)?;
                go(&mut rt, Way::Redo, has_button);
                prop_assert_eq!(&place(&rt), &is, "redo of {:?} in {:?}", ev, was);
                check(&rt)?;
                if row {
                    go(&mut rt, Way::Undo, false);
                }
            }
            go(&mut rt, Way::Undo, false);
            rt.key(ev.clone());
            settle(&mut rt);
            prop_assert_eq!(&place(&rt), &is, "{:?} again in {:?}", ev, was);
        }
        let edited = text(&rt).to_owned();
        let mut count = 0;
        while steps(&rt, Way::Undo) > 0 {
            go(&mut rt, Way::Undo, false);
            count += 1;
            prop_assert!(count < 100, "the history does not end");
        }
        prop_assert_eq!(text(&rt), source);
        check(&rt)?;
        while steps(&rt, Way::Redo) > 0 {
            go(&mut rt, Way::Redo, false);
        }
        prop_assert_eq!(text(&rt), edited);
        check(&rt)?;
    }
}

/// Whether a line has nothing but quote markers.
fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t', '>', '\r']).is_empty()
}

fn press(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

#[test]
fn every_file_opened_and_written_is_the_same() {
    let folder = test_folder("edit-mode");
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
        doc.found(Arc::new(Seen::Other(None)));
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
}

#[test]
fn a_letter_typed_before_a_tab_behind_a_quote_mark_is_taken_back() {
    for source in [
        "-   >\t<div>\n    >\t  *x*\n    >\t</div>",
        "> a \n> - >\t<div>\n  >\t  *x*\n>   >\t</div>",
        "1. >\t<b>",
        "1. >\t[a]: x",
    ] {
        let at = source.find('\t').expect("a tab") as u32;
        let mut rt = open_at(source, at);
        press(&mut rt, Key::Text("x".to_owned()));
        assert_eq!(page(&rt).caret(), at + 1);
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), source);
    }
}

#[test]
fn a_quote_sign_typed_in_empty_code_of_a_quote_is_taken_back() {
    for source in ["> ```\n", "> ```\n> ```\n", "> - ```\n", "> ```\r\n"] {
        let at = source.find('\n').expect("a line break") as u32;
        let mut rt = open_at(source, at);
        press(&mut rt, Key::Text(">".to_owned()));
        let typed = text(&rt).to_owned();
        press(&mut rt, Key::Text("y".to_owned()));
        assert!(text(&rt).contains(">y"), "{source:?}: {:?}", text(&rt));
        press(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), typed, "{source:?}");
        press(&mut rt, Key::Backspace);
        let left = text(&rt).matches('>').count();
        assert_eq!(left, typed.matches('>').count() - 1, "{source:?}");
    }
}
