//! The press of a screen reader on the button that copies code, while text is composed anywhere in a random document.

use proptest::prelude::*;
use rune::a11y::Action;
use rune::{Ime, Key, Runtime};

use super::tests::{on, with_clipboard};
use crate::State;
use crate::documents::nested;
use crate::page::keys::tests::press;
use crate::page::tests::{open_at, page, shown, text};
use crate::tests::helpers::settle;

/// How the caret comes to the place where the text is composed.
#[derive(Clone, Debug)]
struct Start {
    source: String,
    at: usize,
    keys: Vec<Key>,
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
    (nested(), 0..200_usize, keys).prop_map(|(source, at, keys)| Start { source, at, keys })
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
        rt
    }
}

/// Text composed in the block is written first and copied too. Elsewhere it stays, and the code is copied as it is.
fn check(start: &Start, of: usize, composed: &str) -> Result<(), TestCaseError> {
    let mut rt = start.open();
    let source = text(&rt).to_owned();
    let keys = page(&rt).ids.iter().map(|id| (*id, format!("copy-{id}")));
    let buttons: Vec<_> = keys.filter(|(_, key)| rt.find(key).is_some()).collect();
    let Some((id, key)) = buttons.get(of % buttons.len().max(1)) else {
        return Ok(());
    };
    let (own, was) = (page(&rt).own_code(), shown(&rt));
    let start = page(&rt).start_of(*id).expect("the piece");
    let code = page(&rt).code_text(&source, *id).expect("the code");
    let board = with_clipboard(&mut rt);
    let end = composed.len();
    rt.ime(Ime::Preedit(composed.into(), Some((end, end)), Vec::new()));
    settle(&mut rt);
    prop_assert!(rt.accessibility_action(key, Action::Click, None));
    settle(&mut rt);
    let is_own = own == Some(*id);
    prop_assert_eq!(rt.state.is_composing(), !is_own, "{:?} in {:?}", key, was);
    let code = if is_own {
        // Text in HTML can make a paragraph of it, and text below its end is not in it.
        let own = page(&rt).code_from(start);
        prop_assert!(own.is_some() || page(&rt).own_code().is_none(), "{was:?}");
        own.and_then(|id| page(&rt).code_text(text(&rt), id))
    } else {
        prop_assert_eq!(text(&rt), source);
        Some(code)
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
