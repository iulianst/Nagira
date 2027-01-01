//! The press of a screen reader on the button that copies code, while text is composed anywhere in a random document.

use proptest::prelude::*;
use rune::a11y::Action;
use rune::{Ime, Key, Runtime};

use super::tests::{on, with_clipboard};
use crate::State;
use crate::documents::nested;
use crate::page::keys::tests::{press, press_with, shift};
use crate::page::tests::{open_at, page, shown, text};
use crate::tests::helpers::settle;

/// How the caret comes to the place where the text is composed.
#[derive(Clone, Debug)]
struct Start {
    source: String,
    at: usize,
    keys: Vec<Key>,
    /// How often Shift and the right arrow select more after them.
    selects: usize,
}

fn start() -> impl Strategy<Value = Start> {
    let key = prop::sample::select(vec![
        Key::Enter,
        Key::Enter,
        Key::Backspace,
        Key::Delete,
        Key::Down,
        Key::Text("`".to_owned()),
    ]);
    let keys = prop::collection::vec(key, 0..4);
    let start = (nested(), 0..200_usize, keys, 0..4_usize);
    start.prop_map(|(source, at, keys, selects)| Start {
        source,
        at,
        keys,
        selects,
    })
}

impl Start {
    fn open(&self) -> Runtime<State> {
        let source = &self.source;
        let places = (0..=source.len()).filter(|&at| source.is_char_boundary(at));
        let caret = places.cycle().nth(self.at).expect("a place");
        let mut rt = open_at(source, caret as u32);
        for key in &self.keys {
            press(&mut rt, key.clone());
        }
        for _ in 0..self.selects {
            press_with(&mut rt, Key::Right, shift());
        }
        rt
    }
}

fn start_of_line(text: &str, at: u32) -> usize {
    let before = &text[..at as usize];
    before.rfind(['\n', '\r']).map_or(0, |end| end + 1)
}

/// The text is written first, and copied too if it is in the block. Nothing is copied if it took the block away.
fn check(start: &Start, of: usize, composed: &str) -> Result<(), TestCaseError> {
    let mut rt = start.open();
    if page(&rt).selected.is_some() {
        // What is selected over several blocks goes before the press, and its buttons with it.
        return Ok(());
    }
    let source = text(&rt).to_owned();
    let keys = page(&rt).ids.iter().map(|id| (*id, format!("copy-{id}")));
    let buttons: Vec<_> = keys.filter(|(_, key)| rt.find(key).is_some()).collect();
    let Some((id, key)) = buttons.get(of % buttons.len().max(1)) else {
        return Ok(());
    };
    let (own, was) = (page(&rt).own_code(), shown(&rt));
    let piece = page(&rt).ids.iter().position(|other| other == id);
    let piece = piece.expect("the piece");
    let block = page(&rt).split.pieces[piece].clone();
    let next = page(&rt).split.pieces.get(piece + 1);
    let start = start_of_line(&source, block.content.start);
    let is_empty_fence =
        next.is_some_and(|next| start_of_line(&source, next.content.start) == start);
    let board = with_clipboard(&mut rt);
    let end = composed.len();
    rt.ime(Ime::Preedit(composed.into(), Some((end, end)), Vec::new()));
    settle(&mut rt);
    prop_assert!(rt.accessibility_action(key, Action::Click, None));
    settle(&mut rt);
    let is_own = own == Some(*id);
    prop_assert!(!rt.state.is_composing(), "{key:?} in {was:?}");
    let code = if is_own {
        // Text in HTML can make a paragraph of it, and text below its end is not in it.
        let own = page(&rt).code_from(block.range.start);
        prop_assert!(own.is_some() || page(&rt).own_code().is_none(), "{was:?}");
        own.and_then(|id| page(&rt).code_text(text(&rt), id))
    } else {
        // What is from the line of the block on has not changed, or what is up to it. Its text can start farther on in that
        // line than before.
        let (now, at) = (text(&rt), start);
        let moved = (now.len() + at).checked_sub(source.len());
        let at = if moved.is_some_and(|moved| now.get(moved..) == source.get(at..)) {
            moved
        } else {
            Some(at)
        };
        // A fence without a line below it has the same start as the block behind it.
        let pieces = page(&rt).split.pieces.iter();
        let mut pieces = pieces.filter(|piece| Some(start_of_line(now, piece.content.start)) == at);
        let piece = if is_empty_fence {
            pieces.next()
        } else {
            pieces.next_back()
        };
        let id = piece.and_then(|piece| page(&rt).code_from(piece.range.start));
        id.and_then(|id| page(&rt).code_text(now, id))
    };
    let wanted = code.filter(|code| !code.is_empty());
    let wanted = wanted.unwrap_or_else(|| "old".to_owned());
    prop_assert_eq!(on(&board), wanted, "{:?} in {:?}", key, was);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn a_press_while_text_is_composed_copies_the_code_that_was_pressed(
        start in start(),
        of in any::<usize>(),
        composed in prop::sample::select(vec!["日", "`", "a"]),
    ) {
        check(&start, of, composed)?;
    }
}
