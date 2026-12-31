//! Links beside code, whose card has a tag and a button of its own.

use rune::clipboard::{self, MemoryClipboard};
use rune::{Cursor, Key, KeyEvent, Mods, Runtime};

use crate::State;
use crate::links::tests::{links_of, long, place_of, window};
use crate::tests::helpers::{centre, settle, state_of};
use crate::view::code_head::tests::heads;

const NO_ADDRESS: [&str; 0] = [];

fn page(markdown: &str) -> (Runtime<State>, MemoryClipboard) {
    let mut rt = window(state_of(markdown));
    let board = clipboard::memory();
    rt.use_clipboard(&board);
    settle(&mut rt);
    (rt, board)
}

fn click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn copied(board: &MemoryClipboard) -> Option<String> {
    Some(board.content()?.text().to_owned())
}

/// Whether the box with an address is shown.
fn has_box(rt: &Runtime<State>) -> bool {
    let elements = rt.elements();
    let is_box = |key: Option<&str>| key == Some("link-box");
    elements
        .iter()
        .any(|e| is_box(e.key.as_deref()) && !e.exiting)
}

#[test]
fn a_double_click_on_a_link_copies_no_code_that_comes_under_it() {
    let (mut rt, board) = page(&long("[a](#b)", "# b\n\n```rs\nx\n```"));
    let at = place_of(&rt, "a");
    click(&mut rt, at);
    let copy = centre(heads(&rt)[0].copy);
    assert!(copy.1 < 700.0, "it is in view");
    click(&mut rt, copy);
    assert_eq!(copied(&board), None);
    rt.frame(1.0);
    click(&mut rt, copy);
    assert_eq!(copied(&board).as_deref(), Some("x"));
}

#[test]
fn the_button_and_a_link_each_take_their_own_clicks_and_keys() {
    let (mut rt, board) =
        page("[a](https://a.b/1)\n\n```rs\nhttps://a.b/code\n```\n\n[b](https://a.b/2)");
    let copy = centre(heads(&rt)[0].copy);
    let (tag, tag_at) = heads(&rt)[0].tag.clone().expect("a tag");
    assert_eq!(tag, "rs");
    assert_eq!(links_of(&rt).len(), 2, "code has none");
    let mut over = |(x, y): (f32, f32)| {
        rt.pointer_move(x, y);
        settle(&mut rt);
        (rt.cursor(), has_box(&rt))
    };
    assert_eq!(over(copy), (Cursor::Pointer, false));
    assert_ne!(
        over(centre(tag_at)).0,
        Cursor::Pointer,
        "Read mode changes no language"
    );
    let a = place_of(&rt, "a");
    rt.pointer_move(a.0, a.1);
    settle(&mut rt);
    assert_eq!((rt.cursor(), has_box(&rt)), (Cursor::Pointer, true));

    // A click on the button does not take the next one from a link.
    click(&mut rt, copy);
    assert_eq!(copied(&board).as_deref(), Some("https://a.b/code"));
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
    click(&mut rt, a);
    assert_eq!(rt.take_url_requests(), ["https://a.b/1"]);

    // Tab goes from the first link to the button, and on to the second link.
    board.set_text("");
    rt.pointer_move(5.0, 5.0);
    while links_of(&rt).iter().all(|e| !e.focused) {
        press(&mut rt, Key::Tab);
    }
    assert!(has_box(&rt));
    press(&mut rt, Key::Tab);
    assert!(!has_box(&rt));
    press(&mut rt, Key::Enter);
    assert_eq!(copied(&board).as_deref(), Some("https://a.b/code"));
    assert_eq!(rt.take_url_requests(), NO_ADDRESS);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.take_url_requests(), ["https://a.b/2"]);
}
